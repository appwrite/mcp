"""Single home for the package's constants, grouped by the module that uses them."""

from __future__ import annotations

from importlib import metadata as importlib_metadata
from pathlib import Path

from appwrite_console.models.analytics_property import AnalyticsProperty
from appwrite_console.models.bucket import Bucket
from appwrite_console.models.database import Database
from appwrite_console.models.function import Function
from appwrite_console.models.message import Message
from appwrite_console.models.site import Site
from appwrite_console.models.team import Team
from appwrite_console.models.user import User


def _resolve_server_version() -> str:
    try:
        return importlib_metadata.version("mcp-server-appwrite")
    except importlib_metadata.PackageNotFoundError:
        return "0.0.0+unknown"


SERVER_VERSION = _resolve_server_version()
SERVER_WEBSITE_URL = "https://github.com/appwrite/mcp"
SERVER_ICON_URL = "https://mcp.appwrite.io/favicon.svg"
# MCP Registry name; the server card and server.template.json share it.
SERVER_REGISTRY_NAME = "io.github.appwrite/mcp"
# Server card description; the card schema caps it at 100 characters.
SERVER_SUMMARY = (
    "Build and deploy backends: auth, Postgres/MySQL/vector databases, storage, "
    "functions, hosting, CDN"
)
SERVER_CARD_SCHEMA = (
    "https://static.modelcontextprotocol.io/schemas/v1/server-card.schema.json"
)

DEFAULT_ENDPOINT = "https://cloud.appwrite.io/v1"
# Region reported by single-region deployments; carries no region subdomain.
DEFAULT_REGION = "default"
DEFAULT_TRANSPORT = "stdio"
TRANSPORTS = {"stdio", "http"}
VALIDATION_SERVICE_ORDER = (
    "tables_db",
    "users",
    "teams",
    "functions",
    "sites",
    "storage",
    "messaging",
    "locale",
    "avatars",
    "analytics",
)

# Service modules in the Appwrite SDK to skip (none by default — every service the
# installed SDK ships is exposed). Add a module name here to hide a service.
EXCLUDED_SERVICES: frozenset[str] = frozenset()

MAX_FETCH_BYTES = 25 * 1024 * 1024  # 25 MB cap on server-fetched files
# MCP embeds binary tool results as base64 in one JSON-RPC response. Bound the
# source bytes before base64 and JSON encoding create additional in-memory copies.
MAX_HOSTED_BINARY_RESPONSE_BYTES = 25 * 1024 * 1024
# Match Cloud/agent chat attachment max (10 MB). Hosted uploads resolve
# turn attachments to inline base64; keep this at least that large.
MAX_INLINE_BYTES = 10 * 1024 * 1024  # 10 MB cap on decoded inline content
FETCH_TIMEOUT_SECONDS = 30.0
FETCH_MAX_REDIRECTS = 5

HOSTED_PATH_GUIDANCE = (
    "The hosted Appwrite MCP server cannot read local file paths. For '{param}', pass a "
    'public URL as {{"url": "https://..."}} (preferred), or a small file inline as '
    '{{"filename": "...", "content": "<base64>", "encoding": "base64"}}.'
)

DEFAULT_PROJECT_ID = "console"

# Curated scope allowlist. Empty means "no curation": the MCP mirrors the
# authorization server's full ``scopes_supported`` catalog so clients request
# every granular scope and the consent screen becomes the narrowing control
# point. A deployment can still pin a curated set via ``MCP_OAUTH_SCOPES``.
PREFERRED_SCOPES: list[str] = []

# Shared TTL for cached upstream lookups (OAuth discovery, project regions).
CACHE_TTL_SECONDS = 300.0

CORS_HEADERS = {
    "Access-Control-Allow-Origin": "*",
    "Access-Control-Allow-Methods": "GET, POST, DELETE, OPTIONS",
    # Mcp-Method / Mcp-Name are required on 2026-07-28 Streamable HTTP (SEP-2243).
    "Access-Control-Allow-Headers": (
        "Authorization, Content-Type, Mcp-Session-Id, Mcp-Protocol-Version, "
        "Mcp-Method, Mcp-Name"
    ),
    "Access-Control-Expose-Headers": "Mcp-Session-Id, WWW-Authenticate, Link",
}

CONTEXT_TOOL_NAME = "appwrite_get_context"
SEARCH_TOOL_NAME = "appwrite_search_tools"
CALL_TOOL_NAME = "appwrite_call_tool"
WRITE_TOOL_NAME = "appwrite_call_write_tool"
SHOW_TOOL_NAME = "appwrite_show"
VIEW_WRITE_TOOL_NAME = "appwrite_view_write"
VIEW_URI = "ui://appwrite/view"
# Directory review requires tools that forward caller-built requests to name
# the API they call.
API_REFERENCE_URL = "https://appwrite.io/docs/references"
SEARCH_LIMIT = 8
# A page of rows does not fit in 800 characters, so the model paid a
# resources/read for every list call. Only stdio stores results at all.
PREVIEW_THRESHOLD = 4000
RESULT_STORE_SIZE = 50
CATALOG_URI = "appwrite://operator/catalog"
RESULT_URI_TEMPLATE = "appwrite://operator/results/{result_id}"
VERBS = {"list", "get", "create", "update", "delete"}
READ_VERBS = {"list", "get"}
CREATE_HINTS = {"add", "build", "create", "insert", "make", "new", "provision"}
UPDATE_HINTS = {"change", "edit", "modify", "rename", "set", "update"}
DELETE_HINTS = {"delete", "destroy", "drop", "remove"}
READ_HINTS = {"fetch", "find", "get", "list", "read", "search", "show", "view"}
# Writes that spend money. Like deletes, the server asks the user to approve
# them when the client can show a form.
PAID_TOOLS = frozenset(
    {
        "domains_create_purchase",
        "domains_create_transfer_in",
        "mongo_create_upgrade",
        "monitors_create_dns_monitor",
        "monitors_create_http_monitor",
        "monitors_create_smtp_monitor",
        "monitors_create_tcp_monitor",
        "mysql_create_upgrade",
        "organizations_add_credit",
        "organizations_create_baa_addon",
        "organizations_create_invoice_payment",
        "organizations_create_premium_geo_db_addon",
        "organizations_update_plan",
        "postgresql_create_upgrade",
        "projects_create_premium_geo_db_addon",
        "videos_create_rendition",
    }
)

DOCS_TOOL_NAME = "appwrite_search_docs"
FEEDBACK_TOOL_NAME = "appwrite_send_feedback"
EMBED_MODEL = "text-embedding-3-small"
DOCS_DEFAULT_LIMIT = 5
DOCS_MAX_LIMIT = 10
DOCS_DEFAULT_MIN_SCORE = 0.25
DOCS_MIN_QUERY_LENGTH = 3
DOCS_MAX_QUERY_LENGTH = 500
DOCS_MAX_BODY_BYTES = 16 * 1024

DATA_DIR = Path(__file__).parent / "data"
INDEX_FILE = "docs_index.npz"
META_MEMBER = "meta.json"

ZERO_CREATE_TOOL_NAME = "appwrite_create_zero_project"
ZERO_GET_TOOL_NAME = "appwrite_get_zero_project"
ZERO_EXTEND_TOOL_NAME = "appwrite_extend_zero_project"
ZERO_DELETE_TOOL_NAME = "appwrite_delete_zero_project"
ZERO_SOURCE = "mcp"
# Appwrite creates Zero projects one at a time, each in 20-30 seconds, so a
# create queued behind a few others takes well over a minute.
ZERO_TIMEOUT_SECONDS = 120.0
# Hidden tool results warn the agent once fewer minutes than this remain.
ZERO_WARNING_MINUTES = 10

SERVICE_PROBES = {
    "tablesdb": {
        "path": "/tablesdb",
        "items_key": "databases",
        "model": Database,
    },
    "users": {
        "path": "/users",
        "items_key": "users",
        "model": User,
    },
    "storage": {
        "path": "/storage/buckets",
        "items_key": "buckets",
        "model": Bucket,
    },
    "functions": {
        "path": "/functions",
        "items_key": "functions",
        "model": Function,
    },
    "sites": {
        "path": "/sites",
        "items_key": "sites",
        "model": Site,
    },
    "analytics": {
        "path": "/analytics/properties",
        "items_key": "properties",
        "model": AnalyticsProperty,
    },
    "messaging": {
        "path": "/messaging/messages",
        "items_key": "messages",
        "model": Message,
    },
    "teams": {
        "path": "/teams",
        "items_key": "teams",
        "model": Team,
    },
}

REDACTED_KEYS = {"password", "secret", "key", "token", "otp", "cookie", "session"}

ACTIVE_WINDOW_SECONDS = 300.0  # rolling window for "active users/clients" gauges

# Known MCP clients: the bounded set of ``client_id`` label values, each with the
# names that client reports for itself in ``clientInfo.name`` or its User-Agent
# product. A name matches after normalizing (lowercase, every run of other
# characters -> "-"), exactly or as a prefix followed by "-", longest alias
# first. Client names are client-controlled input; anything not matching
# becomes "other" to bound the label cardinality. The consumer Claude apps
# (claude.ai, Claude Desktop, and claude.ai's ``Claude-User`` fetcher) share
# ``claude-ai``; Claude Code, in any host, is ``claude-code``.
KNOWN_MCP_CLIENTS: dict[str, tuple[str, ...]] = {
    "5ire": ("5ire",),
    "amp": ("amp",),
    "antigravity": ("antigravity",),
    "bolt": ("bolt",),
    "cherry-studio": ("cherry-studio",),
    "claude-ai": ("claude", "claude-ai", "claude-desktop", "claude-user"),
    "claude-code": ("claude-code",),
    "cline": ("cline",),
    "cloudflare": ("cloudflare",),
    "codex": ("codex",),
    "continue": ("continue",),
    "copilot": ("copilot", "github-copilot"),
    "crush": ("crush",),
    "cursor": ("cursor",),
    "deepchat": ("deepchat",),
    "devin": ("devin",),
    "executor": ("executor",),
    "fast-agent": ("fast-agent",),
    "gemini": ("gemini",),
    "goose": ("goose",),
    "hermes": ("hermes",),
    "jetbrains": ("jetbrains",),
    "kilo-code": ("kilo-code",),
    "kiro": ("kiro",),
    "langchain": ("langchain",),
    "librechat": ("librechat",),
    "lm-studio": ("lm-studio",),
    "lovable": ("lovable",),
    "manus": ("manus",),
    "mcp-inspector": ("mcp-inspector",),
    "mcphub": ("mcphub",),
    "mistral": ("le-chat", "mistral", "mistralai"),
    "n8n": ("n8n",),
    "netlify": ("netlify", "netliloop"),
    "openai": ("chatgpt", "openai"),
    "opencode": ("opencode",),
    "pi": ("oh-my-pi", "omp", "pi"),
    "qoder": ("qoder",),
    "raycast": ("raycast",),
    "roo-code": ("roo-cline", "roo-code"),
    "tome": ("tome",),
    "trae": ("trae",),
    "void": ("void",),
    "vscode": ("code-insiders", "code-oss", "visual-studio-code", "vscode"),
    "warp": ("warp",),
    "windsurf": ("windsurf",),
    "witsy": ("witsy",),
    "zcode": ("zcode",),
    "zed": ("zed",),
}
