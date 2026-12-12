"""Cross-runtime checks for all catalog entries and the modern stdio envelope."""

import json
import os
import select
import subprocess
import sys
from unittest.mock import patch

from mcp_server_appwrite import server


def catalog(profile):
    manager = server.register_services(
        server.build_introspection_client(), profile=profile
    )
    with patch.dict(os.environ, MCP_RUST="0"):
        reference = server.build_operator(manager)
    with patch.dict(os.environ, MCP_RUST="1"):
        candidate = server.build_operator(manager)
    cases = [
        {"query": "policy policies policy", "limit": 1},
        {"query": "listUsers", "includeMutating": True},
        {"query": "read rows with pagination"},
        {
            "query": "get",
            "serviceHints": ["tables-db", "users"],
            "argumentHints": {"user_id": "test"},
        },
        {"query": "🍃 nonexistent"},
        {"query": "upload", "include_mutating": False},
    ]
    for entry in reference._catalog:
        cases.append({"query": entry.tool_name, "include_mutating": True, "limit": 20})
        cases.append(
            {
                "query": "find " + entry.resource_name,
                "service_hints": [entry.service_name],
                "argument_hints": {"other": True},
                "include_mutating": True,
            }
        )
    for args in cases:
        if reference._search_tools(args) != candidate._search_tools(args):
            raise AssertionError(args)
    print(f"{len(cases)} searches matched across {len(reference._catalog)} tools")


def modern(native):
    env = dict(
        PATH=os.environ["PATH"],
        MCP_RUST=str(native),
        PYTHON_DOTENV_DISABLED="1",
        APPWRITE_ENDPOINT="http://127.0.0.1:1/v1",
    )
    capabilities = {
        "extensions": {"io.modelcontextprotocol/ui": {}},
        "elicitation": {"form": {}},
    }
    meta = {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": {"name": "fixture", "version": "1"},
        "io.modelcontextprotocol/clientCapabilities": capabilities,
    }
    write = dict(
        name="appwrite_call_write_tool",
        arguments=dict(
            tool_name="users_delete",
            arguments={"user_id": "fixture"},
            confirm_write=True,
            reason="Remove test user",
        ),
    )
    cases = [
        ("tools/list", {}),
        ("resources/list", {}),
        ("resources/templates/list", {}),
        (
            "tools/call",
            dict(name="appwrite_search_tools", arguments=dict(query="list tables")),
        ),
        ("resources/read", dict(uri="appwrite://missing/resource")),
        ("tools/call", write),
        ("tools/call", {**write, "inputResponses": {"confirm": {"action": "decline"}}}),
        (
            "tools/list",
            {"_meta": {**meta, "io.modelcontextprotocol/clientCapabilities": {}}},
        ),
    ]
    responses = []
    with subprocess.Popen(
        [sys.executable, "-m", "mcp_server_appwrite"],
        env=env,
        stdin=-1,
        stdout=-1,
        text=True,
    ) as proc:
        try:
            for i, (method, params) in enumerate(cases):
                message = dict(
                    id=i, method=method, jsonrpc="2.0", params={"_meta": meta, **params}
                )
                print(json.dumps(message), file=proc.stdin, flush=True)
                if not select.select([proc.stdout], [], [], 15)[0]:
                    raise TimeoutError(method)
                responses.append(json.loads(proc.stdout.readline()))
            proc.stdin.close()
            if proc.wait(timeout=10):
                raise RuntimeError("stdio failed")
        finally:
            if proc.poll() is None:
                proc.kill()
    return responses


if __name__ == "__main__":
    expected = modern(0)
    actual = modern(1)
    assert "inputRequests" in expected[5]["result"]
    assert expected[6]["result"]["isError"]
    for i, (a, b) in enumerate(zip(expected, actual, strict=True)):
        if a != b:
            raise AssertionError((i, str(a)[:350], str(b)[:350]))
    print(f"{len(actual)} modern stdio responses matched")
    for profile in (server.API_KEY_PROFILE, server.OAUTH_PROFILE):
        catalog(profile)
