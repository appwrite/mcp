"""Opt-in rmcp runtime. Keep SDK calls and mutable state on the original loop."""

import asyncio
import importlib
import json
import os
from collections.abc import Callable
from concurrent.futures import Future
from types import SimpleNamespace
from typing import TYPE_CHECKING, Any

import mcp.types as types
from mcp import MCPError
from mcp.server import NotificationOptions, Server, ServerRequestContext
from mcp.types.version import LATEST_PROTOCOL_VERSION
from pydantic import ValidationError

if TYPE_CHECKING:
    from .operator import Operator


def runtime() -> Any:
    if os.getenv("MCP_RUST") != "1":
        return None
    try:
        return importlib.import_module("appwrite_mcp_core")
    except ImportError as exc:
        raise RuntimeError(
            "MCP_RUST=1 requires the extension in rust/README.md"
        ) from exc


async def serve_stdio(server: Server, operator: "Operator") -> None:
    loop = asyncio.get_running_loop()
    options = server.create_initialization_options(NotificationOptions())
    info = types.InitializeResult(
        protocol_version=LATEST_PROTOCOL_VERSION,
        capabilities=options.capabilities,
        instructions=options.instructions,
        server_info=types.Implementation(
            name=options.server_name,
            version=options.server_version,
            description=options.description,
            website_url=options.website_url,
            icons=options.icons,
        ),
    )

    async def invoke(method: str, payload: str, reply: Callable[[str], None]) -> None:
        try:
            request = json.loads(payload)
            entry = server.get_request_handler(method)
            if entry is None:
                raise MCPError(types.METHOD_NOT_FOUND, "Method not found")
            raw = request["params"] or {}
            raw["_meta"] = request["meta"]
            params: Any = entry.params_type.model_validate(raw, by_name=False)
            client = request["client"]
            # The operator reads only handshake identity from the session.
            # Outbound protocol requests belong to rmcp.
            session: Any = SimpleNamespace(
                client_params=(
                    types.InitializeRequestParams.model_validate(client)
                    if client
                    else None
                )
            )
            ctx = ServerRequestContext(
                session=session,
                lifespan_context=None,
                protocol_version=request["version"] or LATEST_PROTOCOL_VERSION,
                method=method,
                request_id=request["id"],
                meta=params.meta,
                params=raw,
            )
            result: Any = await entry.handler(ctx, params)
            data = result.model_dump_json(by_alias=True, exclude_none=True)
            reply('{"result":' + data + "}")
        except MCPError as exc:
            reply('{"error":' + exc.error.model_dump_json(exclude_none=True) + "}")
        except ValidationError:
            reply('{"error":{"code":-32602,"message":"Invalid params"}}')
        except Exception:
            reply('{"error":{"code":-32603,"message":"Appwrite handler failed"}}')

    def dispatch(method: str, payload: str, reply: Callable[[str], None]) -> Future:
        return asyncio.run_coroutine_threadsafe(invoke(method, payload, reply), loop)

    await asyncio.to_thread(
        runtime().serve_stdio,
        info.model_dump_json(by_alias=True, exclude_none=True),
        json.dumps(
            [
                types.ListToolsResult(
                    tools=operator.get_public_tools(apps=apps)
                ).model_dump(mode="json", by_alias=True, exclude_none=True)
                for apps in (False, True)
            ]
        ),
        dispatch,
    )
