"""Generate benchmark inputs from the installed Console SDK. No live credentials."""

import json
import os
from pathlib import Path

from mcp_server_appwrite import constants as c
from mcp_server_appwrite import operator as op
from mcp_server_appwrite import server
from mcp_server_appwrite.instructions import build_instructions


def export(mode):
    manager = server.register_services(
        server.build_introspection_client(),
        profile=server.API_KEY_PROFILE if mode == "stdio" else server.OAUTH_PROFILE,
    )
    operator = server.build_operator(manager, store_results=mode == "stdio")
    entries = []
    for e in operator._catalog:
        required = ", ".join(e.required) or "none"
        description = (
            "\n   " + e.description[: op._TOOL_DESCRIPTION_LIMIT]
            if e.description
            else ""
        )
        entries.append(
            dict(
                name=e.tool_name,
                verb=e.action_verb,
                mutating=e.mutating,
                required=bool(e.required),
                tokens=op._tokenize(
                    " ".join(
                        (e.tool_name, e.description, e.service_name, e.resource_name)
                    )
                ),
                header=f"tool={e.tool_name} service={e.service_name} class={e.classification} call_tool={e.call_tool} context={e.context_scope} required={required}",
                body=description + op._format_params_block(e),
            )
        )
    data = dict(
        info=dict(
            name="Appwrite MCP Server",
            version="rmcp-slice-3.13.0",
            description=server.load_description(),
            websiteUrl=server.SERVER_WEBSITE_URL,
            icons=[dict(src=server.SERVER_ICON_URL, mimeType="image/svg+xml")],
        ),
        capabilities={
            "tools": {"listChanged": False},
            "resources": {"listChanged": False, "subscribe": False},
        },
        entries=entries,
        tools=[
            t.model_dump(by_alias=True, exclude_none=True, mode="json")
            for t in operator.get_public_tools()
        ],
        resources=[
            r.model_dump(by_alias=True, exclude_none=True, mode="json")
            for r in operator.list_resources()
        ],
        instructions=build_instructions(mode, docs_enabled=False),
        hints=[
            sorted(x)
            for x in [
                c.CREATE_HINTS,
                c.UPDATE_HINTS,
                c.DELETE_HINTS,
                {"list"},
                {"get"},
                c.READ_HINTS,
            ]
        ],
        limit=c.SEARCH_LIMIT,
        uri=c.CATALOG_URI,
    )
    dest = Path(__file__).parent / "target"
    dest.mkdir(exist_ok=True)
    (dest / f"{mode}.json").write_text(json.dumps(data))
    print(mode, len(entries))


if __name__ == "__main__":
    os.environ["OPENAI_API_KEY"] = ""
    for mode in ("stdio", "http"):
        export(mode)
