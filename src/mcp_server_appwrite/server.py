from __future__ import annotations

import argparse
import asyncio
import base64
import importlib
import inspect
import ipaddress
import json
import mimetypes
import os
import pkgutil
import re
import socket
import sys
import time
from collections.abc import Mapping, Sequence
from dataclasses import dataclass
from datetime import date, datetime
from decimal import Decimal
from enum import Enum
from pathlib import Path
from types import UnionType
from typing import Any, Union, cast, get_args, get_origin
from urllib.parse import unquote, urljoin, urlsplit, urlunsplit

import httpx
import mcp.server.stdio
import mcp.types as types
from anyio import to_thread
from appwrite_console.client import Client
from appwrite_console.enums.browser import Browser
from appwrite_console.exception import AppwriteException
from appwrite_console.input_file import InputFile
from appwrite_console.service import Service as _SdkService
from appwrite_console.utils.deprecated import deprecated
from dotenv import find_dotenv, load_dotenv
from mcp import MCPError
from mcp.server import NotificationOptions, Server, ServerRequestContext
from mcp.server.auth.middleware.auth_context import get_access_token
from mcp.server.subscriptions import InMemorySubscriptionBus, ListenHandler
from mcp.types import CLIENT_INFO_META_KEY, INVALID_PARAMS

from . import confirmation, error_monitoring, flags, legacy, telemetry
from .apps import protocol as apps
from .catalog_policy import (
    API_KEY_PROFILE,
    OAUTH_PROFILE,
    CatalogProfile,
    context_scope,
    method_allowed,
)
from .constants import (
    CACHE_TTL_SECONDS,
    CATALOG_URI,
    DEFAULT_ENDPOINT,
    DEFAULT_REGION,
    DEFAULT_TRANSPORT,
    EXCLUDED_SERVICES,
    FETCH_MAX_REDIRECTS,
    FETCH_TIMEOUT_SECONDS,
    HOSTED_PATH_GUIDANCE,
    MAX_FETCH_BYTES,
    MAX_HOSTED_BINARY_RESPONSE_BYTES,
    MAX_INLINE_BYTES,
    SERVER_ICON_URL,
    SERVER_VERSION,
    SERVER_WEBSITE_URL,
    TRANSPORTS,
    VALIDATION_SERVICE_ORDER,
    ZERO_DELETE_TOOL_NAME,
)
from .context import (
    _normalize_sample_limit,
    _normalize_service_detail,
    get_appwrite_context,
)
from .docs_search import DocsSearch
from .error_classification import (
    HostedBinaryResponseTooLarge,
    InvalidToolInput,
    WriteDeclined,
    is_response_parse_error,
)
from .events import egress
from .events import protocol as events
from .events.ingress import Ingress
from .events.streams import Streams
from .events.subscriptions import Subscriptions
from .feedback import Feedback
from .headers import environment, scoped, set_environment
from .instructions import build_instructions, load_description
from .operator import Operator, ToolOutput, _parse_tool_name
from .read_client import ReadClient
from .redaction import note, redact, redact_payload
from .service import Service
from .tool_manager import ToolManager
from .zero import Zero


def _discover_service_classes() -> dict[str, type]:
    """Discover every Appwrite SDK service class, keyed by its module name
    (e.g. ``"tables_db" -> TablesDB``). The module name is used as the tool-name
    prefix. The catalog/schema is built once from these classes; at execution time
    the matching class is re-instantiated on a per-request client (see
    ``resolve_client``)."""
    import appwrite_console.services as services_pkg

    discovered: dict[str, type] = {}
    for module_info in pkgutil.iter_modules(services_pkg.__path__):
        name = module_info.name
        if name in EXCLUDED_SERVICES:
            continue
        module = importlib.import_module(f"appwrite_console.services.{name}")
        for _, cls in inspect.getmembers(module, inspect.isclass):
            if (
                issubclass(cls, _SdkService)
                and cls is not _SdkService
                and cls.__module__ == module.__name__
            ):
                discovered[name] = cls
                break
    return discovered


# Maps the MCP service name (tool-name prefix) to its Appwrite SDK service class.
SERVICE_CLASSES: dict[str, type] = _discover_service_classes()

# The SDK's ``@deprecated`` wraps every method in the same inner function, so a
# deprecated method is one whose code is that wrapper's.
_DEPRECATED_CODE = getattr(deprecated(lambda: None), "__code__")

_ELICITATION_OUTCOMES: dict[str, telemetry.ElicitationOutcome] = {
    "accept": "accepted",
    "decline": "declined",
    "cancel": "cancelled",
}


@dataclass(frozen=True)
class AppwriteConfig:
    project_id: str
    api_key: str
    endpoint: str
    environment_id: str | None = None
    """A project environment (Appwrite Cloud) to act in instead of the project:
    ``project_id`` stays the project's ID, as ``X-Appwrite-Project`` takes it."""


def _log_startup(message: str) -> None:
    print(f"[appwrite-mcp] {message}", file=sys.stderr, flush=True)


def _transport_arg(value: str) -> str:
    if value not in TRANSPORTS:
        raise argparse.ArgumentTypeError(
            f"invalid choice: {value!r} (choose from 'http', 'stdio')"
        )
    return value


def parse_args(argv: list[str] | None = None):
    parser = argparse.ArgumentParser(description="Appwrite MCP Server")
    parser.add_argument(
        "--transport",
        type=_transport_arg,
        default=os.getenv("MCP_TRANSPORT", DEFAULT_TRANSPORT),
        help="MCP transport to serve (default $MCP_TRANSPORT or stdio).",
    )
    parser.add_argument(
        "--host",
        default=os.getenv("HOST", "0.0.0.0"),
        help="Bind host for the HTTP server (default $HOST or 0.0.0.0).",
    )
    parser.add_argument(
        "--port",
        type=int,
        default=int(os.getenv("PORT", "8000")),
        help="Bind port for the HTTP server (default $PORT or 8000).",
    )
    flags.register_cli_args(parser)
    legacy.register_cli_args(parser)
    args = parser.parse_args(argv)
    try:
        args.transport = _transport_arg(args.transport)
    except argparse.ArgumentTypeError as exc:
        parser.error(str(exc))
    return args


def load_environment() -> None:
    cwd_dotenv = Path.cwd() / ".env"
    if cwd_dotenv.exists():
        load_dotenv(dotenv_path=cwd_dotenv)
        return

    discovered_dotenv = find_dotenv(usecwd=True)
    if discovered_dotenv:
        load_dotenv(dotenv_path=discovered_dotenv)


def _normalize_endpoint(endpoint: str) -> str:
    """Normalize Appwrite API base URLs used by the stdio transport.

    Trailing slashes break some SDK path joins. A host with no ``/v1`` suffix is
    a common self-hosted misconfig (Console URL pasted instead of the API base),
    so append ``/v1`` when the URL has no path.
    """
    cleaned = endpoint.strip().rstrip("/")
    split = urlsplit(cleaned)
    if split.scheme and split.netloc and split.path in ("", "/"):
        return f"{cleaned}/v1"
    return cleaned


def load_appwrite_config() -> AppwriteConfig:
    load_environment()

    project_id = os.getenv("APPWRITE_PROJECT_ID")
    api_key = os.getenv("APPWRITE_API_KEY")
    endpoint = _normalize_endpoint(os.getenv("APPWRITE_ENDPOINT", DEFAULT_ENDPOINT))
    environment_id = (os.getenv("APPWRITE_ENVIRONMENT_ID") or "").strip() or None

    if not project_id or not api_key:
        raise ValueError(
            "APPWRITE_PROJECT_ID and APPWRITE_API_KEY must be set in environment variables"
        )

    return AppwriteConfig(
        project_id=project_id,
        api_key=api_key,
        endpoint=endpoint,
        environment_id=environment_id,
    )


def _configure_mcp_client_headers(client: Client) -> Client:
    current_user_agent = client._global_headers.get("user-agent", "")
    suffix_start = current_user_agent.find(" ")
    suffix = current_user_agent[suffix_start:] if suffix_start != -1 else ""

    client.add_header("x-sdk-name", "mcp")
    client.add_header("user-agent", f"AppwriteMCP/{SERVER_VERSION}{suffix}")
    return client


def build_client(config: AppwriteConfig | None = None) -> Client:
    config = config or load_appwrite_config()
    client = ReadClient()
    client.set_endpoint(config.endpoint)
    client.set_project(config.project_id)
    client.set_key(config.api_key)
    if config.environment_id:
        set_environment(client, config.environment_id)
    return _configure_mcp_client_headers(client)


def build_introspection_client() -> Client:
    """A credential-less client used only to introspect SDK methods for schema
    generation. It never makes API calls, so no project/key is required."""
    client = Client()
    client.set_endpoint(os.getenv("APPWRITE_ENDPOINT", DEFAULT_ENDPOINT))
    return _configure_mcp_client_headers(client)


def build_client_for_request(
    project_id: str,
    bearer_token: str,
    endpoint: str | None = None,
    target_project: str | None = None,
    organization_id: str | None = None,
    environment_id: str | None = None,
) -> Client:
    """Build a per-request client authenticated with a user's OAuth2 access token.
    The Appwrite REST API accepts the OAuth2 access token directly as a Bearer token
    and resolves the user + granted scopes from it.

    The token authenticates against the Appwrite console project. To act on one of
    the user's own projects, pass ``target_project``: it is sent as the
    ``X-Appwrite-Project`` header so the same console token operates on that
    project's data. ``organization_id`` sets ``X-Appwrite-Organization`` for
    org-scoped console operations (e.g. creating a project).

    Targeting a real project also sends ``X-Appwrite-Mode: admin``. Admin mode is
    what lets a console-issued token be recognized across projects (resolving the
    user as the project owner); without it the token is not a valid identity on
    another project and the request falls back to the guest role. Admin mode is
    only valid against a real project — the API rejects it on the console project —
    so it is not sent for ``organization_id``-only (console) operations.

    ``environment_id`` acts in one of ``target_project``'s environments: it is
    sent as ``X-Appwrite-Environment`` next to the project's own ID."""
    client = ReadClient()
    client.set_endpoint(endpoint or os.getenv("APPWRITE_ENDPOINT", DEFAULT_ENDPOINT))
    client.set_project(target_project or project_id)
    client.set_bearer(bearer_token)
    client = _configure_mcp_client_headers(client)
    if target_project:
        # Generated service methods read the project from client config. Keep the
        # global header too for raw client.call() paths used by this server.
        client.add_header("x-appwrite-project", target_project)
        # Admin mode lets the console-issued token be recognized on another project
        # (as the owner) instead of falling back to guest. It is only valid when
        # targeting a real project — the API rejects admin mode on the console
        # project itself — so it is gated on target_project, not organization_id.
        client.set_mode("admin")
        if environment_id:
            set_environment(client, environment_id)
    if organization_id:
        client.set_organization(organization_id)
    return client


# Appwrite Cloud is multi-region: project metadata is global (any gateway can
# list projects), but a project's data plane lives only in its home region and
# must be addressed through the region subdomain (e.g.
# ``https://sgp.cloud.appwrite.io/v1``); other gateways reject project-scoped
# calls with 401 general_access_forbidden. Regions are looked up once per
# project via the console API and cached briefly; the 'default' sentinel is
# cached like any region, so a project that migrates regions may be routed to
# its old home for up to CACHE_TTL_SECONDS.
_project_region_cache: dict[str, tuple[str, float]] = {}


def resolve_region_endpoint(base_endpoint: str, region: str | None) -> str:
    """Return the endpoint for a project homed in ``region`` by prefixing the
    region subdomain onto the configured endpoint. Single-region deployments
    (which report the ``default`` region), malformed regions, and endpoints
    already prefixed with the region pass through unchanged."""
    if not region or region == DEFAULT_REGION or not region.isalnum():
        return base_endpoint
    split = urlsplit(base_endpoint)
    hostname = split.hostname or ""
    if not hostname or hostname.startswith(f"{region}."):
        return base_endpoint
    if "@" in split.netloc:
        # Prefixing the netloc would land the region on the userinfo, not the
        # host; credential-bearing endpoints are never regional, so pass through.
        return base_endpoint
    return urlunsplit(split._replace(netloc=f"{region}.{split.netloc}"))


def _lookup_project_region(
    console_project_id: str, bearer_token: str, target_project: str
) -> str | None:
    """Fetch ``target_project``'s home region from the console API. Project
    metadata is global, so this succeeds from any gateway. Successful lookups
    are cached; on failure the caller falls back to the configured endpoint,
    preserving the previous behavior."""
    cached = _project_region_cache.get(target_project)
    if cached and cached[1] > time.monotonic():
        return cached[0]
    client = build_client_for_request(console_project_id, bearer_token)
    try:
        project = client.call(
            "get",
            f"/projects/{target_project}",
            # The SDK does not turn set_project into a header on raw call();
            # send the console project header explicitly (as context.py does).
            headers={
                "accept": "application/json",
                "x-appwrite-project": console_project_id,
            },
            params={},
        )
    except Exception:
        return None
    region = project.get("region") if isinstance(project, dict) else None
    if not isinstance(region, str) or not region:
        return None
    _project_region_cache[target_project] = (
        region,
        time.monotonic() + CACHE_TTL_SECONDS,
    )
    return region


def resolve_client(
    target_project: str | None = None,
    organization_id: str | None = None,
    environment_id: str | None = None,
) -> Client:
    """Build the Appwrite client for the current request from its OAuth access
    token. The token is read from the request context populated by the auth
    middleware and carries the project it was issued for (the console). Pass
    ``target_project``/``organization_id`` to scope the call to one of the user's
    own projects/organizations, and ``environment_id`` to act in one of the target
    project's environments. Project-scoped calls are routed to the target
    project's home-region endpoint (see ``resolve_region_endpoint``), which is
    its environments' region too."""
    access_token = get_access_token()
    if access_token is None:
        raise RuntimeError("No authenticated Appwrite access token in request context.")

    claims = access_token.claims or {}
    project_id = claims.get("project_id")
    if not project_id:
        raise RuntimeError("Authenticated token is missing a project identifier.")

    base_endpoint = os.getenv("APPWRITE_ENDPOINT", DEFAULT_ENDPOINT)
    endpoint = base_endpoint
    if target_project:
        region = _lookup_project_region(project_id, access_token.token, target_project)
        endpoint = resolve_region_endpoint(base_endpoint, region)
    return build_client_for_request(
        project_id,
        access_token.token,
        endpoint=endpoint,
        target_project=target_project,
        organization_id=organization_id,
        environment_id=environment_id,
    )


def register_services(
    client: Client, *, profile: CatalogProfile = OAUTH_PROFILE
) -> ToolManager:
    tools_manager = ToolManager()
    for name, service_cls in SERVICE_CLASSES.items():
        service_instance = service_cls(client)
        allowed_methods = frozenset(
            method_name
            for method_name, method in inspect.getmembers(
                service_instance, predicate=inspect.ismethod
            )
            if method_allowed(profile, name, method_name)
        )
        if not allowed_methods:
            continue
        tools_manager.register_service(
            Service(
                service_instance,
                name,
                allowed_methods=allowed_methods,
                context_scope=context_scope(name),
                binary_response_limit=(
                    MAX_HOSTED_BINARY_RESPONSE_BYTES
                    if profile == OAUTH_PROFILE
                    else None
                ),
            )
        )
    return tools_manager


def _validate_service(service: Service) -> None:
    match service.service_name:
        case "tables_db" | "users" | "teams" | "functions" | "sites":
            service.service.list()
        case "storage":
            service.service.list_buckets()
        case "analytics":
            service.service.list_properties()
        case "messaging":
            service.service.list_messages()
        case "locale":
            service.service.list_codes()
        case "avatars":
            service.service.get_browser(Browser.GOOGLE_CHROME.value, width=1, height=1)
        case _:
            raise ValueError(
                f"No startup validation probe configured for service '{service.service_name}'"
            )


def validate_services(tools_manager: ToolManager) -> None:
    """Probe Appwrite until one configured service succeeds.

    Tries ``VALIDATION_SERVICE_ORDER`` in order so an API key that lacks
    ``tables_db``/databases scopes can still pass via ``users``, ``teams``,
    etc. Failing the first probe alone used to kill the stdio process before
    the MCP handshake, which MCP clients surface as opaque reconnect errors
    (for example Cursor ``-32000``).
    """
    if not tools_manager.services:
        return

    services_by_name = {
        service.service_name: service for service in tools_manager.services
    }
    probe_errors: list[str] = []

    for service_name in VALIDATION_SERVICE_ORDER:
        service = services_by_name.get(service_name)
        if service is None:
            continue

        _log_startup(f"Validating startup access via {service.service_name}")
        try:
            _validate_service(service)
        except AppwriteException as exc:
            probe_errors.append(
                f"- {service.service_name}: {_format_appwrite_error(exc)}"
            )
            _log_startup(
                f"Startup probe via {service.service_name} failed; trying next service"
            )
            continue
        except Exception as exc:
            probe_errors.append(f"- {service.service_name}: {exc}")
            _log_startup(
                f"Startup probe via {service.service_name} failed; trying next service"
            )
            continue

        _log_startup(f"Validated startup access via {service.service_name}")
        return

    if not probe_errors:
        return

    raise RuntimeError(
        "Appwrite startup validation failed during the minimal startup probe. "
        "Check your endpoint, project ID, API key, and required scopes. "
        "The API key needs read access to at least one of: "
        + ", ".join(VALIDATION_SERVICE_ORDER)
        + ".\n"
        + "\n".join(probe_errors)
    )


def _unwrap_optional_type(py_type: Any) -> Any:
    origin = get_origin(py_type)
    if origin not in (UnionType, Union):
        return py_type

    args = [arg for arg in get_args(py_type) if arg is not type(None)]
    if len(args) == 1:
        return args[0]
    return py_type


def _coerce_enum(enum_type: type[Enum], value: Any, param_name: str) -> Any:
    if isinstance(value, enum_type):
        return value.value

    try:
        return enum_type(value).value
    except ValueError as exc:
        valid_values = ", ".join(str(member.value) for member in enum_type)
        raise InvalidToolInput(
            f"Invalid value for '{param_name}'. Expected one of: {valid_values}"
        ) from exc


# Upload behavior is configured once per server process at build time, since a given
# process serves exactly one transport.
#   stdio: local filesystem paths are read directly; URL fetch also allowed.
#   http : the server runs remotely with no access to the client's filesystem, so local
#          paths are rejected with guidance; uploads come via URL fetch or inline bytes.
_UPLOAD_TRANSPORT: str = "stdio"


def _configure_uploads(transport: str) -> None:
    """Set the upload mode for this server process. Called once from build_mcp_server."""
    global _UPLOAD_TRANSPORT
    _UPLOAD_TRANSPORT = transport


_REDIRECT_STATUS_CODES = frozenset({301, 302, 303, 307, 308})


class _FetchFailed(Exception):
    """Internal fetch failure. Logged server-side; callers see a generic ValueError."""


@dataclass(frozen=True)
class _PinnedFetchTarget:
    """A URL rewritten to a validated IP, with Host/SNI kept on the original host."""

    request_url: str
    headers: dict[str, str]
    extensions: dict[str, Any]


def _ascii_hostname(host: str) -> str:
    try:
        return host.encode("idna").decode("ascii")
    except UnicodeError:
        return host


_MISSING_HOST_ERRORS = frozenset(
    code
    for code in (socket.EAI_NONAME, getattr(socket, "EAI_NODATA", None))
    if code is not None
)
"""``getaddrinfo`` errors that mean the host does not exist."""


def _pin_fetch_target(url: str) -> _PinnedFetchTarget:
    """Resolve once, refuse non-public IPs, and pin TCP to a validated address.

    This is the SSRF guard for server-side URL fetches: it stops the model from
    making the hosted server reach internal services, loopback, or the cloud
    metadata endpoint (169.254.169.254). Connecting to the IP we just validated
    (while sending the original hostname as Host and TLS SNI) closes the
    resolve-then-reconnect DNS-rebinding gap without weakening certificate
    verification.
    """
    parts = urlsplit(url)
    if parts.scheme not in ("http", "https"):
        raise InvalidToolInput(
            f"Unsupported URL scheme '{parts.scheme}' — only http and https are allowed."
        )
    host = parts.hostname
    if not host:
        raise InvalidToolInput("URL is missing a host.")

    try:
        port = parts.port or (443 if parts.scheme == "https" else 80)
    except ValueError as exc:
        raise InvalidToolInput("URL has an invalid port.") from exc

    try:
        infos = socket.getaddrinfo(host, port, type=socket.SOCK_STREAM)
    except socket.gaierror as exc:
        # A host that does not exist is the model's mistake; a lookup that
        # failed for now (EAI_AGAIN, a resolver outage) is ours.
        missing = exc.errno in _MISSING_HOST_ERRORS
        raise (InvalidToolInput if missing else ValueError)(
            f"Could not resolve host '{host}'."
        ) from exc
    if not infos:
        raise ValueError(f"Could not resolve host '{host}'.")

    addrs = [str(info[4][0]) for info in infos]
    for addr in addrs:
        if not egress.permitted(ipaddress.ip_address(addr)):
            raise InvalidToolInput(
                "Refusing to fetch a URL that resolves to a private, loopback, or "
                "link-local address."
            )

    try:
        ipaddress.ip_address(host)
    except ValueError:
        pass
    else:
        request_url = urlunsplit(
            (parts.scheme, parts.netloc, parts.path, parts.query, "")
        )
        return _PinnedFetchTarget(request_url, {}, {})

    ipv4_addrs = [addr for addr in addrs if ":" not in addr]
    pinned_ip = ipv4_addrs[0] if ipv4_addrs else addrs[0]
    host_for_url = f"[{pinned_ip}]" if ":" in pinned_ip else pinned_ip
    default_port = 443 if parts.scheme == "https" else 80
    netloc = host_for_url if port == default_port else f"{host_for_url}:{port}"
    request_url = urlunsplit((parts.scheme, netloc, parts.path, parts.query, ""))

    ascii_host = _ascii_hostname(host)
    host_header = f"{ascii_host}:{parts.port}" if parts.port is not None else ascii_host
    headers = {"Host": host_header}
    extensions: dict[str, Any] = {}
    if parts.scheme == "https":
        extensions["sni_hostname"] = ascii_host
    return _PinnedFetchTarget(request_url, headers, extensions)


def _validate_fetch_url(url: str) -> None:
    """Reject non-http(s) schemes and hosts that resolve to non-public addresses."""
    _pin_fetch_target(url)


def _response_header(resp: httpx.Response, name: str) -> str:
    value = resp.headers.get(name)
    if value is not None:
        return value
    for key, header_value in resp.headers.items():
        if str(key).lower() == name.lower():
            return str(header_value)
    return ""


def _generic_fetch_error(param_name: str) -> ValueError:
    return ValueError(f"Failed to fetch file from URL for '{param_name}'.")


def _derive_filename(resp: httpx.Response, url: str) -> str:
    """Best-effort filename from Content-Disposition, then the URL path, then a fallback."""
    disposition = resp.headers.get("content-disposition", "")
    match = re.search(
        r"filename\*?=(?:[^']*'[^']*')?\"?([^\";]+)\"?", disposition, re.IGNORECASE
    )
    candidate = ""
    if match:
        candidate = unquote(match.group(1)).strip().strip('"')
    if not candidate:
        segment = urlsplit(url).path.rstrip("/").rsplit("/", 1)[-1]
        candidate = unquote(segment).strip()
    # Sanitize to a bare filename — strip any directory components or traversal.
    candidate = candidate.replace("\\", "/").rsplit("/", 1)[-1]
    if candidate in ("", ".", ".."):
        mime_type = (resp.headers.get("content-type") or "").split(";")[0].strip()
        extension = mimetypes.guess_extension(mime_type) if mime_type else None
        candidate = f"upload{extension}" if extension else "upload"
    return candidate


def _fetch_input_file(url: str, param_name: str) -> InputFile:
    """Download a public URL (SSRF-guarded, size-capped) into an in-memory InputFile.

    Redirects are followed manually. Every hop — the caller-supplied URL and each
    ``Location`` — is resolved and validated *before* a connection to that hop is
    opened, so a public host cannot bounce the server onto a private address.
    """
    # Caller-supplied URL keeps a specific validation error (scheme / DNS / private).
    target = _pin_fetch_target(url)
    logical_url = url

    try:
        with httpx.Client(
            timeout=FETCH_TIMEOUT_SECONDS,
            follow_redirects=False,
            limits=httpx.Limits(max_connections=1),
        ) as client:
            for redirects in range(FETCH_MAX_REDIRECTS + 1):
                with client.stream(
                    "GET",
                    target.request_url,
                    headers=target.headers or None,
                    extensions=target.extensions or None,
                ) as resp:
                    location = _response_header(resp, "location").strip()
                    if resp.status_code in _REDIRECT_STATUS_CODES and location:
                        if redirects >= FETCH_MAX_REDIRECTS:
                            raise _FetchFailed("too many redirects")
                        next_url = urljoin(logical_url, location)
                        try:
                            target = _pin_fetch_target(next_url)
                        except ValueError as exc:
                            raise _FetchFailed(str(exc)) from exc
                        logical_url = next_url
                        continue

                    if resp.status_code >= 400:
                        raise _FetchFailed(f"upstream status {resp.status_code}")

                    declared = resp.headers.get("content-length")
                    if declared is not None and declared.isdigit():
                        if int(declared) > MAX_FETCH_BYTES:
                            raise InvalidToolInput(
                                f"File at URL for '{param_name}' is too large "
                                f"({declared} bytes); max is {MAX_FETCH_BYTES} bytes."
                            )

                    chunks: list[bytes] = []
                    total = 0
                    for chunk in resp.iter_bytes():
                        total += len(chunk)
                        if total > MAX_FETCH_BYTES:
                            raise InvalidToolInput(
                                f"File at URL for '{param_name}' exceeds the max of "
                                f"{MAX_FETCH_BYTES} bytes."
                            )
                        chunks.append(chunk)

                    data = b"".join(chunks)
                    mime_type = (
                        (resp.headers.get("content-type") or "").split(";")[0].strip()
                    )
                    filename = _derive_filename(resp, url)
                    return InputFile.from_bytes(data, filename, mime_type or None)

            raise _FetchFailed("too many redirects")
    except ValueError:
        raise
    except Exception as exc:
        _log_startup(f"InputFile URL fetch failed for '{param_name}': {exc}")
        raise _generic_fetch_error(param_name) from exc


def _coerce_inline_content(value: Mapping, param_name: str) -> InputFile:
    filename = value.get("filename")
    content = value.get("content")
    if content is None:
        raise InvalidToolInput(f"Missing inline 'content' for '{param_name}'.")
    encoding = str(value.get("encoding", "utf-8")).lower()
    if encoding == "base64":
        try:
            data = base64.b64decode(content)
        except Exception as exc:
            raise InvalidToolInput(
                f"Invalid base64 content for '{param_name}'."
            ) from exc
    elif encoding == "utf-8":
        data = str(content).encode("utf-8")
    else:
        raise InvalidToolInput(
            f"Invalid encoding for '{param_name}'. Expected 'utf-8' or 'base64'."
        )

    if len(data) > MAX_INLINE_BYTES:
        raise InvalidToolInput(
            f"Inline content for '{param_name}' is too large "
            f"({len(data)} bytes, max {MAX_INLINE_BYTES}). For larger files pass "
            '{"url": "https://..."} so the server can download it directly.'
        )

    return InputFile.from_bytes(data, str(filename), value.get("mime_type"))


def _coerce_path(path: str, param_name: str) -> InputFile:
    if _UPLOAD_TRANSPORT != "stdio":
        raise InvalidToolInput(HOSTED_PATH_GUIDANCE.format(param=param_name))
    return InputFile.from_path(path)


def _coerce_input_file(value: Any, param_name: str) -> InputFile:
    if isinstance(value, InputFile):
        return value

    if isinstance(value, str):
        if urlsplit(value).scheme in ("http", "https"):
            return _fetch_input_file(value, param_name)
        return _coerce_path(value, param_name)

    if not isinstance(value, Mapping):
        raise InvalidToolInput(
            f"Invalid value for '{param_name}'. Provide a public URL string, a `url`, or "
            "an object with `filename` and `content`."
        )

    url = value.get("url")
    if url:
        return _fetch_input_file(str(url), param_name)

    path = value.get("path")
    if path:
        return _coerce_path(str(path), param_name)

    filename = value.get("filename")
    content = value.get("content")
    if filename and content is not None:
        return _coerce_inline_content(value, param_name)

    raise InvalidToolInput(
        f"Invalid value for '{param_name}'. Provide `url`, or both `filename` and "
        "`content`."
    )


def _coerce_argument(param_name: str, value: Any, param_type: Any) -> Any:
    if value is None:
        return value

    param_type = _unwrap_optional_type(param_type)
    origin = get_origin(param_type)
    args = get_args(param_type)

    if param_type is InputFile:
        return _coerce_input_file(value, param_name)

    if isinstance(param_type, type) and issubclass(param_type, Enum):
        return _coerce_enum(param_type, value, param_name)

    if origin is list and isinstance(value, list) and args:
        return [_coerce_argument(param_name, item, args[0]) for item in value]

    if origin is dict and isinstance(value, dict) and len(args) >= 2:
        return {
            key: _coerce_argument(param_name, item, args[1])
            for key, item in value.items()
        }

    return value


def _to_snake_case(value: str) -> str:
    normalized = value.lstrip("$")
    normalized = normalized.replace("-", "_")
    normalized = normalized.replace(" ", "_")
    normalized = normalized.replace(".", "_")
    normalized = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", normalized)
    normalized = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", normalized)
    normalized = re.sub(r"_+", "_", normalized)
    return normalized.lower().strip("_")


def _expected_argument_names(tool_info: dict) -> set[str]:
    parameter_names = set(tool_info.get("parameter_types", {}).keys())
    if parameter_names:
        return parameter_names

    definition = tool_info.get("definition")
    input_schema = definition.input_schema if definition is not None else None
    properties = (
        input_schema.get("properties", {}) if isinstance(input_schema, dict) else {}
    )
    return set(properties.keys()) if isinstance(properties, dict) else set()


def _normalize_argument_key(
    key: str, expected_names: set[str], normalized_arguments: dict[str, Any]
) -> str:
    if key in expected_names:
        return key

    candidate_key = _to_snake_case(key)
    if candidate_key in expected_names:
        return candidate_key

    if candidate_key == "id":
        id_candidates = [
            name
            for name in expected_names
            if name.endswith("_id") and name not in normalized_arguments
        ]
        if len(id_candidates) == 1:
            return id_candidates[0]

    return key


def _normalize_argument_keys(
    tool_info: dict, arguments: dict[str, Any]
) -> dict[str, Any]:
    expected_names = _expected_argument_names(tool_info)
    if not expected_names:
        return dict(arguments)

    normalized_arguments: dict[str, Any] = {}
    argument_sources: dict[str, str] = {}

    for key, value in arguments.items():
        target_key = _normalize_argument_key(key, expected_names, normalized_arguments)

        existing_source = argument_sources.get(target_key)
        if existing_source and existing_source != key:
            existing_value = normalized_arguments[target_key]
            if existing_value != value:
                raise InvalidToolInput(
                    f"Conflicting values provided for '{target_key}' via '{existing_source}' and '{key}'."
                )
            continue

        normalized_arguments[target_key] = value
        argument_sources[target_key] = key

    return normalized_arguments


def _validate_argument_keys(
    tool_name: str, tool_info: dict, arguments: dict[str, Any]
) -> None:
    definition = tool_info.get("definition")
    required = definition.input_schema.get("required", []) if definition else []
    missing_names = sorted(name for name in required if name not in arguments)
    if missing_names:
        raise InvalidToolInput(
            f"Missing required arguments for {tool_name}: {', '.join(missing_names)}."
        )

    expected_names = _expected_argument_names(tool_info)
    unexpected_names = sorted(name for name in arguments if name not in expected_names)
    if not unexpected_names:
        return

    hints: list[str] = []
    for name in unexpected_names:
        normalized_name = _to_snake_case(name)
        if normalized_name in expected_names:
            hints.append(f"{name} -> {normalized_name}")
            continue

        if normalized_name == "id":
            id_candidates = [
                expected for expected in expected_names if expected.endswith("_id")
            ]
            if len(id_candidates) == 1:
                hints.append(f"{name} -> {id_candidates[0]}")

    hint_text = f" Suggestions: {', '.join(hints)}." if hints else ""
    allowed_preview = ", ".join(sorted(expected_names)) or "none"
    raise InvalidToolInput(
        f"Unsupported arguments for {tool_name}: {', '.join(unexpected_names)}. "
        f"Allowed arguments: {allowed_preview}.{hint_text}"
    )


def _prepare_arguments(tool_info: dict, arguments: dict[str, Any]) -> dict[str, Any]:
    prepared_arguments = _normalize_argument_keys(tool_info, arguments)
    definition = tool_info.get("definition")
    tool_name = definition.name if definition is not None else "tool"
    _validate_argument_keys(tool_name, tool_info, prepared_arguments)
    for param_name, param_type in tool_info.get("parameter_types", {}).items():
        if param_name not in prepared_arguments:
            continue
        prepared_arguments[param_name] = _coerce_argument(
            param_name, prepared_arguments[param_name], param_type
        )

    return prepared_arguments


def _selects_attributes(arguments: dict[str, Any]) -> bool:
    """Whether the call narrows its response with a ``select`` query."""
    queries = arguments.get("queries")
    if not isinstance(queries, list):
        return False
    for query in queries:
        if isinstance(query, str):
            try:
                query = json.loads(query)
            except ValueError:
                continue
        if isinstance(query, dict) and query.get("method") == "select":
            return True
    return False


def _untyped_response(response: Any, model: Any = None) -> Any:
    return response


def _raise_bounded_response_error(response: httpx.Response) -> None:
    """Translate an upstream streaming error into the SDK's public exception."""
    body = bytearray()
    for chunk in response.iter_bytes():
        remaining = MAX_INLINE_BYTES - len(body)
        if remaining <= 0:
            break
        body.extend(chunk[:remaining])
    text = bytes(body).decode("utf-8", errors="replace")
    message = text or response.reason_phrase
    error_type = None
    try:
        payload = json.loads(text)
        if isinstance(payload, dict):
            message = str(payload.get("message") or message)
            raw_type = payload.get("type")
            error_type = str(raw_type) if raw_type is not None else None
    except (TypeError, ValueError):
        pass
    raise AppwriteException(message, response.status_code, error_type, text)


def _perform_bounded_binary_client_call(
    client: Client,
    tool_name: str,
    method: str,
    path: str = "",
    headers: dict[str, Any] | None = None,
    params: dict[str, Any] | None = None,
    response_type: str = "json",
) -> bytes:
    """Stream one SDK binary call into a bounded buffer for hosted HTTP."""
    if method.lower() != "get" or response_type != "json":
        raise RuntimeError(f"Unsupported bounded binary request for {tool_name}.")

    # Merge by lowercased name: the SDK repeats the project header in the call's
    # own headers with different casing, and both copies would be sent, which
    # Appwrite reads as one comma-joined project ID that does not exist.
    request_headers = {
        key.lower(): value
        for key, value in {**client._global_headers, **(headers or {})}.items()
        if value
    }
    # Prevent HTTPX from transparently inflating a compressed response into one
    # oversized chunk before the decoded-byte limit can run.
    request_headers["accept-encoding"] = "identity"
    request_params = client.flatten(params or {})
    endpoint = client._endpoint.rstrip("/")

    with httpx.Client(
        verify=not client._self_signed,
        timeout=FETCH_TIMEOUT_SECONDS,
        follow_redirects=True,
    ) as http_client:
        with http_client.stream(
            method, endpoint + path, headers=request_headers, params=request_params
        ) as response:
            # Check before reading success or error bodies: HTTPX decodes
            # ``iter_bytes()`` chunks, so either path could otherwise inflate a
            # compressed response beyond the limit before we can count it.
            content_encoding = response.headers.get("content-encoding", "identity")
            if content_encoding.lower().strip() not in {"", "identity"}:
                raise ValueError(
                    "Hosted MCP cannot safely return a compressed binary response. "
                    "Use an Appwrite SDK or REST API for this content."
                )

            if response.status_code >= 400:
                _raise_bounded_response_error(response)

            warning = response.headers.get("x-appwrite-warning")
            if warning:
                for item in warning.split(";"):
                    print(f"Warning: {item}", file=sys.stderr)

            declared = response.headers.get("content-length")
            if declared:
                try:
                    content_length = int(declared)
                except ValueError:
                    content_length = None
                if (
                    content_length is not None
                    and content_length > MAX_HOSTED_BINARY_RESPONSE_BYTES
                ):
                    raise HostedBinaryResponseTooLarge(
                        tool_name,
                        MAX_HOSTED_BINARY_RESPONSE_BYTES,
                        content_length=content_length,
                    )

            body = bytearray()
            for chunk in response.iter_bytes():
                observed_bytes = len(body) + len(chunk)
                if observed_bytes > MAX_HOSTED_BINARY_RESPONSE_BYTES:
                    raise HostedBinaryResponseTooLarge(
                        tool_name,
                        MAX_HOSTED_BINARY_RESPONSE_BYTES,
                        observed_bytes=observed_bytes,
                    )
                body.extend(chunk)
            return bytes(body)


def _bounded_binary_client_call(
    client: Client,
    tool_name: str,
    method: str,
    path: str = "",
    headers: dict[str, Any] | None = None,
    params: dict[str, Any] | None = None,
    response_type: str = "json",
) -> bytes:
    try:
        return _perform_bounded_binary_client_call(
            client, tool_name, method, path, headers, params, response_type
        )
    except httpx.HTTPError as exc:
        # Match the generated SDK contract so callers receive the existing
        # Appwrite-formatted tool error instead of an internal HTTPX exception.
        raise AppwriteException(str(exc)) from exc


def execute_registered_tool(
    tools_manager: ToolManager,
    name: str,
    arguments: dict[str, Any] | None,
    client: Client | None = None,
    target_project: str | None = None,
    organization_id: str | None = None,
    environment_id: str | None = None,
    reason: str | None = None,
    reveal: bool = False,
) -> list[types.TextContent | types.ImageContent | types.EmbeddedResource]:
    tool_info = tools_manager.get_tool(name)
    if not tool_info:
        raise ValueError(f"Tool {name} not found")

    prepared_arguments = _prepare_arguments(tool_info, arguments or {})

    service_name = tool_info["service_name"]
    method_name = tool_info["method_name"]
    service_cls = SERVICE_CLASSES.get(service_name)
    if service_cls is None:
        raise ValueError(f"Unknown service '{service_name}' for tool {name}")

    # Re-bind the SDK method to a client authenticated for the current request.
    # An explicit client takes precedence (used by tests); otherwise it is resolved
    # from the request's OAuth access token.
    hosted = client is None
    if client is None:
        client = resolve_client(target_project, organization_id, environment_id)
    elif environment_id and environment_id != environment(client):
        # The stdio client acts where APPWRITE_PROJECT_ID and
        # APPWRITE_ENVIRONMENT_ID point, with that place's API key. A call meant
        # for another environment must not land there instead.
        configured = environment(client)
        acting_in = f"environment {configured}" if configured else "the project itself"
        raise InvalidToolInput(
            f"This server acts in {acting_in}, as configured by "
            "APPWRITE_ENVIRONMENT_ID. To act in environment "
            f"{environment_id}, start a server with "
            f"APPWRITE_ENVIRONMENT_ID={environment_id}."
        )
    # Sent on this call only: the stdio client is shared by every call.
    client = scoped(client, reason=reason)
    service = service_cls(client)
    if _selects_attributes(prepared_arguments):
        # A select query returns only the chosen attributes, which the SDK's
        # full response models reject, so the payload is passed through untyped.
        setattr(service, "_parse_response", _untyped_response)
    bound_method = getattr(service, method_name)
    if getattr(bound_method, "__code__", None) is _DEPRECATED_CODE:
        telemetry.record_deprecated(name)
    bounded_binary = (
        hosted and inspect.signature(bound_method).return_annotation is bytes
    )

    parsed = _parse_tool_name(name)
    try:
        if bounded_binary:
            original_call = client.call
            setattr(
                client,
                "call",
                lambda method, path="", headers=None, params=None, response_type="json": (
                    _bounded_binary_client_call(
                        client,
                        name,
                        method,
                        path,
                        headers,
                        params,
                        response_type,
                    )
                ),
            )
            try:
                result = bound_method(**prepared_arguments)
            finally:
                setattr(client, "call", original_call)
        else:
            result = bound_method(**prepared_arguments)
    except HostedBinaryResponseTooLarge:
        raise
    except AppwriteException as exc:
        error_monitoring.capture_appwrite_exception(
            exc,
            service=parsed["service_name"],
            action=parsed["action_verb"],
            classification=parsed["classification"],
            project_id=target_project,
            organization_id=organization_id,
            environment_id=environment_id,
        )
        raise RuntimeError(
            _format_appwrite_error(exc, tool_name=name, reveal=reveal)
        ) from exc
    except Exception as exc:
        error_monitoring.capture_exception(
            exc,
            tags={
                "appwrite.service": parsed["service_name"],
                "appwrite.action": parsed["action_verb"],
                "appwrite.classification": parsed["classification"],
                "appwrite.project_id": target_project,
                "appwrite.organization_id": organization_id,
                "appwrite.environment_id": environment_id,
            },
            context={
                "appwrite": {
                    "service": parsed["service_name"],
                    "action": parsed["action_verb"],
                    "classification": parsed["classification"],
                    "project_id": target_project,
                    "organization_id": organization_id,
                    "environment_id": environment_id,
                },
            },
            transaction=(f"appwrite.{parsed['service_name']}.{parsed['action_verb']}"),
        )
        raise

    if reveal:
        return _format_tool_result(name, result, prepared_arguments)
    # Secrets stay out of the model's context unless the call asks for them.
    result, redacted = redact(result)
    content = _format_tool_result(name, result, prepared_arguments)
    if redacted:
        content.append(types.TextContent(type="text", text=note(redacted)))
    return content


def _json_default(value: Any) -> Any:
    if isinstance(value, Enum):
        return value.value
    if isinstance(value, Path):
        return str(value)
    if isinstance(value, (datetime, date)):
        return value.isoformat()
    if isinstance(value, Decimal):
        return str(value)
    if hasattr(value, "to_dict") and callable(value.to_dict):
        return value.to_dict()
    if isinstance(value, bytes):
        return base64.b64encode(value).decode("ascii")
    raise TypeError(f"Object of type {type(value).__name__} is not JSON serializable")


def _serialize_result(result: Any) -> str:
    return json.dumps(result, indent=2, ensure_ascii=False, default=_json_default)


def _guess_mime_type(data: bytes, tool_name: str, arguments: dict[str, Any]) -> str:
    if data.startswith(b"\x89PNG\r\n\x1a\n"):
        return "image/png"
    if data.startswith(b"\xff\xd8\xff"):
        return "image/jpeg"
    if data.startswith((b"GIF87a", b"GIF89a")):
        return "image/gif"
    if data.startswith(b"RIFF") and data[8:12] == b"WEBP":
        return "image/webp"
    if data.startswith(b"%PDF-"):
        return "application/pdf"
    if data.startswith(b"\x1f\x8b"):
        return "application/gzip"
    if data.startswith(b"PK\x03\x04"):
        return "application/zip"
    if tool_name.startswith("avatars_"):
        return "image/png"
    if tool_name == "storage_get_file_preview":
        output = arguments.get("output")
        if isinstance(output, Enum):
            output = output.value
        preview_mime_types = {
            "jpg": "image/jpeg",
            "jpeg": "image/jpeg",
            "png": "image/png",
            "gif": "image/gif",
            "webp": "image/webp",
        }
        if output in preview_mime_types:
            return preview_mime_types[output]
        return "image/png"
    return "application/octet-stream"


def _format_binary_result(
    tool_name: str, data: bytes, arguments: dict[str, Any]
) -> list[types.TextContent | types.ImageContent | types.EmbeddedResource]:
    mime_type = _guess_mime_type(data, tool_name, arguments)
    encoded = base64.b64encode(data).decode("ascii")
    if mime_type.startswith("image/"):
        return [types.ImageContent(type="image", data=encoded, mime_type=mime_type)]

    return [
        types.EmbeddedResource(
            type="resource",
            resource=types.BlobResourceContents(
                uri=f"appwrite://tool/{tool_name}",
                blob=encoded,
                mime_type=mime_type,
            ),
        )
    ]


def _format_tool_result(
    tool_name: str, result: Any, arguments: dict[str, Any]
) -> list[types.TextContent | types.ImageContent | types.EmbeddedResource]:
    if hasattr(result, "to_dict") and callable(result.to_dict):
        result = result.to_dict()

    if isinstance(result, bytes):
        return _format_binary_result(tool_name, result, arguments)

    if isinstance(result, (dict, list, tuple, str, int, float, bool)) or result is None:
        return [types.TextContent(type="text", text=_serialize_result(result))]

    return [types.TextContent(type="text", text=str(result))]


def _format_appwrite_error(
    exc: AppwriteException, tool_name: str | None = None, reveal: bool = False
) -> str:
    if is_response_parse_error(exc):
        return _format_response_parse_error(
            tool_name, _parse_error_response(exc), reveal
        )

    details = []
    if getattr(exc, "code", None):
        details.append(f"code={exc.code}")
    if getattr(exc, "type", None):
        details.append(f"type={exc.type}")
    detail_text = f" ({', '.join(details)})" if details else ""
    message = str(exc).replace("\n", " ").strip()
    if len(message) > 500:
        message = f"{message[:500]}..."
    return f"Appwrite request failed{detail_text}: {message}"


def _parse_error_response(exc: BaseException) -> Any:
    """The raw body the SDK failed to hydrate, if it kept one."""
    for item in (exc, exc.__cause__, exc.__context__):
        response = getattr(item, "response", None)
        if response is not None:
            return response
    return None


def _format_response_parse_error(
    tool_name: str | None, response: Any = None, reveal: bool = False
) -> str:
    """Explain an SDK deserialization failure without implying the write failed.

    ``Service._parse_response`` raises this after Appwrite has already accepted
    the request, so the operation succeeded even though the result could not be
    hydrated. Reporting the raw Pydantic error invites the model to retry a
    completed mutation.
    """
    if response is not None:
        # Untyped, so secrets are redacted by name rather than by model.
        response, redacted = (response, []) if reveal else redact_payload(response)
        message = (
            "Appwrite accepted the request and it succeeded; the SDK could not "
            "deserialize the response into its model, so the raw payload "
            f"follows. Do not retry.\n{_serialize_result(response)}"
        )
        return f"{message}\n{note(redacted)}" if redacted else message

    verify = (
        f" Verify with the matching get or list tool for {tool_name} before retrying."
        if tool_name
        else " Verify with the matching get or list tool before retrying."
    )
    return (
        "Appwrite accepted the request, but the SDK could not deserialize the "
        "response, so the result is unavailable. The operation most likely "
        f"succeeded — do not retry it blindly.{verify}"
    )


def build_mcp_server(
    operator: Operator,
    *,
    transport: str = "http",
    ingress: Ingress | None = None,
    streams: Streams | None = None,
    notice: str | None = None,
) -> Server:
    """The low-level MCP server. With events enabled, ``events/subscribe``
    writes webhooks that point at ``ingress`` (built from the environment when
    not given) and verifies callbacks through its egress. ``streams``, when
    given, serves push delivery (``events/stream``). A ``notice`` (see
    ``legacy.py``) leads the instructions so clients that truncate them keep it."""
    _configure_uploads(transport)
    instructions = build_instructions(
        transport,
        docs_enabled=bool(getattr(operator, "docs_enabled", False)),
        zero=bool(getattr(operator, "zero_enabled", False)),
    )
    if notice:
        instructions = f"{notice}\n\n{instructions}"
    subscriptions = ListenHandler(InMemorySubscriptionBus())

    async def handle_list_tools(
        ctx: ServerRequestContext, params: types.PaginatedRequestParams | None
    ) -> types.ListToolsResult:
        _emit_initialize(ctx)
        start = time.monotonic()
        try:
            tools = operator.get_public_tools(apps=apps.supported(ctx))
        except Exception as exc:
            telemetry.record_message(
                "tools/list",
                "error",
                time.monotonic() - start,
                error_code=_jsonrpc_error_code(exc),
                error_message=type(exc).__name__,
            )
            mcp_context = _mcp_request_context(ctx)
            error_monitoring.capture_exception(
                exc,
                tags={
                    "mcp.method": "tools/list",
                    "transport": transport,
                    **mcp_context.tags,
                },
                context={
                    "mcp": {
                        "method": "tools/list",
                        "transport": transport,
                        **mcp_context.context,
                    }
                },
                transaction="mcp.tools/list",
            )
            raise
        telemetry.record_message("tools/list", "success", time.monotonic() - start)
        return types.ListToolsResult(tools=tools)

    async def handle_call_tool(
        ctx: ServerRequestContext, params: types.CallToolRequestParams
    ) -> types.CallToolResult | types.InputRequiredResult:
        _emit_initialize(ctx)
        apps.bind_origin(ctx)
        start = time.monotonic()
        name = params.name
        arguments = params.arguments or {}
        try:
            if not operator.has_public_tool(name):
                telemetry.record_hallucination(name)
                raise ValueError(f"Tool {name} not found")
            approval = operator.approval(name, arguments)
            if approval is not None and confirmation.supported(ctx):
                answer = confirmation.answer(params)
                if answer is None:
                    telemetry.record_elicitation("offered")
                    return confirmation.request(approval)
                telemetry.record_elicitation(
                    _ELICITATION_OUTCOMES.get(answer, "declined")
                )
                if answer != "accept":
                    raise WriteDeclined(
                        "The user did not approve this change, so it was not made. "
                        "Do not retry it unless they ask again."
                    )
                if name == ZERO_DELETE_TOOL_NAME:
                    # The user's approval is the confirm the tool asks the model for.
                    arguments = {**arguments, "confirm": True}
            output = await _execute_public_tool_for_transport(
                operator, name, arguments, transport
            )
        except Exception as exc:
            telemetry.record_message(
                "tools/call",
                "error",
                time.monotonic() - start,
                error_code=_jsonrpc_error_code(exc),
                error_message=type(exc).__name__,
            )
            mcp_context = _mcp_request_context(ctx)
            error_monitoring.capture_exception(
                exc,
                tags={
                    "mcp.method": "tools/call",
                    "tool.name": name,
                    "transport": transport,
                    **mcp_context.tags,
                    **_target_context_tags(arguments),
                },
                context={
                    "mcp": {
                        "method": "tools/call",
                        "tool_name": name,
                        "transport": transport,
                        **mcp_context.context,
                    },
                    "appwrite": _target_context(arguments),
                },
                transaction=f"mcp.tools/call:{name}",
            )
            # v2 no longer wraps handler exceptions into is_error=True tool
            # results. Return one explicitly so the model still sees refusals
            # (confirm_write) and Appwrite API errors.
            return types.CallToolResult(
                content=[types.TextContent(type="text", text=str(exc))],
                is_error=True,
            )
        telemetry.record_message("tools/call", "success", time.monotonic() - start)
        if isinstance(output, types.CallToolResult):
            return output
        return types.CallToolResult(content=cast(list[types.ContentBlock], output))

    async def handle_list_resources(
        ctx: ServerRequestContext, params: types.PaginatedRequestParams | None
    ) -> types.ListResourcesResult:
        _emit_initialize(ctx)
        start = time.monotonic()
        try:
            resources = operator.list_resources(apps=apps.supported(ctx))
        except Exception as exc:
            telemetry.record_message(
                "resources/list",
                "error",
                time.monotonic() - start,
                error_code=_jsonrpc_error_code(exc),
                error_message=type(exc).__name__,
            )
            mcp_context = _mcp_request_context(ctx)
            error_monitoring.capture_exception(
                exc,
                tags={
                    "mcp.method": "resources/list",
                    "transport": transport,
                    **mcp_context.tags,
                },
                context={
                    "mcp": {
                        "method": "resources/list",
                        "transport": transport,
                        **mcp_context.context,
                    }
                },
                transaction="mcp.resources/list",
            )
            raise
        telemetry.record_message("resources/list", "success", time.monotonic() - start)
        return types.ListResourcesResult(resources=resources)

    async def handle_list_resource_templates(
        ctx: ServerRequestContext, params: types.PaginatedRequestParams | None
    ) -> types.ListResourceTemplatesResult:
        return types.ListResourceTemplatesResult(
            resource_templates=operator.list_resource_templates()
        )

    async def handle_read_resource(
        ctx: ServerRequestContext, params: types.ReadResourceRequestParams
    ) -> types.ReadResourceResult:
        _emit_initialize(ctx)
        start = time.monotonic()
        uri_str = str(params.uri)
        resource_type = "catalog" if uri_str == CATALOG_URI else "result"
        try:
            contents = operator.read_resource(uri_str)
        except ValueError as exc:
            telemetry.record_message(
                "resources/read",
                "error",
                time.monotonic() - start,
                error_code=_jsonrpc_error_code(exc),
                error_message=type(exc).__name__,
            )
            mcp_context = _mcp_request_context(ctx)
            error_monitoring.capture_exception(
                exc,
                tags={
                    "mcp.method": "resources/read",
                    "resource.type": resource_type,
                    "transport": transport,
                    **mcp_context.tags,
                },
                context={
                    "mcp": {
                        "method": "resources/read",
                        "resource_type": resource_type,
                        "transport": transport,
                        **mcp_context.context,
                    },
                },
                transaction=f"mcp.resources/read:{resource_type}",
            )
            raise MCPError(INVALID_PARAMS, str(exc)) from exc
        except Exception as exc:
            telemetry.record_message(
                "resources/read",
                "error",
                time.monotonic() - start,
                error_code=_jsonrpc_error_code(exc),
                error_message=type(exc).__name__,
            )
            mcp_context = _mcp_request_context(ctx)
            error_monitoring.capture_exception(
                exc,
                tags={
                    "mcp.method": "resources/read",
                    "resource.type": resource_type,
                    "transport": transport,
                    **mcp_context.tags,
                },
                context={
                    "mcp": {
                        "method": "resources/read",
                        "resource_type": resource_type,
                        "transport": transport,
                        **mcp_context.context,
                    },
                },
                transaction=f"mcp.resources/read:{resource_type}",
            )
            raise
        size_bytes = sum(
            (
                len(item.content)
                if isinstance(item.content, bytes)
                else len(str(item.content).encode("utf-8"))
            )
            for item in contents
        )
        telemetry.record_message_size("sent", size_bytes)
        telemetry.record_message("resources/read", "success", time.monotonic() - start)
        return types.ReadResourceResult(
            contents=[
                types.TextResourceContents(
                    uri=uri_str,
                    text=(
                        item.content.decode("utf-8")
                        if isinstance(item.content, bytes)
                        else str(item.content)
                    ),
                    mime_type=item.mime_type,
                    _meta=item.meta,
                )
                for item in contents
            ]
        )

    def tool_input_schema(name: str) -> dict[str, Any] | None:
        # Mcp-Param-* header validation on the 2026-07-28 HTTP entry needs the
        # called tool's schema. Without this lookup the SDK runs our tools/list
        # handler on every tools/call, double-counting tools/list in telemetry.
        for tool in operator.get_public_tools(apps=True):
            if tool.name == name:
                return tool.input_schema
        return None

    server = Server(
        "Appwrite MCP Server",
        version=SERVER_VERSION,
        description=load_description(),
        instructions=instructions,
        website_url=SERVER_WEBSITE_URL,
        icons=[types.Icon(src=SERVER_ICON_URL, mime_type="image/svg+xml")],
        on_list_tools=handle_list_tools,
        on_call_tool=handle_call_tool,
        on_list_resources=handle_list_resources,
        on_list_resource_templates=handle_list_resource_templates,
        on_read_resource=handle_read_resource,
        on_subscriptions_listen=subscriptions,
        get_tool_input_schema=tool_input_schema,
    )
    apps.register(server)
    if events.enabled(transport):
        events.register(
            server,
            Subscriptions(ingress or Ingress.from_env(), resolve_client),
            lambda ctx: _mcp_request_context(ctx).tags,
            streams,
        )
    return server


def _jsonrpc_error_code(exc: Exception) -> int:
    return -32602 if isinstance(exc, ValueError) else -32603


@dataclass(frozen=True)
class McpRequestContext:
    tags: dict[str, Any]
    context: dict[str, Any]


def _client_identity_from_ctx(
    ctx: ServerRequestContext,
) -> tuple[str | None, str | None, str | None]:
    """Resolve client name/version/protocol from a request context.

    Prefers the 2025-era handshake ``client_params`` when present; falls back to
    the 2026-era ``_meta`` clientInfo key. ``protocol_version`` always comes from
    ``ctx.protocol_version``, which both eras populate.
    """
    client_name: str | None = None
    client_version: str | None = None
    protocol_version: str | None = getattr(ctx, "protocol_version", None) or None

    try:
        params = ctx.session.client_params
    except Exception:
        params = None

    if params is not None:
        client_info = getattr(params, "client_info", None)
        client_name = getattr(client_info, "name", None)
        client_version = getattr(client_info, "version", None)
        if not protocol_version:
            protocol_version = getattr(params, "protocol_version", None)

    if client_name is None and isinstance(ctx.meta, dict):
        meta_info = ctx.meta.get(CLIENT_INFO_META_KEY)
        if isinstance(meta_info, dict):
            name = meta_info.get("name")
            version = meta_info.get("version")
            client_name = name if isinstance(name, str) else None
            client_version = version if isinstance(version, str) else None

    return client_name, client_version, protocol_version


def _mcp_request_context(ctx: ServerRequestContext) -> McpRequestContext:
    try:
        client_name, client_version, protocol_version = _client_identity_from_ctx(ctx)
    except Exception:
        return McpRequestContext(tags={}, context={})

    tags = {
        key: value
        for key, value in {
            "mcp.client.name": client_name,
            "mcp.client.version": client_version,
            "mcp.protocol_version": protocol_version,
        }.items()
        if value is not None
    }
    context = {
        "client": {
            key: value
            for key, value in {
                "name": client_name,
                "version": client_version,
                "protocol_version": protocol_version,
            }.items()
            if value is not None
        }
    }
    if not context["client"]:
        context = {}
    return McpRequestContext(tags=tags, context=context)


def _target_context(arguments: dict | None) -> dict[str, Any]:
    if not isinstance(arguments, dict):
        return {}

    project_id = arguments.get("project_id", arguments.get("projectId"))
    organization_id = arguments.get("organization_id", arguments.get("organizationId"))
    environment_id = arguments.get("environment_id", arguments.get("environmentId"))
    return {
        key: value
        for key, value in {
            "project_id": project_id,
            "organization_id": organization_id,
            "environment_id": environment_id,
        }.items()
        if value is not None
    }


def _target_context_tags(arguments: dict | None) -> dict[str, Any]:
    context = _target_context(arguments)
    return {
        key: context[source]
        for key, source in {
            "appwrite.project_id": "project_id",
            "appwrite.organization_id": "organization_id",
            "appwrite.environment_id": "environment_id",
        }.items()
        if source in context
    }


async def _execute_public_tool_for_transport(
    operator: Operator,
    name: str,
    arguments: dict | None,
    transport: str,
) -> ToolOutput:
    if transport != "http":
        return operator.execute_public_tool(name, arguments)

    # The Appwrite Python SDK, docs embedding client, context discovery, and URL
    # upload fetches are synchronous. Running them on the ASGI event-loop thread
    # can make even /healthz stop responding while a tool call is slow or stuck.
    return await to_thread.run_sync(
        operator.execute_public_tool, name, arguments, abandon_on_cancel=True
    )


def _emit_initialize(ctx: ServerRequestContext) -> None:
    """Refine the request identity from negotiated client params / ``_meta``.

    On the hosted stateless transport, 2025-era ``client_params`` are usually
    absent — each POST is its own session, and connections/handshakes are counted
    by ``MCPIdentityMiddleware`` in the HTTP layer instead. 2026-era clients carry
    identity in ``_meta`` instead. Best-effort: any failure is swallowed.
    """
    try:
        client_name, _client_version, protocol_version = _client_identity_from_ctx(ctx)
    except Exception:
        return

    subject = None
    try:
        access_token = get_access_token()
        if access_token is not None:
            claims = access_token.claims or {}
            subject = access_token.subject or claims.get("sub")
    except Exception:
        pass

    telemetry.set_request_identity(
        client_name=client_name,
        subject=subject,
        protocol_version=protocol_version,
    )


def build_operator(
    tools_manager: ToolManager,
    client: Client | None = None,
    *,
    store_results: bool = True,
    notice: str | None = None,
    zero: Zero | None = None,
) -> Operator:
    """Wire the operator surface to the per-request execution path. The execution
    callback re-binds each call to a per-request client via `resolve_client` in
    HTTP/OAuth mode. Pass a client for stdio/API-key mode.

    The docs-search tool is wired in only when its committed index and an
    OPENAI_API_KEY are both available; otherwise the server boots without it."""
    docs_search = DocsSearch()
    if docs_search.available:
        _log_startup("Documentation search enabled (appwrite_search_docs)")
    else:
        _log_startup(
            "Documentation search disabled: docs index or OPENAI_API_KEY not configured"
        )
        docs_search = None

    return Operator(
        tools_manager,
        lambda tool_name, tool_arguments, target_project=None, organization_id=None, environment_id=None, reason=None, reveal=False: (
            execute_registered_tool(
                tools_manager,
                tool_name,
                tool_arguments,
                client=client,
                target_project=target_project,
                organization_id=organization_id,
                environment_id=environment_id,
                reason=reason,
                reveal=reveal,
            )
        ),
        context_provider=lambda arguments: _get_context_for_request(arguments, client),
        docs_search=docs_search,
        require_target_context=client is None,
        store_results=store_results,
        notice=notice,
        zero=zero,
        # Hosted only: a self-hosted server never sends feedback to Appwrite.
        feedback=Feedback(_send_feedback) if client is None else None,
    )


def _send_feedback(report: dict[str, Any]) -> dict[str, Any]:
    """File an agent's report as an ``mcp`` growth conversation, as the caller."""
    client = resolve_client()
    return client.call(
        "post",
        "/growth/conversations",
        headers={
            "content-type": "application/json",
            "X-Appwrite-Project": client.get_config("project"),
        },
        params=report,
    )


def _get_context_for_request(
    arguments: dict[str, Any], client: Client | None = None
) -> dict[str, Any]:
    project_id = arguments.get("project_id", arguments.get("projectId"))
    organization_id = arguments.get("organization_id", arguments.get("organizationId"))
    environment_id = (
        arguments.get("environment_id", arguments.get("environmentId")) or None
    )
    include_services = bool(
        arguments.get("include_services", arguments.get("includeServices", True))
    )
    sample_limit = _normalize_sample_limit(
        arguments.get("sample_limit", arguments.get("sampleLimit", 5))
    )
    service_detail = _normalize_service_detail(
        arguments.get("service_detail", arguments.get("serviceDetail", "totals"))
    )

    if client is not None:
        if environment_id and environment_id != environment(client):
            raise ValueError(
                "This server acts where APPWRITE_ENVIRONMENT_ID points; start a "
                f"server with APPWRITE_ENVIRONMENT_ID={environment_id} to summarize "
                "that environment."
            )
        return get_appwrite_context(
            client,
            mode="api_key_project",
            project_id=project_id,
            include_services=include_services,
            sample_limit=sample_limit,
            service_detail=service_detail,
        )
    if environment_id and not project_id:
        raise ValueError(
            "environment_id requires project_id: pass the ID of the project the "
            "environment belongs to as project_id."
        )

    base_client = resolve_client()

    def client_factory(
        target_project: str | None, target_organization: str | None
    ) -> Client:
        return resolve_client(target_project, target_organization)

    return get_appwrite_context(
        base_client,
        mode="oauth_console",
        client_factory=client_factory,
        project_id=project_id,
        organization_id=organization_id,
        environment_id=environment_id,
        include_services=include_services,
        sample_limit=sample_limit,
        service_detail=service_detail,
    )


def build_catalog_tools_manager() -> ToolManager:
    """Build the tool catalog/schema once from SDK introspection. Credentials arrive
    per request (OAuth) rather than at startup, so a credential-less client suffices."""
    return register_services(build_introspection_client(), profile=OAUTH_PROFILE)


def build_stdio_server(legacy_flags: Sequence[str] = ()) -> tuple[Server, Operator]:
    """Build a local stdio MCP using APPWRITE_* API-key configuration, or in
    Zero mode (see ``zero.py``) when no project or API key is configured."""
    notice = legacy.notice(legacy_flags)
    _log_startup("Loading Appwrite configuration")
    load_environment()
    zero = None
    if os.getenv("APPWRITE_PROJECT_ID") or os.getenv("APPWRITE_API_KEY"):
        config = load_appwrite_config()
        client = build_client(config)
        endpoint = config.endpoint
    else:
        endpoint = _normalize_endpoint(os.getenv("APPWRITE_ENDPOINT", DEFAULT_ENDPOINT))
        client = _configure_mcp_client_headers(Client())
        client.set_endpoint(endpoint)
        zero = Zero(client, endpoint)
    _log_startup(f"Using Appwrite endpoint: {endpoint}")
    _log_startup("Registering Appwrite services")
    tools_manager = register_services(client, profile=API_KEY_PROFILE)
    if zero is None:
        _log_startup("Starting Appwrite service validation")
        validate_services(tools_manager)
    else:
        _log_startup(
            "No APPWRITE_PROJECT_ID or APPWRITE_API_KEY: starting in Zero mode"
        )
    _log_startup("Building Appwrite operator surface")
    operator = build_operator(tools_manager, client=client, notice=notice, zero=zero)
    server = build_mcp_server(operator, transport="stdio", notice=notice)

    return server, operator


async def run_stdio(legacy_flags: Sequence[str] = ()) -> None:
    """Serve the same configured operator on either stdio runtime."""
    server, operator = build_stdio_server(legacy_flags)
    if os.getenv("MCP_RUST") == "1":
        from .native import serve_stdio

        _log_startup("MCP transport: stdio (rmcp)")
        await serve_stdio(server, operator)
        return

    async with mcp.server.stdio.stdio_server() as (read_stream, write_stream):
        _log_startup("MCP transport: stdio")
        _log_startup("Appwrite MCP server ready")
        # Derive the initialize result from the server itself so stdio reports
        # the same identity, instructions and icons as the HTTP transport, and
        # leaves out the empty ``experimental`` capability like mcp>=2.3 does.
        await server.run(
            read_stream,
            write_stream,
            server.create_initialization_options(NotificationOptions()),
        )


def main() -> int:
    """Entry point: stdio by default, or Streamable HTTP when requested."""
    load_environment()
    args = parse_args()
    legacy_flags = legacy.passed(args)
    if legacy_flags:
        _log_startup(
            f"WARNING: ignoring deprecated flags {' '.join(legacy_flags)}; every "
            "service is always enabled. Remove them from the launch command."
        )

    if args.transport == "stdio":
        try:
            asyncio.run(run_stdio(legacy_flags))
        except (ValueError, RuntimeError) as exc:
            # Config/validation failures must stay on stderr as a short message.
            # An uncaught traceback still exits non-zero, but MCP clients only
            # report a generic reconnect error (e.g. Cursor -32000).
            print(f"[appwrite-mcp] ERROR: {exc}", file=sys.stderr, flush=True)
            return 1
        return 0

    # Testing flags are read from the environment at request time; fold any
    # CLI-provided values back in (see flags.py and docs/flags.md).
    flags.apply_cli_args(args)

    from .http_app import run_http

    run_http(host=args.host, port=args.port)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
