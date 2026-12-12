"""Check rmcp cancellation against a suspended, side-effect-free SDK handler."""

import asyncio
import json
import os
import sys


async def fixture():
    from mcp import types
    from mcp.server import Server

    from mcp_server_appwrite.native import serve_stdio

    started = asyncio.Event()
    cancelled = asyncio.Event()

    async def call(ctx, params):
        if params.name == "wait":
            started.set()
            try:
                await asyncio.Event().wait()
            except asyncio.CancelledError:
                cancelled.set()
                raise
        elif params.name == "started":
            await started.wait()
        elif params.name == "cancelled":
            await cancelled.wait()
        return types.CallToolResult(
            content=[types.TextContent(type="text", text=params.name)]
        )

    class Empty:
        def get_public_tools(self, *, apps):
            return []

    await serve_stdio(Server("fixture", version="1", on_call_tool=call), Empty())


async def check():
    proc = await asyncio.create_subprocess_exec(
        sys.executable,
        __file__,
        "child",
        stdin=-1,
        stdout=-1,
        env={**os.environ, "MCP_RUST": "1", "PYTHON_DOTENV_DISABLED": "1"},
    )

    def send(method, params, id=None):
        msg = dict(jsonrpc="2.0", method=method, params=params)
        if id is not None:
            msg["id"] = id
        proc.stdin.write(json.dumps(msg).encode() + b"\n")

    async def receive(id):
        while True:
            result = json.loads(await asyncio.wait_for(proc.stdout.readline(), 10))
            if result["id"] == 1:
                assert "error" in result
                continue
            assert result["id"] == id, result
            return result["result"]

    try:
        send(
            "initialize",
            dict(
                protocolVersion="2025-11-25",
                capabilities={},
                clientInfo=dict(name="fixture", version="1"),
            ),
            0,
        )
        await receive(0)
        send("notifications/initialized", {})
        send("tools/call", {"name": "wait"}, 1)
        send("tools/call", {"name": "started"}, 2)
        assert (await receive(2))["content"][0]["text"] == "started"
        send("notifications/cancelled", {"requestId": 1})
        send("tools/call", {"name": "cancelled"}, 3)
        assert (await receive(3))["content"][0]["text"] == "cancelled"
        proc.stdin.close()
        if await asyncio.wait_for(proc.wait(), 10):
            raise RuntimeError("stdio failed")
    finally:
        if proc.returncode is None:
            proc.kill()
            await proc.wait()


if __name__ == "__main__":
    asyncio.run(fixture() if sys.argv[1:] else check())
