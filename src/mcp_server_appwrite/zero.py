"""Appwrite Zero: a temporary Appwrite project for an agent with no account.

The stdio server boots in Zero mode when neither ``APPWRITE_PROJECT_ID`` nor
``APPWRITE_API_KEY`` is set. Instead of failing at startup it exposes
``appwrite_create_zero_project``, which asks the Appwrite console API for a
fresh project (``POST /zero``, no authentication) and points the server's shared
SDK client at the returned endpoint, project and API key. Every hidden tool
re-binds that same client on each call (see ``server.execute_registered_tool``),
so the whole catalog works against the new project for the rest of the session.

The API key is valid until ``expiresAt``. The project is kept only if the human
opens ``claimUrl`` and signs in before ``claimBy``; otherwise it is deleted, so
the agent must hand that link to the user.

The claim URL embeds the claim code, and anyone holding it can claim the
project; the preview ``accessToken`` opens the project's deployment previews.
Neither reaches the model, which pastes whatever it is given into chats and
logs. The first create starts a small HTTP server on 127.0.0.1 (``_Links``)
that redirects ``claimLink`` to the claim URL and ``previewLink`` to a preview
domain with the access token, both behind a random per-process path token.

The project lands in whichever region serves ``POST /zero``; the default
endpoint is geo-routed. An optional ``region`` sends the request to that
region's host instead (``https://<region>.cloud.appwrite.io/v1``), so no API
change is needed to pick one.

One Zero project is kept per session: a second create is refused while the
first is active, since Appwrite allows only a few per network a day.
``appwrite_extend_zero_project`` gives it another hour (``POST
/zero/{id}/extensions``, a few times at most) and
``appwrite_delete_zero_project`` deletes it (``DELETE /zero/{id}``), after the
user approves when the client can ask them (see ``confirmation.py``). Both,
like the status, act on this session's project with its claim code.

A hidden tool call that fails because the build window ended, or because the
project is gone, is rewritten by :meth:`Zero.explain` into what to do next, and
hidden tool results carry :meth:`Zero.warning` in the last minutes of the
window.
"""

from __future__ import annotations

import http.server
import json
import re
import secrets
import threading
from datetime import UTC, datetime
from typing import Any
from urllib.parse import quote, unquote

import httpx
import mcp.types as types
from appwrite_console.client import Client
from appwrite_console.enums.region import Region
from appwrite_console.query import Query

from .constants import (
    CALL_TOOL_NAME,
    CONTEXT_TOOL_NAME,
    DEFAULT_ENDPOINT,
    DEFAULT_PROJECT_ID,
    SEARCH_TOOL_NAME,
    SERVER_VERSION,
    WRITE_TOOL_NAME,
    ZERO_CREATE_TOOL_NAME,
    ZERO_DELETE_TOOL_NAME,
    ZERO_EXTEND_TOOL_NAME,
    ZERO_GET_TOOL_NAME,
    ZERO_SOURCE,
    ZERO_TIMEOUT_SECONDS,
    ZERO_WARNING_MINUTES,
)

ToolContent = types.TextContent | types.ImageContent | types.EmbeddedResource
ToolOutput = list[ToolContent] | types.CallToolResult

_CREATE_TITLE = "Create Appwrite Zero project"
_GET_TITLE = "Get Appwrite Zero project"
_EXTEND_TITLE = "Extend Appwrite Zero project"
_DELETE_TITLE = "Delete Appwrite Zero project"
_REGIONS = [region.value for region in Region]
_SIGN_UP = (
    "ask the user to sign up for Appwrite and configure APPWRITE_PROJECT_ID "
    "and APPWRITE_API_KEY"
)
_CLAIM = f"give the user the claimLink from {ZERO_GET_TOOL_NAME}"
# Manifest fields the model never sees: the claim code, the claim URL that
# embeds it, and the preview access token.
_HIDDEN = {"secret", "claimUrl", "accessToken"}
_HOSTNAME = re.compile(
    r"(?=.{1,253}$)[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?"
    r"(?:\.[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?)+",
    re.IGNORECASE,
)

_ERRORS = {
    "zero_unavailable": (
        "Appwrite Zero has no capacity right now. Try again in a few minutes, or "
        f"{_SIGN_UP}."
    ),
    "zero_extension_limit_exceeded": (
        "This Appwrite Zero project cannot be extended again. To keep building, "
        f"{_CLAIM} and ask them to claim it: the project and its data are kept."
    ),
}

# Failed creates in a row before the session stops trying.
_CREATE_ATTEMPTS = 2

# The API key fails with these once the build window has ended.
_EXPIRED_ERRORS = frozenset({"project_key_expired", "zero_expired"})

_NO_INPUT: dict[str, Any] = {
    "type": "object",
    "properties": {},
    "additionalProperties": False,
}

_OUTPUT_SCHEMA: dict[str, Any] = {
    "type": "object",
    "properties": {
        "zeroId": {"type": "string", "description": "Zero project ID."},
        "projectId": {"type": "string", "description": "Appwrite project ID."},
        "status": {
            "type": "string",
            "enum": ["active", "expired", "deleted", "not_found"],
            "description": (
                "active while the build window is open, expired once it ends "
                "(extend it or claim it), deleted once this call deleted it, "
                "not_found once it was claimed or deleted."
            ),
        },
        "expiresAt": {
            "type": "string",
            "description": "End of the build window (ISO 8601).",
        },
        "claimBy": {
            "type": "string",
            "description": "Claim deadline (ISO 8601); unclaimed projects are deleted after it.",
        },
        "extensionsRemaining": {
            "type": "integer",
            "description": f"How many more times {ZERO_EXTEND_TOOL_NAME} can extend it.",
        },
        "minutesLeft": {
            "type": "integer",
            "description": "Whole minutes until expiresAt; 0 once it has passed.",
        },
        "claimLink": {
            "type": "string",
            "description": (
                "Give this to the user: it opens the claim page on this machine "
                "while this MCP server runs."
            ),
        },
    },
    "required": ["zeroId", "status"],
    "additionalProperties": False,
}


def _time(value: Any) -> datetime | None:
    if not isinstance(value, str) or not value:
        return None
    try:
        parsed = datetime.fromisoformat(value)
    except ValueError:
        return None
    return parsed if parsed.tzinfo else parsed.replace(tzinfo=UTC)


def _seconds_left(expires_at: Any) -> float | None:
    expires = _time(expires_at)
    if expires is None:
        return None
    return (expires - datetime.now(UTC)).total_seconds()


def _minutes_left(expires_at: Any) -> int | None:
    seconds = _seconds_left(expires_at)
    return None if seconds is None else max(0, int(seconds // 60))


def _utc(value: Any) -> str:
    moment = _time(value)
    return f"{moment.astimezone(UTC):%Y-%m-%d %H:%M} UTC" if moment else str(value)


def _result(data: dict[str, Any]) -> types.CallToolResult:
    return types.CallToolResult(
        content=[types.TextContent(type="text", text=json.dumps(data, indent=2))],
        structured_content=data,
    )


class _NotFound(Exception):
    """``zero_not_found``: the project is no longer an unclaimed Zero project."""


class _Disabled(Exception):
    """``zero_disabled``: Appwrite Zero is off at this endpoint or region."""


class _Links:
    """Loopback redirects to the current Zero's claim page and preview domains.

    ``GET /claim/<token>`` redirects to ``claimUrl`` and
    ``GET /preview/<token>/<domain>`` to
    ``https://<domain>/__appwrite/zero?token=<accessToken>``, but only for a
    domain the project has a proxy rule for, so the access token never goes to
    a host the caller picked. Each new Zero gets a new token, so earlier links
    stop working. A wrong token or any other path is a bare 404, and no
    response body carries a secret.
    """

    def __init__(self):
        # One tuple, swapped in one assignment, so a request never pairs a token
        # with another Zero's manifest.
        self.current: tuple[str, dict[str, Any]] = ("", {})
        links = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                parts = self.path.split("?", 1)[0].split("/")
                token, manifest = links.current
                if (
                    len(parts) < 3
                    or parts[0]
                    or not token
                    or not secrets.compare_digest(parts[2].encode(), token.encode())
                ):
                    return self._send(404)
                kind, rest = parts[1], parts[3:]
                if kind == "claim" and not rest and manifest.get("claimUrl"):
                    return self._send(302, manifest["claimUrl"])
                if kind == "preview" and len(rest) == 1:
                    domain = unquote(rest[0])
                    if not _HOSTNAME.fullmatch(domain):
                        return self._send(400)
                    try:
                        owned = _has_rule(manifest, domain)
                    except (httpx.HTTPError, ValueError):
                        return self._send(502)
                    if not owned:
                        return self._send(400)
                    access = manifest.get("accessToken") or ""
                    return self._send(
                        302, f"https://{domain}/__appwrite/zero?token={quote(access)}"
                    )
                return self._send(404)

            def _send(self, status: int, location: str | None = None) -> None:
                self.send_response(status)
                if location is not None:
                    self.send_header("Location", location)
                self.send_header("Cache-Control", "no-store")
                self.send_header("Referrer-Policy", "no-referrer")
                self.send_header("Content-Length", "0")
                self.end_headers()

            def log_message(self, format: str, *args: Any) -> None:
                # The default writes each path, token included, to stderr.
                pass

        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        server.daemon_threads = True
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self._base = f"http://127.0.0.1:{server.server_address[1]}"

    def set(self, manifest: dict[str, Any]) -> None:
        self.current = (secrets.token_urlsafe(32), manifest)

    @property
    def claim(self) -> str:
        return f"{self._base}/claim/{self.current[0]}"

    @property
    def preview(self) -> str:
        return f"{self._base}/preview/{self.current[0]}/<domain>"


def _has_rule(manifest: dict[str, Any], domain: str) -> bool:
    """Whether the Zero project behind ``manifest`` serves ``domain``."""
    response = httpx.get(
        f"{str(manifest['endpoint']).rstrip('/')}/proxy/rules",
        params={"queries[]": Query.equal("domain", [domain])},
        headers={
            "x-appwrite-project": manifest["projectId"],
            "x-appwrite-key": manifest["apiKey"],
            "user-agent": f"AppwriteMCP/{SERVER_VERSION}",
        },
        timeout=ZERO_TIMEOUT_SECONDS,
    )
    body = response.json() if response.status_code == 200 else {}
    return any(rule.get("domain") == domain for rule in body.get("rules", []))


class Zero:
    """Creates Zero projects and re-points ``client`` at the latest one."""

    def __init__(self, client: Client, endpoint: str):
        self._client = client
        # The configured endpoint; a regional create leaves it untouched.
        self._configured = endpoint
        # Where /zero is called: the regional host once a project was created there.
        self._endpoint = endpoint
        self._manifest: dict[str, Any] | None = None
        self._links: _Links | None = None
        # Failed creates in a row. Each one counts against the per-network daily
        # limit, so the session stops trying after _CREATE_ATTEMPTS.
        self._failures = 0

    @property
    def ready(self) -> bool:
        return self._manifest is not None

    def _active(self) -> bool:
        if self._manifest is None:
            return False
        seconds = _seconds_left(self._manifest.get("expiresAt"))
        return seconds is not None and seconds > 0

    def get_tools(self) -> list[types.Tool]:
        return [
            types.Tool(
                name=ZERO_CREATE_TOOL_NAME,
                title=_CREATE_TITLE,
                annotations=types.ToolAnnotations(
                    title=_CREATE_TITLE,
                    read_only_hint=False,
                    open_world_hint=True,
                    destructive_hint=False,
                    idempotent_hint=False,
                ),
                description=(
                    "Create a free, temporary Appwrite project. No Appwrite account "
                    "or credentials are needed. Returns the project's endpoint, "
                    "projectId and an apiKey with every project scope, valid for 60 "
                    "minutes (until expiresAt). After this call "
                    f"{CONTEXT_TOOL_NAME}, {SEARCH_TOOL_NAME}, {CALL_TOOL_NAME} and "
                    f"{WRITE_TOOL_NAME} operate on the new project; the same values also work with any Appwrite SDK or the "
                    "REST API. You MUST give the user the claimLink: opening it on "
                    "this machine while this MCP server runs, and signing in, keeps "
                    "the project. An unclaimed project stops working at expiresAt and "
                    "is deleted after claimBy. Until it is claimed, its Sites and "
                    "function domains are public under a Powered by Appwrite Zero "
                    "banner. Deployment preview domains open through previewLink: "
                    "replace <domain> with the preview domain and give that link to "
                    "the user; you can also fetch it yourself, since it redirects. "
                    "Use this only when the user has no Appwrite project of their own. "
                    "Pass region to choose where the project lives; by default it "
                    "is the region nearest to this machine. Pass name to name the "
                    "project after what you are building; the user sees it again "
                    "when claiming and can change it."
                ),
                input_schema={
                    "type": "object",
                    "properties": {
                        "region": {
                            "type": "string",
                            "enum": _REGIONS,
                            "description": "Appwrite Cloud region for the project. Defaults to the nearest one.",
                        },
                        "name": {
                            "type": "string",
                            "maxLength": 128,
                            "description": "Project name, such as the app's name. Defaults to Zero project.",
                        },
                    },
                    "additionalProperties": False,
                },
            ),
            types.Tool(
                name=ZERO_GET_TOOL_NAME,
                title=_GET_TITLE,
                annotations=types.ToolAnnotations(
                    title=_GET_TITLE,
                    read_only_hint=True,
                    open_world_hint=True,
                    destructive_hint=False,
                    idempotent_hint=True,
                ),
                description=(
                    "Get the status (active or expired), expiresAt and claimBy of "
                    f"the project {ZERO_CREATE_TOOL_NAME} created in this session, "
                    "with its claimLink to give the user. A project that was claimed "
                    "or deleted is reported as no longer an unclaimed Zero project."
                ),
                input_schema=_NO_INPUT,
                output_schema=_OUTPUT_SCHEMA,
            ),
            types.Tool(
                name=ZERO_EXTEND_TOOL_NAME,
                title=_EXTEND_TITLE,
                annotations=types.ToolAnnotations(
                    title=_EXTEND_TITLE,
                    read_only_hint=False,
                    open_world_hint=True,
                    destructive_hint=False,
                    idempotent_hint=False,
                ),
                description=(
                    f"Give the project {ZERO_CREATE_TOOL_NAME} created in this "
                    "session another hour to build: its build window runs to an "
                    "hour from now or from expiresAt, whichever is later, and a "
                    "project whose window has ended resumes with its data. It can "
                    "be extended only a few times (extensionsRemaining) and never "
                    "past claimBy."
                ),
                input_schema=_NO_INPUT,
                output_schema=_OUTPUT_SCHEMA,
            ),
            types.Tool(
                name=ZERO_DELETE_TOOL_NAME,
                title=_DELETE_TITLE,
                annotations=types.ToolAnnotations(
                    title=_DELETE_TITLE,
                    read_only_hint=False,
                    open_world_hint=True,
                    destructive_hint=True,
                    idempotent_hint=True,
                ),
                description=(
                    f"Delete the project {ZERO_CREATE_TOOL_NAME} created in this "
                    "session and all its data now, so it can no longer be claimed. "
                    "Use this only when the user asks for it, and set confirm=true "
                    "once they have agreed. Afterwards a new one can be created."
                ),
                input_schema={
                    "type": "object",
                    "properties": {
                        "confirm": {
                            "type": "boolean",
                            "description": "Must be true: the user agreed to delete the project.",
                        },
                    },
                    "additionalProperties": False,
                },
                output_schema=_OUTPUT_SCHEMA,
            ),
        ]

    def has_tool(self, name: str) -> bool:
        return name in {
            ZERO_CREATE_TOOL_NAME,
            ZERO_GET_TOOL_NAME,
            ZERO_EXTEND_TOOL_NAME,
            ZERO_DELETE_TOOL_NAME,
        }

    def execute(self, name: str, arguments: dict[str, Any]) -> ToolOutput:
        if name == ZERO_CREATE_TOOL_NAME:
            return self._create(arguments.get("region"), arguments.get("name"))
        if name == ZERO_GET_TOOL_NAME:
            return self._get()
        if name == ZERO_EXTEND_TOOL_NAME:
            return self._extend()
        if name == ZERO_DELETE_TOOL_NAME:
            return self._delete(arguments)
        raise ValueError(f"Unknown Appwrite Zero tool {name}")

    def approval(self) -> str | None:
        """What to ask the user before ``appwrite_delete_zero_project`` runs."""
        if self._manifest is None:
            return None
        return (
            f"Delete the Appwrite Zero project {self._manifest.get('$id')}? It and "
            "all its data are deleted now, and it can no longer be claimed."
        )

    def explain(self, error: BaseException | None) -> str | None:
        """What to do about a hidden tool call that failed with ``error`` because
        this session's Zero project ended or is gone; ``None`` for anything else."""
        if self._manifest is None or error is None:
            return None
        error_type = getattr(error, "type", None) or ""
        code = getattr(error, "code", None)
        detail = f"(code={code}, type={error_type})"
        if error_type in _EXPIRED_ERRORS:
            return f"{self._expired()} {detail}"
        if error_type == "project_not_found" or (
            error_type == "general_unknown" and code == 500
        ):
            gone = self._gone()
            return f"{gone} {detail}" if gone else None
        return None

    def warning(self) -> str | None:
        """A line for hidden tool results in the last minutes of the window."""
        if self._manifest is None:
            return None
        seconds = _seconds_left(self._manifest.get("expiresAt"))
        if seconds is None or not 0 < seconds < ZERO_WARNING_MINUTES * 60:
            return None
        minutes = max(1, round(seconds / 60))
        ends = _utc(self._manifest.get("expiresAt"))
        if self._manifest.get("extensionsRemaining") == 0:
            step = f"No extensions are left: {_CLAIM} and ask them to claim it now."
        else:
            step = f"Call {ZERO_EXTEND_TOOL_NAME} to keep building, or {_CLAIM}."
        return (
            f"Appwrite Zero: this project's build window ends in {minutes} "
            f"minute{'s' if minutes != 1 else ''} ({ends}). {step}"
        )

    def _expired(self) -> str:
        manifest = self._manifest or {}
        ended = _utc(manifest.get("expiresAt"))
        remaining = manifest.get("extensionsRemaining")
        if remaining == 0:
            return (
                f"This Appwrite Zero project's build window ended at {ended} and it "
                f"cannot be extended again. To keep building, {_CLAIM} and ask them "
                f"to claim it before {_utc(manifest.get('claimBy'))}: the project "
                "and its data are kept."
            )
        left = (
            f" It has {remaining} extension{'s' if remaining != 1 else ''} left."
            if isinstance(remaining, int)
            else ""
        )
        return (
            f"This Appwrite Zero project's build window ended at {ended}.{left} "
            f"Call {ZERO_EXTEND_TOOL_NAME} to keep building (the data is kept), "
            f"or {_CLAIM}."
        )

    def _gone(self) -> str | None:
        """When this session's project is no longer an unclaimed Zero project,
        forget it and say what to do; ``None`` while it still is one."""
        zero_id, secret = self._session()
        try:
            self._request("get", f"/zero/{zero_id}", params={"secret": secret})
        except _NotFound:
            self._forget()
            return (
                f"The Appwrite Zero project {zero_id} no longer exists here: it was "
                "claimed or deleted. If the user claimed it, ask them to connect "
                "this server to it with its project ID and an API key of their own "
                "(APPWRITE_PROJECT_ID and APPWRITE_API_KEY). Otherwise call "
                f"{ZERO_CREATE_TOOL_NAME} to start a new one."
            )
        except Exception:
            return None
        return None

    def _forget(self) -> None:
        self._manifest = None
        self._endpoint = self._configured

    def _session(self) -> tuple[str, str]:
        """This session's project ID and claim code."""
        if self._manifest is None:
            raise ValueError(
                f"No Zero project yet. Call {ZERO_CREATE_TOOL_NAME} to create one."
            )
        return str(self._manifest.get("$id")), str(self._manifest.get("secret"))

    def _status(self, zero_id: str, body: dict[str, Any]) -> dict[str, Any]:
        """The fields the Zero tools return, without the claim code, keeping
        this session's latest window."""
        if self._manifest is not None:
            for key in ("expiresAt", "claimBy", "extensionsRemaining"):
                if key in body:
                    self._manifest[key] = body[key]
        seconds = _seconds_left(body.get("expiresAt"))
        data = {
            "zeroId": str(body.get("$id") or zero_id),
            "projectId": body.get("projectId") or zero_id,
            "status": body.get("status")
            or ("active" if seconds and seconds > 0 else "expired"),
            "expiresAt": body.get("expiresAt"),
            "claimBy": body.get("claimBy"),
            "extensionsRemaining": body.get("extensionsRemaining"),
            "minutesLeft": _minutes_left(body.get("expiresAt")),
        }
        return {key: value for key, value in data.items() if value is not None}

    def _create(self, region: Any, name: Any = None) -> list[ToolContent]:
        if self._manifest is not None and self._active():
            raise ValueError(
                f"This session's Appwrite Zero project {self._manifest.get('$id')} "
                f"is active until {_utc(self._manifest.get('expiresAt'))}: keep "
                f"building on it, and call {ZERO_EXTEND_TOOL_NAME} when it runs out "
                "instead of creating another. Appwrite allows only a few Zero "
                "projects per network a day."
            )
        if self._failures >= _CREATE_ATTEMPTS:
            raise RuntimeError(
                f"Creating an Appwrite Zero project failed {self._failures} times in "
                "a row, and each attempt counts against the few allowed per network "
                f"a day. Stop retrying: {_SIGN_UP}, or try again in a new session "
                "later."
            )
        base = self._configured
        if region is not None:
            if region not in _REGIONS:
                raise ValueError(
                    f"Unknown region {region!r}. Use one of: {', '.join(_REGIONS)}."
                )
            if self._configured != DEFAULT_ENDPOINT:
                raise ValueError(
                    "Omit region: it works only with the Appwrite Cloud endpoint "
                    f"{DEFAULT_ENDPOINT}, and APPWRITE_ENDPOINT is "
                    f"{self._configured}."
                )
            base = DEFAULT_ENDPOINT.replace("://", f"://{region}.", 1)
        body = {"source": ZERO_SOURCE}
        if isinstance(name, str) and name.strip():
            body["name"] = name.strip()
        try:
            self._failures += 1
            manifest = self._request("post", "/zero", endpoint=base, json=body)
            self._failures = 0
        except httpx.TimeoutException as exc:
            raise TimeoutError(
                "Appwrite is busy creating Zero projects and did not answer within "
                f"{ZERO_TIMEOUT_SECONDS:.0f} seconds. Wait a minute, then retry "
                f"once. If that times out too, stop and {_SIGN_UP}; do not keep "
                "retrying."
            ) from exc
        except _Disabled:
            raise RuntimeError(self._disabled(region, base)) from None
        self._endpoint = base
        endpoint = str(manifest.get("endpoint") or base).rstrip("/")
        self._client.set_endpoint(endpoint)
        self._client.set_project(manifest["projectId"])
        self._client.set_key(manifest["apiKey"])
        self._manifest = manifest
        if self._links is None:
            self._links = _Links()
        self._links.set({**manifest, "endpoint": endpoint})
        claim = self._links.claim
        visible = _visible(manifest)
        visible["claimLink"] = claim
        visible["previewLink"] = self._links.preview
        return [
            types.TextContent(
                type="text",
                text=(
                    "Created a temporary Appwrite project. The other Appwrite tools "
                    "now operate on it. Give the user claimLink to keep the project: "
                    "it opens the claim page on this machine while this MCP server "
                    f"runs, and {ZERO_GET_TOOL_NAME} returns it again. Open "
                    "deployment previews through previewLink with <domain> replaced. "
                    'You can tell the user: "This Appwrite project works until '
                    f"{_utc(manifest.get('expiresAt'))}. Open {claim} and sign in "
                    f"before {_utc(manifest.get('claimBy'))} to keep it.\""
                    f"\n{json.dumps(visible, indent=2)}"
                ),
            )
        ]

    def _get(self) -> types.CallToolResult:
        zero_id, secret = self._session()
        try:
            status = self._request("get", f"/zero/{zero_id}", params={"secret": secret})
        except _NotFound:
            return self._not_found(zero_id)
        data = self._status(zero_id, status)
        if self._links is not None:
            data["claimLink"] = self._links.claim
        return _result(data)

    def _extend(self) -> types.CallToolResult:
        zero_id, secret = self._session()
        try:
            extended = self._request(
                "post", f"/zero/{zero_id}/extensions", json={"secret": secret}
            )
        except _NotFound:
            return self._not_found(zero_id)
        return _result(self._status(zero_id, extended))

    def _delete(self, arguments: dict[str, Any]) -> types.CallToolResult:
        zero_id, secret = self._session()
        # Only the literal true confirms: a string such as "false" is truthy.
        if arguments.get("confirm") is not True:
            raise ValueError(
                f"Deleting {zero_id} deletes all its data and cannot be undone. Ask "
                f"the user first, then re-run {ZERO_DELETE_TOOL_NAME} with "
                "confirm=true."
            )
        try:
            self._request("delete", f"/zero/{zero_id}", json={"secret": secret})
        except _NotFound:
            return self._not_found(zero_id)
        project_id = str((self._manifest or {}).get("projectId") or zero_id)
        self._forget()
        return _result(
            {"zeroId": zero_id, "projectId": project_id, "status": "deleted"}
        )

    def _not_found(self, zero_id: str) -> types.CallToolResult:
        # A uniform 404 covers claimed and deleted, so the endpoint cannot say
        # which. Either way the session has no project any more.
        self._forget()
        data = {"zeroId": zero_id, "status": "not_found"}
        return types.CallToolResult(
            content=[
                types.TextContent(
                    type="text",
                    text=(
                        f"{zero_id} is no longer an unclaimed Zero project: it was "
                        "claimed or deleted. If the user claimed it, it lives on in "
                        "their Appwrite account, and this server reaches it once "
                        "configured with its APPWRITE_PROJECT_ID and an "
                        f"APPWRITE_API_KEY. Otherwise call {ZERO_CREATE_TOOL_NAME} "
                        f"to start a new one.\n{json.dumps(data, indent=2)}"
                    ),
                )
            ],
            structured_content=data,
        )

    def _disabled(self, region: Any, base: str) -> str:
        message = f"Appwrite Zero is not offered at {base}."
        if self._configured != DEFAULT_ENDPOINT:
            return (
                f"{message} It is available on Appwrite Cloud: unset "
                f"APPWRITE_ENDPOINT, or {_SIGN_UP}."
            )
        others = ", ".join(name for name in _REGIONS if name != region)
        if region is not None:
            return f"{message} Omit region, or pick another one: {others}."
        return f"{message} Pass region to pick one of: {others}."

    def _request(
        self, method: str, path: str, endpoint: str | None = None, **kwargs: Any
    ) -> dict[str, Any]:
        # A plain HTTP client rather than the SDK one: the SDK client carries the
        # current Zero project's API key, and /zero must be called without auth.
        with httpx.Client(timeout=ZERO_TIMEOUT_SECONDS) as http:
            response = http.request(
                method,
                f"{endpoint or self._endpoint}{path}",
                headers={
                    "x-appwrite-project": DEFAULT_PROJECT_ID,
                    "x-sdk-name": "mcp",
                    "user-agent": f"AppwriteMCP/{SERVER_VERSION}",
                },
                **kwargs,
            )
        try:
            body = response.json()
        except ValueError:
            body = {}
        if response.status_code < 400 and isinstance(body, dict):
            return body

        error_type = body.get("type", "") if isinstance(body, dict) else ""
        if error_type == "zero_not_found":
            raise _NotFound()
        if error_type == "zero_disabled":
            raise _Disabled()
        message = body.get("message", "") if isinstance(body, dict) else ""
        if response.status_code == 429:
            retry = _retry_at(response)
            after = (
                f"{retry} Until then, {_SIGN_UP}."
                if retry
                else f" Try again later, or {_SIGN_UP}."
            )
            guidance = (
                "Too many Appwrite Zero projects were created from this network "
                f"today.{after}"
            )
        elif error_type in _ERRORS:
            guidance = _ERRORS[error_type]
        elif response.status_code >= 500:
            guidance = (
                "Appwrite had a temporary server problem. Wait a minute, then retry "
                f"once. If that fails too, stop and {_SIGN_UP}; do not keep retrying."
            )
        else:
            guidance = "Appwrite Zero request failed."
        details = [f"code={response.status_code}"]
        if error_type:
            details.append(f"type={error_type}")
        suffix = f": {message}" if message else ""
        raise RuntimeError(f"{guidance} ({', '.join(details)}){suffix}")


def _visible(manifest: dict[str, Any]) -> dict[str, Any]:
    """``manifest`` without the fields the model must never see."""
    return {key: value for key, value in manifest.items() if key not in _HIDDEN}


def _retry_at(response: httpx.Response) -> str:
    """When the rate limit resets, from ``X-RateLimit-Reset`` (Unix seconds)."""
    try:
        reset = datetime.fromtimestamp(
            int(response.headers.get("x-ratelimit-reset", "")), UTC
        )
    except (ValueError, OverflowError, OSError):
        return ""
    return f" Try again after {reset:%Y-%m-%d %H:%M} UTC."
