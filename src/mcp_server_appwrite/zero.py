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
"""

from __future__ import annotations

import http.server
import json
import re
import secrets
import threading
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
    ZERO_GET_TOOL_NAME,
    ZERO_SOURCE,
    ZERO_TIMEOUT_SECONDS,
)

ToolContent = types.TextContent | types.ImageContent | types.EmbeddedResource

_CREATE_TITLE = "Create Appwrite Zero project"
_GET_TITLE = "Get Appwrite Zero project"
_REGIONS = [region.value for region in Region]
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
        "ask the user to sign up for Appwrite and configure APPWRITE_PROJECT_ID "
        "and APPWRITE_API_KEY."
    ),
    "zero_disabled": "Appwrite Zero is not enabled on this Appwrite endpoint.",
}


class _NotFound(Exception):
    """``zero_not_found``: the project is no longer an unclaimed Zero project."""


class _Links:
    """Loopback redirects to Zero projects' claim pages and preview domains.

    ``GET /claim/<token>/<projectId>`` redirects to that project's ``claimUrl``
    and ``GET /preview/<token>/<projectId>/<domain>`` to
    ``https://<domain>/__appwrite/zero?token=<accessToken>``, but only for a
    domain the project has a proxy rule for, so the access token never goes to
    a host the caller picked. Each project keeps its own links. A wrong token,
    an unknown project or any other path is a bare 404, and no response body
    carries a secret.
    """

    def __init__(self):
        token = secrets.token_urlsafe(32)
        manifests: dict[str, dict[str, Any]] = {}
        self._manifests = manifests

        class Handler(http.server.BaseHTTPRequestHandler):
            def do_GET(self):
                parts = self.path.split("?", 1)[0].split("/")
                if (
                    len(parts) < 4
                    or parts[0]
                    or not secrets.compare_digest(parts[2].encode(), token.encode())
                    or parts[3] not in manifests
                ):
                    return self._send(404)
                kind, manifest, rest = parts[1], manifests[parts[3]], parts[4:]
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
        self._token = token

    def add(self, manifest: dict[str, Any]) -> None:
        self._manifests[manifest["projectId"]] = manifest

    def manifest(self, project: Any) -> dict[str, Any] | None:
        return self._manifests.get(project)

    def claim(self, project: str) -> str:
        return f"{self._base}/claim/{self._token}/{project}"

    def preview(self, project: str) -> str:
        return f"{self._base}/preview/{self._token}/{project}/<domain>"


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
        # Where each project created in this session was created, for its status.
        self._bases: dict[str, str] = {}

    @property
    def ready(self) -> bool:
        return self._manifest is not None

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
                    "is the region nearest to this machine."
                ),
                input_schema={
                    "type": "object",
                    "properties": {
                        "region": {
                            "type": "string",
                            "enum": _REGIONS,
                            "description": "Appwrite Cloud region for the project. Defaults to the nearest one.",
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
                    "an unclaimed Appwrite Zero project. Defaults to the project "
                    f"{ZERO_CREATE_TOOL_NAME} created in this session, and then also "
                    "returns its claimLink to give the user. A project "
                    "that was claimed or deleted is reported as no longer an "
                    "unclaimed Zero project."
                ),
                input_schema={
                    "type": "object",
                    "properties": {
                        "zero_id": {
                            "type": "string",
                            "description": "Zero project ID ($id, the same as projectId). Defaults to this session's.",
                        },
                        "secret": {
                            "type": "string",
                            "description": "Claim code of a Zero project created elsewhere. Defaults to this session's.",
                        },
                    },
                    "additionalProperties": False,
                },
            ),
        ]

    def has_tool(self, name: str) -> bool:
        return name in {ZERO_CREATE_TOOL_NAME, ZERO_GET_TOOL_NAME}

    def execute(self, name: str, arguments: dict[str, Any]) -> list[ToolContent]:
        if name == ZERO_CREATE_TOOL_NAME:
            return self._create(arguments.get("region"))
        if name == ZERO_GET_TOOL_NAME:
            return self._get(arguments)
        raise ValueError(f"Unknown Appwrite Zero tool {name}")

    def _create(self, region: Any) -> list[ToolContent]:
        base = self._configured
        if region is not None:
            if region not in _REGIONS:
                raise ValueError(
                    f"Unknown region {region!r}. Use one of: {', '.join(_REGIONS)}."
                )
            if self._configured != DEFAULT_ENDPOINT:
                raise ValueError(
                    f"region works only with the Appwrite Cloud endpoint "
                    f"{DEFAULT_ENDPOINT}; APPWRITE_ENDPOINT is {self._configured}. "
                    "Unset it or omit region."
                )
            base = DEFAULT_ENDPOINT.replace("://", f"://{region}.", 1)
        manifest = self._request(
            "post", "/zero", endpoint=base, json={"source": ZERO_SOURCE}
        )
        self._endpoint = base
        endpoint = str(manifest.get("endpoint") or base).rstrip("/")
        self._client.set_endpoint(endpoint)
        self._client.set_project(manifest["projectId"])
        self._client.set_key(manifest["apiKey"])
        self._manifest = manifest
        if self._links is None:
            self._links = _Links()
        self._links.add({**manifest, "endpoint": endpoint})
        self._bases[manifest["projectId"]] = base
        claim = self._links.claim(manifest["projectId"])
        visible = _visible(manifest)
        visible["claimLink"] = claim
        visible["previewLink"] = self._links.preview(manifest["projectId"])
        return [
            types.TextContent(
                type="text",
                text=(
                    "Created a temporary Appwrite project. The other Appwrite tools "
                    "now operate on it. Give the user claimLink to keep the project: "
                    "it opens the claim page on this machine while this MCP server "
                    f"runs, and {ZERO_GET_TOOL_NAME} returns it again. Open "
                    "deployment previews through previewLink with <domain> replaced. "
                    f'You can tell the user: "Open {claim} and sign in '
                    f"before {manifest.get('claimBy')} to keep this Appwrite "
                    f'project."\n{json.dumps(visible, indent=2)}'
                ),
            )
        ]

    def _get(self, arguments: dict[str, Any]) -> list[ToolContent]:
        manifest = self._manifest or {}
        zero_id = arguments.get("zero_id", arguments.get("zeroId")) or manifest.get(
            "$id"
        )
        created = self._links.manifest(zero_id) if self._links else None
        secret = arguments.get("secret") or (created or manifest).get("secret")
        if not zero_id or not secret:
            raise ValueError(
                f"zero_id and secret are required until {ZERO_CREATE_TOOL_NAME} "
                "has created a project in this session."
            )
        try:
            status = self._request(
                "get",
                f"/zero/{zero_id}",
                endpoint=self._bases.get(zero_id),
                params={"secret": secret},
            )
        except _NotFound:
            # A uniform 404 covers claimed, deleted, unknown ID and wrong secret,
            # so the endpoint cannot say which.
            return [
                types.TextContent(
                    type="text",
                    text=(
                        f"{zero_id} is no longer an unclaimed Zero project: it was "
                        "claimed or deleted (or the ID or secret is wrong). If the "
                        "user claimed it, it lives on in their Appwrite account."
                    ),
                )
            ]
        visible = _visible(status)
        if self._links is not None and created is not None:
            visible["claimLink"] = self._links.claim(zero_id)
        return [types.TextContent(type="text", text=json.dumps(visible, indent=2))]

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
        message = body.get("message", "") if isinstance(body, dict) else ""
        if response.status_code == 429:
            guidance = (
                "Too many Appwrite Zero projects were created from this network. "
                "Ask the user to sign up for Appwrite and configure "
                "APPWRITE_PROJECT_ID and APPWRITE_API_KEY, or try again later."
            )
        else:
            guidance = _ERRORS.get(error_type, "Appwrite Zero request failed.")
        details = [f"code={response.status_code}"]
        if error_type:
            details.append(f"type={error_type}")
        suffix = f": {message}" if message else ""
        raise RuntimeError(f"{guidance} ({', '.join(details)}){suffix}")


def _visible(manifest: dict[str, Any]) -> dict[str, Any]:
    """``manifest`` without the fields the model must never see."""
    return {key: value for key, value in manifest.items() if key not in _HIDDEN}
