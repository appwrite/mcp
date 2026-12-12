from __future__ import annotations

import json
import re
import threading
import time
from collections import OrderedDict
from dataclasses import dataclass
from difflib import get_close_matches
from typing import Any, Callable, cast
from urllib.parse import urlparse
from uuid import uuid4

import mcp.types as types
from mcp.server.lowlevel.helper_types import ReadResourceContents

from . import charts, native, telemetry
from .apps import resource as view_resource
from .apps.views import Views
from .constants import (
    API_REFERENCE_URL,
    CALL_TOOL_NAME,
    CATALOG_URI,
    CONTEXT_TOOL_NAME,
    CREATE_HINTS,
    DELETE_HINTS,
    PAID_TOOLS,
    PREVIEW_THRESHOLD,
    READ_HINTS,
    READ_VERBS,
    RESULT_STORE_SIZE,
    RESULT_URI_TEMPLATE,
    SEARCH_LIMIT,
    SEARCH_TOOL_NAME,
    SHOW_TOOL_NAME,
    UPDATE_HINTS,
    VERBS,
    VIEW_WRITE_TOOL_NAME,
    WRITE_TOOL_NAME,
    ZERO_CREATE_TOOL_NAME,
    ZERO_DELETE_TOOL_NAME,
)
from .docs_search import DocsSearch
from .error_classification import (
    PROJECT_PAUSED_TYPE,
    UNAUTHORIZED_SCOPE_TYPE,
    ErrorCategory,
    InvalidToolInput,
    TargetContextRequired,
    WriteConfirmationRequired,
    WriteReasonRequired,
    WrongCallTool,
    classify_tool_error,
)
from .feedback import Feedback
from .headers import REASON_LENGTH, reason_error
from .tool_manager import ToolManager
from .zero import Zero

ToolContent = types.TextContent | types.ImageContent | types.EmbeddedResource
# (tool_name, arguments, project_id, organization_id, environment_id, reason,
# reveal) -> content
ToolExecutor = Callable[
    [str, dict[str, Any], str | None, str | None, str | None, str | None, bool],
    list[ToolContent],
]
ContextProvider = Callable[[dict[str, Any]], dict[str, Any]]


@dataclass(frozen=True)
class CatalogEntry:
    action_verb: str
    classification: str
    context_scope: str
    description: str
    input_schema: dict[str, Any]
    required: list[str]
    resource_name: str
    service_name: str
    tool_name: str

    @property
    def mutating(self) -> bool:
        """Anything but a recognised read. Unknown verbs (upserts, increments,
        GraphQL) may change state, so they are treated as mutations."""
        return self.classification != "read"

    @property
    def needs_approval(self) -> bool:
        """Whether the user, not only the model, approves this call: deletes and
        writes that spend money."""
        return self.classification == "delete" or self.tool_name in PAID_TOOLS

    @property
    def call_tool(self) -> str:
        """The public tool that runs this entry."""
        return WRITE_TOOL_NAME if self.mutating else CALL_TOOL_NAME


ToolOutput = list[ToolContent] | types.CallToolResult
"""A public tool's result: content, or a whole result when it also carries
``structuredContent`` (the MCP Apps views)."""


@dataclass(frozen=True)
class PublicTool:
    tool: types.Tool
    handler: Callable[[dict[str, Any]], ToolOutput]


@dataclass(frozen=True)
class SearchResult:
    entry: CatalogEntry
    missing_required: list[str]
    score: int


@dataclass
class StoredResult:
    content: list[ToolContent]
    created_at: str
    result_id: str
    text: str
    tool_name: str

    @property
    def uri(self) -> str:
        return RESULT_URI_TEMPLATE.format(result_id=self.result_id)


class ResultStore:
    def __init__(self, max_size: int = RESULT_STORE_SIZE):
        self._entries: OrderedDict[str, StoredResult] = OrderedDict()
        self._max_size = max_size
        self._lock = threading.Lock()

    def get(self, result_id: str) -> StoredResult | None:
        with self._lock:
            return self._entries.get(result_id)

    def list(self) -> list[StoredResult]:
        with self._lock:
            return list(self._entries.values())

    def save(
        self, tool_name: str, content: list[ToolContent], text: str
    ) -> StoredResult:
        result = StoredResult(
            content=content,
            created_at=_now_iso(),
            result_id=str(uuid4()),
            text=text,
            tool_name=tool_name,
        )
        with self._lock:
            self._entries[result.result_id] = result
            while len(self._entries) > self._max_size:
                self._entries.popitem(last=False)
        return result


class Operator:
    def __init__(
        self,
        tools_manager: ToolManager,
        execute_tool: ToolExecutor,
        *,
        docs_search: DocsSearch | None = None,
        context_provider: ContextProvider | None = None,
        preview_threshold: int = PREVIEW_THRESHOLD,
        require_target_context: bool = False,
        store_results: bool = True,
        search_limit: int = SEARCH_LIMIT,
        notice: str | None = None,
        zero: Zero | None = None,
        feedback: Feedback | None = None,
    ):
        self._tools_manager = tools_manager
        self._execute_tool = execute_tool
        self._docs_search = docs_search
        self._context_provider = context_provider
        self._preview_threshold = preview_threshold
        self._require_target_context = require_target_context
        self._store_results = store_results
        self._search_limit = search_limit
        self._notice = notice
        self._zero = zero
        self._feedback = feedback
        self._result_store = ResultStore()
        self._catalog = self._build_catalog()
        runtime = native.runtime()
        self._native_index = (
            runtime.Catalog(
                [
                    (
                        e.tool_name.lower(),
                        _normalize_token(e.service_name),
                        e.action_verb,
                        e.mutating,
                        e.required,
                        _catalog_tokens(e),
                    )
                    for e in self._catalog
                ]
            )
            if runtime
            else None
        )
        self._search_index = None if runtime else _SearchIndex(self._catalog)
        self._cached_catalog_json = self._catalog_json()
        self._catalog_map = {entry.tool_name: entry for entry in self._catalog}
        self._public_tools = self._build_public_tools()
        self._view_tools = {
            tool.name: PublicTool(tool, handler)
            for tool, handler in Views(self._run_view_tool).tools()
        }

    def get_catalog_resource_uri(self) -> str:
        return CATALOG_URI

    @property
    def docs_enabled(self) -> bool:
        return self._docs_search is not None

    @property
    def zero_enabled(self) -> bool:
        return self._zero is not None

    @property
    def docs_search(self) -> DocsSearch | None:
        return self._docs_search

    def get_public_tools(self, *, apps: bool = False) -> list[types.Tool]:
        """The exposed tools, with the MCP Apps view tools when ``apps``."""
        return [public.tool for public in self._tools(apps).values()]

    def has_public_tool(self, name: str) -> bool:
        """Whether ``name`` is a tool this server runs. The view tools are
        among them for every client: a view's own calls reach the server
        through its host."""
        return name in self._tools(apps=True)

    def approval(self, name: str, arguments: dict[str, Any]) -> str | None:
        """What to ask the user before this public call runs, when it is a write
        that needs their approval. ``None`` for any other call, and for a write
        the model has not confirmed or explained yet: that is refused first, so
        the user is never asked about a call that will not run."""
        if name == ZERO_DELETE_TOOL_NAME and self._zero is not None:
            return self._zero.approval()
        if name != WRITE_TOOL_NAME:
            return None
        tool_name = arguments.get("tool_name", arguments.get("toolName"))
        entry = self._catalog_map.get(tool_name) if isinstance(tool_name, str) else None
        if entry is None or not entry.needs_approval:
            return None
        if not arguments.get("confirm_write", arguments.get("confirmWrite")):
            return None
        reason = arguments.get("reason")
        if not isinstance(reason, str) or not reason.strip() or reason_error(reason):
            return None
        lines = [f"Allow {tool_name}?"]
        for label, keys in (
            ("Organization", ("organization_id", "organizationId")),
            ("Project", ("project_id", "projectId")),
            ("Environment", ("environment_id", "environmentId")),
        ):
            value = arguments.get(keys[0], arguments.get(keys[1]))
            if value:
                lines.append(f"{label}: {value}")
        try:
            target = _normalize_arguments(arguments)
        except ValueError:
            return None
        if target:
            text = json.dumps(target, default=str)
            if len(text) > _APPROVAL_ARGUMENTS_LIMIT:
                text = f"{text[:_APPROVAL_ARGUMENTS_LIMIT]}…"
            lines.append(f"Arguments: {text}")
        lines.append(f"Reason: {reason.strip()}")
        return "\n".join(lines)

    def _tools(self, apps: bool) -> dict[str, PublicTool]:
        return self._public_tools | self._view_tools if apps else self._public_tools

    def _build_public_tools(self) -> dict[str, PublicTool]:
        tools = [
            PublicTool(
                types.Tool(
                    name=CONTEXT_TOOL_NAME,
                    title=_CONTEXT_TITLE,
                    annotations=_annotations(
                        _CONTEXT_TITLE, read_only=True, open_world=True
                    ),
                    description=(
                        "Get an adaptive Appwrite account/project context summary, including "
                        "available projects and per-project service counts where the current "
                        "connection can read them. Use this before searching the hidden catalog "
                        "when orienting to a user's Appwrite workspace."
                    ),
                    input_schema={
                        "type": "object",
                        "properties": {
                            "project_id": {
                                "type": "string",
                                "description": (
                                    "Optional project ID to focus the context summary. "
                                    "The summary then lists the project's environments."
                                ),
                            },
                            "environment_id": {
                                "type": "string",
                                "description": (
                                    "Optional ID of one of the project's environments to "
                                    "summarize instead of the project. Requires project_id."
                                ),
                            },
                            "organization_id": {
                                "type": "string",
                                "description": "Optional organization ID to focus project discovery.",
                            },
                            "include_services": {
                                "type": "boolean",
                                "description": (
                                    "Include per-project service summaries. Defaults to true, "
                                    "but large project sets are skipped unless project_id is provided."
                                ),
                            },
                            "service_detail": {
                                "type": "string",
                                "enum": ["totals", "samples"],
                                "description": "Service summary detail. Defaults to totals; samples includes small item previews.",
                            },
                            "sample_limit": {
                                "type": "integer",
                                "minimum": 1,
                                "maximum": 25,
                                "description": "Maximum sample items per service when service_detail=samples. Defaults to 5.",
                            },
                        },
                        "additionalProperties": False,
                    },
                ),
                self._get_context,
            ),
            PublicTool(
                types.Tool(
                    name=SEARCH_TOOL_NAME,
                    title=_SEARCH_TITLE,
                    annotations=_annotations(
                        _SEARCH_TITLE, read_only=True, open_world=False
                    ),
                    description=(
                        "Search the hidden Appwrite tool catalog by natural language query. "
                        "Matches include parameter schemas (name, type, required/optional, "
                        "description) and name the public tool that runs each match: "
                        f"{CALL_TOOL_NAME} for reads, {WRITE_TOOL_NAME} for everything else. "
                        f"Use this before {CALL_TOOL_NAME} or {WRITE_TOOL_NAME} when using "
                        "the Appwrite operator surface."
                    ),
                    input_schema={
                        "type": "object",
                        "properties": {
                            "query": {
                                "type": "string",
                                "description": "Natural language query such as 'list databases' or 'create storage bucket'.",
                            },
                            "service_hints": {
                                "oneOf": [
                                    {"type": "string"},
                                    {"type": "array", "items": {"type": "string"}},
                                ],
                                "description": "Optional service filter such as 'tables_db', 'storage', or ['users', 'teams'].",
                            },
                            "argument_hints": {
                                "type": "object",
                                "description": "Known argument values used to boost matching tools and detect missing required fields.",
                            },
                            "include_mutating": {
                                "type": "boolean",
                                "description": "Include write and delete tools in the search results.",
                            },
                            "limit": {
                                "type": "integer",
                                "minimum": 1,
                                "maximum": 20,
                                "description": f"Maximum number of matches to return. Defaults to {self._search_limit}.",
                            },
                        },
                        "required": ["query"],
                        "additionalProperties": False,
                    },
                ),
                self._search_tools,
            ),
            PublicTool(
                types.Tool(
                    name=CALL_TOOL_NAME,
                    title=_CALL_TITLE,
                    annotations=_annotations(
                        _CALL_TITLE, read_only=True, open_world=True
                    ),
                    description=(
                        "Run a read-only hidden Appwrite tool (class=read in "
                        f"{SEARCH_TOOL_NAME} results: list and get operations) by name. "
                        "Put Appwrite parameters inside `arguments`. Create, update, delete "
                        f"and every other mutating tool runs through {WRITE_TOOL_NAME}. "
                        "Hidden Appwrite parameters accept canonical snake_case names and "
                        "common camelCase aliases. Calls the Appwrite REST API, see "
                        f"{API_REFERENCE_URL}."
                    ),
                    input_schema=_call_input_schema(write=False),
                ),
                self._call_read_tool,
            ),
            PublicTool(
                types.Tool(
                    name=WRITE_TOOL_NAME,
                    title=_WRITE_TITLE,
                    annotations=_annotations(
                        _WRITE_TITLE, read_only=False, open_world=True
                    ),
                    description=(
                        "Run a mutating hidden Appwrite tool (create, update, delete, upsert "
                        f"and every other class except read in {SEARCH_TOOL_NAME} results) "
                        "by name. Put Appwrite parameters inside `arguments`, set "
                        "confirm_write=true and give a one-line `reason` for the change, "
                        "which Appwrite records on the project's audit log. Read-only "
                        f"tools run through {CALL_TOOL_NAME}. "
                        "Hidden Appwrite parameters accept canonical snake_case names and "
                        "common camelCase aliases. Calls the Appwrite REST API, see "
                        f"{API_REFERENCE_URL}."
                    ),
                    input_schema=_call_input_schema(write=True),
                ),
                self._call_write_tool,
            ),
        ]

        if self._docs_search is not None:
            tools.append(PublicTool(self._docs_search.get_tool(), self._search_docs))

        if self._feedback is not None:
            tools.append(PublicTool(self._feedback.get_tool(), self._feedback.submit))

        if self._zero is not None:
            zero = self._zero
            for tool in zero.get_tools():
                tools.append(
                    PublicTool(
                        tool,
                        lambda arguments, name=tool.name: zero.execute(name, arguments),
                    )
                )

        return {public.tool.name: public for public in tools}

    def execute_public_tool(
        self, name: str, arguments: dict[str, Any] | None
    ) -> ToolOutput:
        start = time.monotonic()
        status = "success"
        error_type: str | None = None
        error_category: ErrorCategory | None = None
        output_chars = 0
        telemetry.tool_call_started(name)
        try:
            result = self._dispatch_public_tool(name, arguments)
            output_chars = (
                _content_size(result)
                if isinstance(result, list)
                else sum(
                    len(item.text)
                    for item in result.content
                    if isinstance(item, types.TextContent)
                )
            )
            return result
        except Exception as exc:
            status = "error"
            error_type = type(exc).__name__
            error_category = classify_tool_error(exc)
            raise
        finally:
            telemetry.record_tool_call(
                name,
                status,
                time.monotonic() - start,
                error_type=error_type,
                error_category=error_category,
                catalog_tool=self._catalog_tool_label(name, arguments),
                input_chars=len(json.dumps(arguments)) if arguments else 0,
                output_chars=output_chars,
            )

    def _catalog_tool_label(
        self, name: str, arguments: dict[str, Any] | None
    ) -> str | None:
        """The hidden tool a call tool ran, as a metric label: a catalog name,
        or ``unknown`` so a caller cannot mint label values."""
        if name not in (CALL_TOOL_NAME, WRITE_TOOL_NAME):
            return None
        arguments = arguments or {}
        tool_name = arguments.get("tool_name", arguments.get("toolName"))
        if isinstance(tool_name, str) and tool_name in self._catalog_map:
            return tool_name
        return "unknown"

    def _dispatch_public_tool(
        self, name: str, arguments: dict[str, Any] | None
    ) -> ToolOutput:
        if self._zero is not None and not self._zero.ready and name in _PROJECT_TOOLS:
            raise ValueError(
                "No Appwrite project is configured. Call "
                f"{ZERO_CREATE_TOOL_NAME} to create a temporary one, or set "
                "APPWRITE_PROJECT_ID and APPWRITE_API_KEY."
            )
        public = self._public_tools.get(name) or self._view_tools.get(name)
        if public is None:
            raise InvalidToolInput(f"Unknown public Appwrite tool {name}")
        return public.handler(arguments or {})

    def _get_context(self, arguments: dict[str, Any]) -> list[ToolContent]:
        if self._context_provider is None:
            raise RuntimeError("Appwrite context provider is not configured.")
        context = self._context_provider(arguments)
        if self._notice:
            context = {"notice": self._notice, **context}
        return [types.TextContent(type="text", text=json.dumps(context, indent=2))]

    def list_resources(self, *, apps: bool = False) -> list[types.Resource]:
        resources = [
            types.Resource(
                uri=CATALOG_URI,
                name="Appwrite Hidden Tool Catalog",
                description="Full internal Appwrite tool catalog used by the Appwrite operator surface.",
                mime_type="application/json",
                size=len(self._cached_catalog_json.encode("utf-8")),
            )
        ]

        if apps:
            resources.append(view_resource.resource())

        for stored_result in self._result_store.list():
            resources.append(
                types.Resource(
                    uri=stored_result.uri,
                    name=f"{stored_result.tool_name} result",
                    description="Stored Appwrite tool result. Read this resource to inspect the full output.",
                    mime_type="application/json",
                    size=len(stored_result.text.encode("utf-8")),
                )
            )

        return resources

    def list_resource_templates(self) -> list[types.ResourceTemplate]:
        return [
            types.ResourceTemplate(
                uri_template=RESULT_URI_TEMPLATE,
                name="Stored Appwrite Tool Result",
                description=(
                    f"Stored result payloads created by {CALL_TOOL_NAME}, "
                    f"{WRITE_TOOL_NAME} and the docs search."
                ),
                mime_type="application/json",
            )
        ]

    def read_resource(self, uri: str) -> list[ReadResourceContents]:
        parsed = urlparse(uri)

        if uri == CATALOG_URI:
            return [ReadResourceContents(self._cached_catalog_json, "application/json")]

        if view_resource.serves(uri):
            return [view_resource.read()]

        if (
            parsed.scheme == "appwrite"
            and parsed.netloc == "operator"
            and parsed.path.startswith("/results/")
        ):
            result_id = parsed.path.split("/")[-1]
            stored_result = self._result_store.get(result_id)
            if not stored_result:
                raise ValueError(f"Stored result {result_id} was not found.")
            return [ReadResourceContents(stored_result.text, "application/json")]

        raise ValueError(f"Unknown resource URI: {uri}")

    def _build_catalog(self) -> list[CatalogEntry]:
        entries: list[CatalogEntry] = []
        for tool in self._tools_manager.get_all_tools():
            parsed = _parse_tool_name(tool.name)
            input_schema = tool.input_schema or {}
            tool_info = self._tools_manager.get_tool(tool.name) or {}
            entries.append(
                CatalogEntry(
                    action_verb=parsed["action_verb"],
                    classification=parsed["classification"],
                    context_scope=str(tool_info.get("context_scope", "console")),
                    description=tool.description or "",
                    input_schema=input_schema,
                    required=list(input_schema.get("required", [])),
                    resource_name=parsed["resource_name"],
                    service_name=parsed["service_name"],
                    tool_name=tool.name,
                )
            )
        return entries

    def _catalog_json(self) -> str:
        # Parameter names and shapes are included (descriptions are not, to keep
        # the resource small) so a client can read the catalog once instead of
        # paying a search call per tool it already knows it wants.
        return json.dumps(
            [
                {
                    "action_verb": entry.action_verb,
                    "call_tool": entry.call_tool,
                    "classification": entry.classification,
                    "context_scope": entry.context_scope,
                    "description": entry.description[:_CATALOG_DESCRIPTION_LIMIT],
                    "parameters": _catalog_parameters(entry),
                    "required": entry.required,
                    "resource_name": entry.resource_name,
                    "service_name": entry.service_name,
                    "tool_name": entry.tool_name,
                }
                for entry in self._catalog
            ],
            indent=2,
            ensure_ascii=False,
        )

    def _search_docs(self, arguments: dict[str, Any]) -> list[ToolContent]:
        if self._docs_search is None:
            raise RuntimeError("Appwrite docs search is not configured.")
        content = self._docs_search.search(arguments)
        return self._preview_or_store_result(self._docs_search.get_tool().name, content)

    def _search_tools(self, arguments: dict[str, Any]) -> list[ToolContent]:
        query = str(arguments.get("query", "")).strip()
        if len(query) < 3:
            raise InvalidToolInput("query must be at least 3 characters long.")

        include_mutating = _resolve_include_mutating(
            arguments.get("include_mutating", arguments.get("includeMutating")),
            query,
        )
        matches = self._search_catalog(
            query=query,
            service_hints=_normalize_string_list(
                arguments.get("service_hints", arguments.get("serviceHints"))
            ),
            argument_hints=_normalize_object(
                arguments.get("argument_hints", arguments.get("argumentHints"))
            ),
            include_mutating=include_mutating,
            limit=_normalize_limit(arguments.get("limit"), self._search_limit),
        )

        lines: list[str] = []
        if not matches:
            telemetry.record_search_empty()
            lines.append("No Appwrite tools matched. Try broader terms.")
        else:
            for index, match in enumerate(matches, start=1):
                required = (
                    ", ".join(match.entry.required) if match.entry.required else "none"
                )
                missing = (
                    f" missing={', '.join(match.missing_required)}"
                    if match.missing_required
                    else ""
                )
                description = (
                    f"\n   {match.entry.description[:_TOOL_DESCRIPTION_LIMIT]}"
                    if match.entry.description
                    else ""
                )
                params = _format_params_block(match.entry)
                lines.append(
                    f"{index}. tool={match.entry.tool_name} service={match.entry.service_name} "
                    f"class={match.entry.classification} call_tool={match.entry.call_tool} "
                    f"context={match.entry.context_scope} "
                    f"required={required}{missing} "
                    f"score={match.score}{description}{params}"
                )
            lines.append("")
            lines.append(
                "Run each match through its call_tool with tool_name and arguments: "
                f"reads through {CALL_TOOL_NAME}, everything else through "
                f"{WRITE_TOOL_NAME} with confirm_write=true and a reason. "
                f"Full catalog resource: {CATALOG_URI}"
            )

        return [types.TextContent(type="text", text="\n".join(lines))]

    def _call_read_tool(self, raw_arguments: dict[str, Any]) -> ToolOutput:
        return self._call_hidden_tool(raw_arguments, write=False)

    def _call_write_tool(self, raw_arguments: dict[str, Any]) -> ToolOutput:
        return self._call_hidden_tool(raw_arguments, write=True)

    def _call_hidden_tool(
        self, raw_arguments: dict[str, Any], *, write: bool
    ) -> ToolOutput:
        tool_name = raw_arguments.get("tool_name", raw_arguments.get("toolName"))
        content = self._run_hidden_tool(raw_arguments, write)
        # Read before a long result is cut to a preview, so the chart has every point.
        series = None if write else charts.matrix(content)
        content = self._preview_or_store_result(str(tool_name), content)
        warning = self._zero.warning() if self._zero is not None else None
        if warning:
            content = [*content, types.TextContent(type="text", text=warning)]
        if series is None:
            return content
        return types.CallToolResult(
            content=cast(list[types.ContentBlock], content), structured_content=series
        )

    def _run_view_tool(
        self, raw_arguments: dict[str, Any], write: bool
    ) -> list[ToolContent]:
        """Run a hidden tool for the Appwrite view. Its writes follow a person's
        confirmation in the view, which asks for no reason, so one is optional."""
        return self._run_hidden_tool(raw_arguments, write, reason_required=False)

    def _run_hidden_tool(
        self,
        raw_arguments: dict[str, Any],
        write: bool,
        *,
        reason_required: bool = True,
    ) -> list[ToolContent]:
        """Validate and run a hidden tool, returning its whole result."""
        tool_name = raw_arguments.get("tool_name", raw_arguments.get("toolName"))
        if not isinstance(tool_name, str) or not tool_name:
            raise InvalidToolInput("tool_name is required.")

        entry = self._catalog_map.get(tool_name)
        if not entry:
            telemetry.record_hallucination(tool_name)
            # Naming the near misses saves the search round trip a near-miss guess
            # would otherwise cost.
            suggestions = get_close_matches(
                tool_name, self._catalog_map, n=_SUGGESTION_LIMIT, cutoff=0.6
            )
            hint = (
                f" Closest matches: {', '.join(suggestions)}."
                if suggestions
                else f" Use {SEARCH_TOOL_NAME} to find the right tool."
            )
            raise InvalidToolInput(f"Tool {tool_name} was not found.{hint}")

        # Each public call tool runs one side of the read/mutate line, so its
        # annotations describe every call it accepts.
        if entry.mutating != write:
            confirmation = " with confirm_write=true" if entry.mutating else ""
            raise WrongCallTool(
                f"Tool {tool_name} is {entry.classification}. Call it through "
                f"{entry.call_tool}{confirmation}."
            )
        confirm_write = bool(
            raw_arguments.get("confirm_write", raw_arguments.get("confirmWrite", False))
        )
        if write and not confirm_write:
            raise WriteConfirmationRequired(
                f"Tool {tool_name} is {entry.classification}. Re-run {WRITE_TOOL_NAME} "
                "with confirm_write=true if you intend to mutate Appwrite state."
            )
        reason = _write_reason(tool_name, entry, raw_arguments, write, reason_required)

        project_id = raw_arguments.get("project_id", raw_arguments.get("projectId"))
        organization_id = raw_arguments.get(
            "organization_id", raw_arguments.get("organizationId")
        )
        environment_id = raw_arguments.get(
            "environment_id", raw_arguments.get("environmentId")
        )
        if self._require_target_context and environment_id and not project_id:
            raise InvalidToolInput(
                "environment_id requires project_id: pass the ID of the project the "
                "environment belongs to as project_id."
            )
        if self._require_target_context:
            if entry.context_scope == "project" and not project_id:
                raise InvalidToolInput(
                    f"Tool {tool_name} requires project_id. Use {CONTEXT_TOOL_NAME} "
                    "to select a project, then retry with that project ID."
                )
            if entry.context_scope == "organization" and not organization_id:
                raise InvalidToolInput(
                    f"Tool {tool_name} requires organization_id. Use {CONTEXT_TOOL_NAME} "
                    "to select an organization, then retry with that organization ID."
                )
        reveal = bool(
            raw_arguments.get("reveal_secrets", raw_arguments.get("revealSecrets"))
        )
        arguments_object = _normalize_arguments(raw_arguments)
        try:
            return self._execute_tool(
                tool_name,
                arguments_object,
                project_id,
                organization_id,
                environment_id or None,
                reason,
                reveal,
            )
        except RuntimeError as exc:
            # A Zero project that ran out or is gone: say what to do instead.
            explained = self._zero.explain(exc.__cause__) if self._zero else None
            if explained:
                raise RuntimeError(explained) from exc
            if (
                self._require_target_context
                and not project_id
                and not organization_id
                and getattr(exc.__cause__, "type", None) == UNAUTHORIZED_SCOPE_TYPE
            ):
                raise TargetContextRequired(
                    f"Tool {tool_name} cannot run at the console level. {exc} "
                    "Signing in again will not change this. If it acts on a "
                    f"project, retry with project_id; use {CONTEXT_TOOL_NAME} "
                    "to find one."
                ) from exc
            if getattr(exc.__cause__, "type", None) == PROJECT_PAUSED_TYPE:
                # Appwrite resumes a project only for a browser running the
                # Console, so no tool can, and searching for one wastes turns.
                raise RuntimeError(
                    f"{exc} No tool can resume a paused project: ask the user "
                    "to open it in the Appwrite Console and resume it there, "
                    "then retry."
                ) from exc
            raise

    def _preview_or_store_result(
        self, tool_name: str, content: list[ToolContent]
    ) -> list[ToolContent]:
        if not self._store_results:
            return content

        if all(isinstance(item, types.TextContent) for item in content):
            full_text = "\n".join(
                item.text for item in content if isinstance(item, types.TextContent)
            ).strip()
            if len(full_text) <= self._preview_threshold:
                return content

            stored_result = self._result_store.save(
                tool_name, content, _serialize_content(content)
            )
            preview = full_text[: self._preview_threshold]
            return [
                types.TextContent(
                    type="text",
                    text=(
                        f"{preview}\n...\nFull result stored at {stored_result.uri}. "
                        "Use resources/read with that URI to inspect the complete output."
                    ),
                )
            ]

        stored_result = self._result_store.save(
            tool_name, content, _serialize_content(content)
        )
        summary = ", ".join(_summarize_content_item(item) for item in content)
        return [
            types.TextContent(
                type="text",
                text=(
                    f"Result for {tool_name} was stored at {stored_result.uri}. "
                    f"Content summary: {summary}. Use resources/read with that URI to inspect the full payload."
                ),
            )
        ]

    def _search_catalog(
        self,
        *,
        query: str,
        service_hints: list[str] | None,
        argument_hints: dict[str, Any] | None,
        include_mutating: bool,
        limit: int,
    ) -> list[SearchResult]:
        query_tokens = _tokenize(query)
        query_lower = query.lower()
        service_hint_set = {_normalize_token(item) for item in (service_hints or [])}
        ranked: list[SearchResult] = []

        query_intent = _infer_query_intent(query_tokens)
        if self._native_index is not None:
            rows = self._native_index.rank(
                query_lower,
                query_tokens,
                query_intent or "",
                service_hint_set,
                set(argument_hints or {}),
                include_mutating,
                limit,
            )
            return [
                SearchResult(
                    entry=self._catalog[i],
                    missing_required=_get_missing_required(
                        self._catalog[i], argument_hints
                    ),
                    score=score,
                )
                for i, score in rows
            ]
        assert self._search_index is not None
        scores = self._search_index.scores(query_tokens)
        for index, entry in enumerate(self._catalog):
            if not include_mutating and entry.mutating:
                continue

            if (
                service_hint_set
                and _normalize_token(entry.service_name) not in service_hint_set
            ):
                continue

            missing_required = _get_missing_required(entry, argument_hints)
            score = _compute_score(
                entry,
                scores.get(index, 0),
                query_intent,
                query_lower,
                service_hint_set,
                missing_required,
            )
            # Relevance is gated by whether the query names the entry at all
            # (see _compute_score), not by a score threshold: an inflection is a
            # weaker signal than an exact token but still a real match, and a
            # numeric floor on top of the gate only discards those.
            if score <= 0:
                continue
            ranked.append(
                SearchResult(
                    entry=entry, missing_required=missing_required, score=score
                )
            )

        ranked.sort(key=lambda item: (-item.score, item.entry.tool_name))
        return ranked[:limit]


_CONTEXT_TITLE = "Get Appwrite context"
_SEARCH_TITLE = "Search Appwrite tools"
_CALL_TITLE = "Run Appwrite read operation"
_WRITE_TITLE = "Run Appwrite write operation"


def _annotations(
    title: str, *, read_only: bool, open_world: bool
) -> types.ToolAnnotations:
    """Every hint explicit: directory reviews reject unset hints and check them
    against what the tool does. A read is safe to repeat; a write may create,
    overwrite or delete, so it is neither."""
    return types.ToolAnnotations(
        title=title,
        read_only_hint=read_only,
        destructive_hint=not read_only,
        idempotent_hint=read_only,
        open_world_hint=open_world,
    )


def _call_input_schema(*, write: bool) -> dict[str, Any]:
    properties: dict[str, Any] = {
        "tool_name": {
            "type": "string",
            "description": (
                f"Exact hidden Appwrite tool name returned by {SEARCH_TOOL_NAME} "
                f"with call_tool={WRITE_TOOL_NAME if write else CALL_TOOL_NAME}."
            ),
        },
        "arguments": {
            "type": "object",
            "description": "Arguments to forward to the hidden Appwrite tool.",
        },
    }
    if write:
        properties["confirm_write"] = {
            "type": "boolean",
            "description": "Required: set true to confirm the mutation.",
        }
        properties["reason"] = {
            "type": "string",
            "maxLength": REASON_LENGTH,
            "description": (
                "Why you are making this change, in one line (max "
                f"{REASON_LENGTH} characters). Recorded on the project's audit "
                "log and shown in the Activity tab next to the change."
            ),
        }
    properties["reveal_secrets"] = {
        "type": "boolean",
        "description": (
            "Return secrets in full: API key and token secrets, signing keys, "
            "client secrets, password hashes and other fields Appwrite marks "
            "secret. Off by default, so they are redacted and replaced with a "
            "fingerprint. Set true only when the user explicitly asks to see a "
            "secret in this conversation."
        ),
    }
    properties |= {
        "project_id": {
            "type": "string",
            "description": (
                "Appwrite project ID to act on (sent as X-Appwrite-Project). "
                "The connection authenticates against the Appwrite console, which "
                "can list your projects/organizations but holds no data — so "
                "project-scoped tools (Advisor, databases, documents, vectors, users, "
                "storage, functions, messaging, sites, usage, VCS, and WAF) "
                "require this. Search results identify each tool's context. Discover a project "
                "first, then pass its id. Omit for console/account-level tools."
            ),
        },
        "organization_id": {
            "type": "string",
            "description": (
                "Appwrite organization (team) ID to act on (sent as "
                "X-Appwrite-Organization). Required for organization-scoped "
                "console tools such as creating a project. Omit otherwise."
            ),
        },
        "environment_id": {
            "type": "string",
            "description": (
                "ID of a project environment (Appwrite Cloud) to act in, sent as "
                "X-Appwrite-Environment. Pass it with project_id set to the ID of "
                f"the project the environment belongs to; {CONTEXT_TOOL_NAME} with "
                "project_id lists them. Omit to act in the project itself."
            ),
        },
    }
    return {
        "type": "object",
        "properties": properties,
        "required": ["tool_name", "reason"] if write else ["tool_name"],
        "additionalProperties": True,
    }


def _write_reason(
    tool_name: str,
    entry: CatalogEntry,
    raw_arguments: dict[str, Any],
    write: bool,
    required: bool,
) -> str | None:
    """The reason a write gives, checked as Appwrite checks it. Reads send none."""
    if not write:
        return None
    reason = raw_arguments.get("reason")
    reason = reason.strip() if isinstance(reason, str) else ""
    if not reason:
        if not required:
            return None
        raise WriteReasonRequired(
            f"Tool {tool_name} is {entry.classification}. Re-run {WRITE_TOOL_NAME} "
            "with reason set to why you are making this change, in one line (max "
            f"{REASON_LENGTH} characters). Appwrite records it on the project's "
            "audit log."
        )
    error = reason_error(reason)
    if error:
        raise WriteReasonRequired(f"{error} Re-run {WRITE_TOOL_NAME} with it fixed.")
    return reason


# Public tools that need a project; Zero mode refuses them until one exists.
_PROJECT_TOOLS = frozenset(
    {
        CONTEXT_TOOL_NAME,
        CALL_TOOL_NAME,
        WRITE_TOOL_NAME,
        SHOW_TOOL_NAME,
        VIEW_WRITE_TOOL_NAME,
    }
)


_MIN_INFLECTION_TOKEN_LENGTH = 3
_MAX_INFLECTION_SUFFIX = 2
_SUGGESTION_LIMIT = 5
# A read whose query names neither "get" nor "list".
AMBIGUOUS_READ_INTENT = "read"


def _normalize_token(value: str) -> str:
    return re.sub(r"[^a-z0-9]+", "_", value.lower()).strip("_")


def _tokenize(value: str) -> list[str]:
    normalized = re.sub(r"([a-z0-9])([A-Z])", r"\1 \2", value)
    tokens = re.split(r"[^a-zA-Z0-9]+", normalized.lower())
    return list(dict.fromkeys(token for token in tokens if len(token) >= 2))


def _is_inflection(first: str, second: str) -> bool:
    """Whether two tokens differ only by a common inflection.

    Searching "row" must still find ``list_rows``, and "policy" must find
    ``policies``. Plain containment is too loose to carry that — it also matches
    "id" against "identity" and pulled unrelated services into every result — so
    require a shared stem and a short difference in length instead.
    """
    shorter, longer = sorted((first, second), key=len)
    if len(shorter) < _MIN_INFLECTION_TOKEN_LENGTH:
        return False
    if len(longer) - len(shorter) > _MAX_INFLECTION_SUFFIX:
        return False

    shared = 0
    for shorter_char, longer_char in zip(shorter, longer):
        if shorter_char != longer_char:
            break
        shared += 1

    return shared >= _MIN_INFLECTION_TOKEN_LENGTH and shared >= len(shorter) - 2


def _classify_verb(action_verb: str) -> str:
    if action_verb in READ_VERBS:
        return "read"
    if action_verb in {"create", "update"}:
        return "write"
    if action_verb == "delete":
        return "delete"
    return "unknown"


def _parse_tool_name(tool_name: str) -> dict[str, str]:
    tokens = [token for token in tool_name.lower().split("_") if token]
    verb_index = next(
        (index for index, token in enumerate(tokens) if token in VERBS), -1
    )
    if verb_index < 0:
        return {
            "action_verb": "unknown",
            "classification": "unknown",
            "resource_name": "",
            "service_name": tool_name,
        }

    action_verb = tokens[verb_index]
    return {
        "action_verb": action_verb,
        "classification": _classify_verb(action_verb),
        "resource_name": "_".join(tokens[verb_index + 1 :]),
        "service_name": "_".join(tokens[:verb_index]),
    }


def _get_missing_required(
    entry: CatalogEntry, argument_hints: dict[str, Any] | None
) -> list[str]:
    if not argument_hints:
        return []
    return [name for name in entry.required if name not in argument_hints]


def _has_schema_property(entry: CatalogEntry, key: str) -> bool:
    properties = entry.input_schema.get("properties")
    return isinstance(properties, dict) and key in properties


_PARAM_DESCRIPTION_LIMIT = 600
_TOOL_DESCRIPTION_LIMIT = 400
# Keeps the approval form readable when a write carries a large payload.
_APPROVAL_ARGUMENTS_LIMIT = 500
_CATALOG_DESCRIPTION_LIMIT = 200


def _json_schema_type_label(schema: dict[str, Any] | Any) -> str:
    """Render a parameter's accepted shape.

    Search output is the only channel through which the model sees a hidden
    tool's schema, so enum members and union branches must survive: labelling a
    ``oneOf[string, object]`` upload parameter as ``string`` makes the object
    form undiscoverable, and dropping enum members leaves values unguessable.
    """
    if not isinstance(schema, dict):
        return "string"

    branches = schema.get("oneOf") or schema.get("anyOf")
    if isinstance(branches, list) and branches:
        labels = list(
            dict.fromkeys(_json_schema_type_label(branch) for branch in branches)
        )
        return "|".join(labels)

    schema_type = schema.get("type")
    if schema_type == "array":
        items = schema.get("items")
        if isinstance(items, dict):
            return f"array[{_json_schema_type_label(items)}]"
        return "array"

    label = schema_type if isinstance(schema_type, str) and schema_type else "string"

    enum_values = schema.get("enum")
    if isinstance(enum_values, list) and enum_values:
        members = "|".join(str(value) for value in enum_values)
        return f"{label} enum[{members}]"

    return label


def _catalog_parameters(entry: CatalogEntry) -> dict[str, str]:
    properties = entry.input_schema.get("properties")
    if not isinstance(properties, dict):
        return {}
    return {
        name: _json_schema_type_label(schema) for name, schema in properties.items()
    }


def _object_keys_hint(schema: dict[str, Any] | Any) -> str:
    """Names of the properties an object parameter (or object branch) accepts."""
    if not isinstance(schema, dict):
        return ""

    keys: list[str] = []
    candidates = [schema]
    branches = schema.get("oneOf") or schema.get("anyOf")
    if isinstance(branches, list):
        candidates.extend(branch for branch in branches if isinstance(branch, dict))

    for candidate in candidates:
        properties = candidate.get("properties")
        if isinstance(properties, dict):
            keys.extend(key for key in properties if key not in keys)

    return ", ".join(keys)


def _format_params_block(entry: CatalogEntry) -> str:
    properties = entry.input_schema.get("properties")
    if not isinstance(properties, dict) or not properties:
        return ""

    required = set(entry.required)
    ordered_names = [name for name in entry.required if name in properties]
    ordered_names.extend(name for name in properties if name not in required)

    lines = ["\n   params:"]
    for name in ordered_names:
        prop_schema = properties.get(name)
        if not isinstance(prop_schema, dict):
            prop_schema = {}
        type_label = _json_schema_type_label(prop_schema)
        requirement = "required" if name in required else "optional"
        description = str(prop_schema.get("description") or "").strip()
        if description:
            lines.append(
                f"     - {name} ({type_label}, {requirement}): "
                f"{description[:_PARAM_DESCRIPTION_LIMIT]}"
            )
        else:
            lines.append(f"     - {name} ({type_label}, {requirement})")

        object_keys = _object_keys_hint(prop_schema)
        if object_keys:
            lines.append(f"       object keys: {object_keys}")

    return "\n".join(lines)


def _catalog_tokens(entry: CatalogEntry) -> list[str]:
    return _tokenize(
        " ".join(
            (
                entry.tool_name,
                entry.description,
                entry.service_name,
                entry.resource_name,
            )
        )
    )


class _SearchIndex:
    """Group catalog tokens by the prefix required for an inflection.

    Store catalog positions, not names: each query token contributes at most
    once per entry, even when several words share its stem. Never cache user
    queries or request-specific hints.
    """

    def __init__(self, catalog: list[CatalogEntry]) -> None:
        self._groups: dict[str, dict[str, list[int]]] = {}
        for index, entry in enumerate(catalog):
            for token in _catalog_tokens(entry):
                group = self._groups.setdefault(
                    token[:_MIN_INFLECTION_TOKEN_LENGTH], {}
                )
                group.setdefault(token, []).append(index)

    def scores(self, tokens: list[str]) -> dict[int, int]:
        scores: dict[int, int] = {}
        for token in tokens:
            group = self._groups.get(token[:_MIN_INFLECTION_TOKEN_LENGTH])
            if not group:
                continue
            related: set[int] = set()
            for word, positions in group.items():
                if word != token and _is_inflection(token, word):
                    related.update(positions)
            for index in group.get(token, []):
                related.discard(index)
                scores[index] = scores.get(index, 0) + 5
            for index in related:
                scores[index] = scores.get(index, 0) + 3
        return scores


def _compute_score(
    entry: CatalogEntry,
    score: int,
    query_intent: str | None,
    query_lower: str,
    service_hints: set[str],
    missing_required: list[str],
) -> int:
    names_this_tool = entry.tool_name.lower() in query_lower
    hinted_service = bool(
        service_hints and _normalize_token(entry.service_name) in service_hints
    )
    # An entry nothing in the query actually names is noise, however much
    # generic credit the heuristics below would award it.
    if not score and not hinted_service and not names_this_tool:
        return 0

    if hinted_service:
        score += 8

    if query_intent == AMBIGUOUS_READ_INTENT:
        # Let the resource tokens decide between get and list.
        score += 6 if not entry.mutating else -5
    elif query_intent == entry.action_verb:
        score += 12
    elif query_intent:
        if query_intent in READ_VERBS and entry.mutating:
            score -= 5
        elif query_intent not in READ_VERBS and not entry.mutating:
            score -= 5

    if not entry.mutating and not query_intent:
        score += 2

    if missing_required:
        score -= 2 * len(missing_required)
    elif entry.required:
        score += 3

    if names_this_tool:
        score += 10

    return score


def _infer_query_intent(query_tokens: list[str]) -> str | None:
    """Infer the action the query is asking for.

    ``AMBIGUOUS_READ_INTENT`` means "a read, but get or list is undecided" —
    words like "read" or "fetch" name neither. Collapsing them onto ``get``
    scored every single-item tool above every list tool, so "read rows with
    pagination" returned eight get-one-row tools and no list tool at all.
    """
    token_set = set(query_tokens)
    if token_set & CREATE_HINTS:
        return "create"
    if token_set & UPDATE_HINTS:
        return "update"
    if token_set & DELETE_HINTS:
        return "delete"
    if token_set & {"list"}:
        return "list"
    if token_set & {"get"}:
        return "get"
    if token_set & READ_HINTS:
        return AMBIGUOUS_READ_INTENT
    return None


def _resolve_include_mutating(value: Any, query: str) -> bool:
    if value is not None:
        return bool(value)

    query_intent = _infer_query_intent(_tokenize(query))
    return query_intent not in {None, "list", "get", AMBIGUOUS_READ_INTENT}


def _normalize_string_list(value: Any) -> list[str] | None:
    if value is None:
        return None
    if isinstance(value, str):
        return [value]
    if isinstance(value, list):
        return [str(item) for item in value]
    raise InvalidToolInput("Expected a string or list of strings.")


def _normalize_object(value: Any) -> dict[str, Any] | None:
    if value is None:
        return None
    if isinstance(value, dict):
        return value
    raise InvalidToolInput("Expected an object.")


def _normalize_limit(value: Any, default: int) -> int:
    if value is None:
        return default
    limit = int(value)
    if limit < 1:
        raise InvalidToolInput("limit must be at least 1.")
    return min(limit, 20)


def _normalize_arguments(raw_arguments: dict[str, Any]) -> dict[str, Any]:
    merged_arguments: dict[str, Any] = {}

    arguments_value = raw_arguments.get("arguments", raw_arguments.get("args"))
    if isinstance(arguments_value, dict):
        merged_arguments.update(arguments_value)
    elif isinstance(arguments_value, str):
        try:
            parsed = json.loads(arguments_value)
        except json.JSONDecodeError as exc:
            raise InvalidToolInput(
                "arguments must be valid JSON when passed as a string."
            ) from exc
        if not isinstance(parsed, dict):
            raise InvalidToolInput("arguments JSON must decode to an object.")
        merged_arguments.update(parsed)

    for key, value in raw_arguments.items():
        if key in {
            "tool_name",
            "toolName",
            "arguments",
            "args",
            "confirm_write",
            "confirmWrite",
            "project_id",
            "projectId",
            "organization_id",
            "organizationId",
            "environment_id",
            "environmentId",
            "reason",
            "reveal_secrets",
            "revealSecrets",
        }:
            continue
        if value is not None:
            merged_arguments[key] = value

    return merged_arguments


def _content_size(content: list[ToolContent]) -> int:
    total = 0
    for item in content:
        if isinstance(item, types.TextContent):
            total += len(item.text)
        elif isinstance(item, types.ImageContent):
            total += len(item.data)
        else:
            text = getattr(item.resource, "text", None)
            blob = getattr(item.resource, "blob", None)
            total += len(text or blob or "")
    return total


def _serialize_content(content: list[ToolContent]) -> str:
    return json.dumps(
        [item.model_dump(mode="json", by_alias=True) for item in content],
        indent=2,
        ensure_ascii=False,
    )


def _summarize_content_item(item: ToolContent) -> str:
    if isinstance(item, types.TextContent):
        preview = item.text.strip().splitlines()[0] if item.text.strip() else "text"
        return f"text:{preview[:60]}"
    if isinstance(item, types.ImageContent):
        return f"image:{item.mime_type}"
    return f"resource:{item.resource.mime_type or 'application/octet-stream'}"


def _now_iso() -> str:
    from datetime import datetime, timezone

    return datetime.now(timezone.utc).isoformat()
