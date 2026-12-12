"""The operator tools through the real hosted server, as a directory reviewer
drives them.

Anthropic's Connectors Directory and OpenAI's app review read every tool's
``title`` and hints from ``tools/list``, then call the tools to check that the
hints match what they do. Reads and mutations therefore run through separate
public tools: ``appwrite_call_tool`` is read-only and idempotent and refuses
anything else, ``appwrite_call_write_tool`` is destructive and refuses reads.
:class:`support.Cloud` is the Appwrite API both reach with the caller's token,
so a refused call is checked to have made no Appwrite request at all.

Writes give a ``reason``, which Appwrite records on the audit log from the
``X-Appwrite-Reason`` header, and any call can act in one of a project's
environments, which Appwrite reaches through ``X-Appwrite-Environment`` next to
the project's own ID.
"""

import base64
import hashlib
import json
import socket
import threading
import unittest
from concurrent.futures import ThreadPoolExecutor
from typing import Any
from unittest import mock
from urllib.parse import unquote

import httpx
from support import (
    PNG,
    PUBLIC_URL,
    SCOPES,
    TOKEN,
    Client,
    Cloud,
    Project,
    Server,
    collector,
)
from support import message as rpc_message

from mcp_server_appwrite import docs_search

PROJECT = "6630f1a2b3c4d5e6f7a8"
STAGING = Project("internal-staging", buckets={"photos"}, name="Staging")
"""The project's ``staging`` environment, a project whose own ID is internal."""
REASON = "Notify the café's Slack: 100% of sign-ups, ticket #42"
REASON_HEADER = (
    "Notify%20the%20caf%C3%A9's%20Slack%3A%20100%25%20of%20sign-ups%2C%20ticket%20%2342"
)
"""``REASON`` as ``encodeURIComponent`` sends it."""
HINTS = ("readOnlyHint", "destructiveHint", "idempotentHint", "openWorldHint")
READ = {
    "readOnlyHint": True,
    "destructiveHint": False,
    "idempotentHint": True,
}
WRITE = {
    "readOnlyHint": False,
    "destructiveHint": True,
    "idempotentHint": False,
}
WEBHOOK = {
    "webhook_id": "e2e-tools",
    "name": "e2e tools",
    "url": "https://example.com/hook",
    "events": ["users.*.create"],
}

cloud: Cloud


def setUpModule() -> None:
    global cloud
    cloud = Cloud()
    cloud.add(Project(PROJECT, buckets={"photos"}, environments={"staging": STAGING}))
    cloud.grant(TOKEN, {PROJECT}, SCOPES | {"files.read", "project.read"})


def tearDownModule() -> None:
    cloud.close()


class DocsSearchRoute(unittest.TestCase):
    """``POST /docs/search``, which the deprecated docs MCP server calls without a
    user, and the public docs MCP server at ``/docs/mcp``. Only the OpenAI query
    embedding is stubbed; the index is the real one."""

    def setUp(self) -> None:
        patch = mock.patch.object(
            docs_search,
            "_default_embedder",
            lambda: lambda _query: [1.0] + [0.0] * 1535,
        )
        patch.start()
        self.addCleanup(patch.stop)

    def server(self) -> Server:
        return Server(
            {
                "APPWRITE_ENDPOINT": cloud.endpoint,
                "DOCS_SEARCH_MIN_SCORE": "-1",
                "OPENAI_API_KEY": "stubbed",
            }
        )

    def test_returns_a_fixed_number_of_pages_without_auth(self):
        with self.server() as server:
            found = httpx.post(
                f"{server.url}/docs/search",
                json={"query": "create a row", "limit": 10},
            )
            self.assertEqual(found.status_code, 200)
            results = found.json()["results"]
            self.assertTrue(1 <= len(results) <= 5)
            self.assertEqual(
                set(results[0]), {"path", "title", "description", "score", "content"}
            )

    def test_docs_mcp_searches_without_auth(self):
        headers = {"Accept": "application/json, text/event-stream"}

        def rpc(id: int, method: str, params: dict[str, Any]) -> dict[str, Any]:
            response = httpx.post(
                f"{server.url}/docs/mcp",
                json={"jsonrpc": "2.0", "id": id, "method": method, "params": params},
                headers=headers,
            )
            self.assertEqual(response.status_code, 200, response.text)
            return rpc_message(response)

        with self.server() as server:
            initialized = rpc(
                1,
                "initialize",
                {
                    "protocolVersion": "2025-06-18",
                    "capabilities": {},
                    "clientInfo": {"name": "e2e", "version": "1"},
                },
            )["result"]
            self.assertEqual(initialized["serverInfo"]["name"], "Appwrite Docs")
            self.assertIn("appwrite_search_docs", initialized["instructions"])
            headers["MCP-Protocol-Version"] = "2025-06-18"

            tools = rpc(2, "tools/list", {})["result"]["tools"]
            self.assertEqual([tool["name"] for tool in tools], ["appwrite_search_docs"])
            self.assertTrue(tools[0]["annotations"]["readOnlyHint"])

            found = rpc(
                3,
                "tools/call",
                {
                    "name": "appwrite_search_docs",
                    "arguments": {"query": "create a row"},
                },
            )["result"]
            self.assertFalse(found.get("isError", False))
            self.assertTrue(json.loads(found["content"][0]["text"])["results"])

            for id, invalid in enumerate(
                (
                    {"query": "x"},
                    {"query": "x" * 501},
                    {"query": ["x" * 501]},
                    {"query": "create a row", "limit": [5]},
                    {"query": "create a row", "limit": "many"},
                ),
                start=4,
            ):
                refused = rpc(
                    id,
                    "tools/call",
                    {"name": "appwrite_search_docs", "arguments": invalid},
                )["result"]
                self.assertTrue(refused["isError"], invalid)

            unknown = httpx.post(
                f"{server.url}/docs/mcp",
                json={
                    "jsonrpc": "2.0",
                    "id": 99,
                    "method": "tools/call",
                    "params": {"name": "delete_everything", "arguments": {}},
                },
                headers=headers,
            )
            error = rpc_message(unknown)["error"]
            self.assertEqual(error["code"], -32602)
            self.assertIn("appwrite_search_docs", error["message"])

            preflight = httpx.options(f"{server.url}/docs/mcp")
            self.assertEqual(preflight.status_code, 204)
            self.assertEqual(preflight.headers["access-control-allow-origin"], "*")

            # The product endpoint still requires a token.
            self.assertEqual(httpx.post(f"{server.url}/", json={}).status_code, 401)

    def test_rejects_invalid_queries_before_embedding_them(self):
        with self.server() as server:
            for invalid in (
                {"query": "x"},
                {"query": None},
                {"query": "x" * 501},
                ["create a row"],
            ):
                refused = httpx.post(f"{server.url}/docs/search", json=invalid)
                self.assertEqual(refused.status_code, 400, invalid)

            malformed = httpx.post(f"{server.url}/docs/search", content="nope")
            self.assertEqual(malformed.status_code, 400)

            oversized = httpx.post(
                f"{server.url}/docs/search", content=b"x" * (16 * 1024 + 1)
            )
            self.assertEqual(oversized.status_code, 413)


class ToolsFlow(unittest.TestCase):
    server: Server
    client: Client

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server({"APPWRITE_ENDPOINT": cloud.endpoint}).__enter__()
        cls.client = cls.server.client()

    @classmethod
    def tearDownClass(cls) -> None:
        cls.client.__exit__(None, None, None)
        cls.server.__exit__(None, None, None)

    def call(self, name: str, arguments: dict[str, Any]) -> dict[str, Any]:
        status, response = self.client.call(
            "tools/call", {"name": name, "arguments": arguments}
        )
        self.assertEqual(status, 200)
        return response["result"]

    def text(self, result: dict[str, Any]) -> str:
        return result["content"][0]["text"]

    def test_server_card_describes_the_server_without_auth(self):
        for path in ("/.well-known/mcp/server-card.json", "/server-card"):
            response = httpx.get(f"{self.server.url}{path}")
            self.assertEqual(response.status_code, 200, path)
            self.assertEqual(response.headers["access-control-allow-origin"], "*")
            card = response.json()
            self.assertEqual(card["name"], "io.github.appwrite/mcp")
            self.assertEqual(card["title"], "Appwrite")
            self.assertLessEqual(len(card["description"]), 100)
            self.assertEqual(card["icons"][0]["src"], f"{PUBLIC_URL}/favicon.svg")
            self.assertEqual(card["remotes"][0]["url"], f"{PUBLIC_URL}/")
            self.assertIn("2025-11-25", card["remotes"][0]["supportedProtocolVersions"])

    def test_every_tool_has_a_title_and_explicit_hints(self):
        _, response = self.client.call("tools/list")
        tools = {tool["name"]: tool for tool in response["result"]["tools"]}

        self.assertLessEqual(
            {
                "appwrite_get_context",
                "appwrite_search_tools",
                "appwrite_call_tool",
                "appwrite_call_write_tool",
                "appwrite_send_feedback",
            },
            set(tools),
        )
        for name, tool in tools.items():
            with self.subTest(tool=name):
                annotations = tool["annotations"]
                self.assertTrue(tool["title"])
                self.assertEqual(annotations["title"], tool["title"])
                for hint in HINTS:
                    self.assertIsInstance(annotations[hint], bool, hint)

        for name in ("appwrite_get_context", "appwrite_search_tools"):
            self.assertLessEqual(READ.items(), tools[name]["annotations"].items())
        self.assertLessEqual(
            READ.items(), tools["appwrite_call_tool"]["annotations"].items()
        )
        self.assertLessEqual(
            WRITE.items(), tools["appwrite_call_write_tool"]["annotations"].items()
        )
        # Both forward caller-built requests, so review requires them to name
        # the API they call.
        for name in ("appwrite_call_tool", "appwrite_call_write_tool"):
            self.assertIn(
                "Appwrite REST API, see https://appwrite.io/docs/references",
                tools[name]["description"],
            )
        self.assertNotIn(
            "confirm_write", tools["appwrite_call_tool"]["inputSchema"]["properties"]
        )
        self.assertIn(
            "confirm_write",
            tools["appwrite_call_write_tool"]["inputSchema"]["properties"],
        )
        # Every write says why; reads have nothing to explain.
        self.assertIn(
            "reason", tools["appwrite_call_write_tool"]["inputSchema"]["required"]
        )
        self.assertNotIn(
            "reason", tools["appwrite_call_tool"]["inputSchema"]["properties"]
        )
        for name in ("appwrite_call_tool", "appwrite_call_write_tool"):
            self.assertIn(
                "environment_id", tools[name]["inputSchema"]["properties"], name
            )

    def test_feedback_reaches_the_team_as_the_caller(self):
        # Files with Appwrite, nothing else: no reads, no destruction.
        _, response = self.client.call("tools/list")
        tool = next(
            tool
            for tool in response["result"]["tools"]
            if tool["name"] == "appwrite_send_feedback"
        )
        self.assertEqual(
            {hint: tool["annotations"][hint] for hint in HINTS},
            {
                "readOnlyHint": False,
                "destructiveHint": False,
                "idempotentHint": False,
                "openWorldHint": False,
            },
        )
        filed = len(cloud.conversations)
        report = {
            "kind": "confusing",
            "impact": "worked_around",
            "task": "Create a bucket that accepts only images",
            "description": (
                "Search listed max_file_size, but storage_create_bucket takes "
                "maximum_file_size. Key standard_"
                + "a" * 32
                + " was in the error, ask jane@example.com."
            ),
            "tool_name": "storage_create_bucket",
        }

        result = self.call("appwrite_send_feedback", report)

        self.assertFalse(result.get("isError"), result)
        self.assertIn(
            "Sent to the Appwrite team as jane@example.com", self.text(result)
        )
        conversation = cloud.conversations[filed]
        self.assertEqual(conversation["type"], "mcp")
        self.assertEqual(
            conversation["message"],
            "Search listed max_file_size, but storage_create_bucket takes "
            "maximum_file_size. Key [redacted] was in the error, ask [redacted].",
        )
        self.assertEqual(
            {
                key: conversation["attributes"][key]
                for key in ("kind", "impact", "task", "tool")
            },
            {
                "kind": "confusing",
                "impact": "worked_around",
                "task": "Create a bucket that accepts only images",
                "tool": "storage_create_bucket",
            },
        )
        self.assertTrue(conversation["attributes"]["version"])
        self.assertEqual(
            cloud.headers("POST", "/v1/growth/conversations")[-1]["authorization"],
            f"Bearer {TOKEN}",
        )

        # Every free-text field is scrubbed, the tool name included.
        self.call(
            "appwrite_send_feedback",
            {**report, "tool_name": "ask jane@example.com"},
        )
        self.assertEqual(
            cloud.conversations[filed + 1]["attributes"]["tool"], "ask [redacted]"
        )
        filed += 1
        # A key straddling the length limit is scrubbed whole, not cut first
        # into a fragment too short to recognise.
        padding = "x" * 110
        self.call(
            "appwrite_send_feedback",
            {**report, "tool_name": f"{padding} standard_{'a' * 32}"},
        )
        self.assertEqual(
            cloud.conversations[filed + 1]["attributes"]["tool"],
            f"{padding} [redacted]",
        )
        filed += 1

        # A report too thin to act on is refused before anything is filed.
        for thin in ({**report, "description": "test"}, {**report, "kind": "rant"}):
            result = self.call("appwrite_send_feedback", thin)
            self.assertTrue(result.get("isError"), thin)
        self.assertEqual(len(cloud.conversations), filed + 1)

    def test_search_names_the_call_tool_for_each_match(self):
        result = self.call(
            "appwrite_search_tools",
            {"query": "create webhook", "include_mutating": True},
        )
        text = self.text(result)

        self.assertIn(
            "tool=webhooks_create service=webhooks class=write "
            "call_tool=appwrite_call_write_tool",
            text,
        )

        result = self.call("appwrite_search_tools", {"query": "list webhooks"})
        self.assertIn(
            "tool=webhooks_list service=webhooks class=read "
            "call_tool=appwrite_call_tool context=project",
            self.text(result),
        )

        # A project tool is refused before Appwrite sees a console-level call.
        listed = cloud.calls("GET", "/v1/webhooks")
        result = self.call("appwrite_call_tool", {"tool_name": "webhooks_list"})
        self.assertTrue(result["isError"])
        self.assertIn("requires project_id", self.text(result))
        self.assertEqual(cloud.calls("GET", "/v1/webhooks"), listed)

        # A scope Appwrite refuses at the console level names the way out.
        cloud.fail("GET", "/v1/locale", 401, "general_unauthorized_scope")
        result = self.call("appwrite_call_tool", {"tool_name": "locale_get"})
        self.assertTrue(result["isError"])
        self.assertIn("retry with project_id", self.text(result))

        # A paused project says who can resume it, since no tool can.
        cloud.fail("GET", "/v1/webhooks", 403, "project_paused")
        result = self.call(
            "appwrite_call_tool",
            {"tool_name": "webhooks_list", "project_id": PROJECT},
        )
        self.assertTrue(result["isError"])
        self.assertIn(
            "ask the user to open it in the Appwrite Console", self.text(result)
        )

        # A search that finds nothing is counted, without its query.
        empty = collector().count("mcp.tool.search.empty", client_id="other")
        result = self.call("appwrite_search_tools", {"query": "zzqx qqzx"})
        self.assertFalse(result.get("isError"), result)
        self.assertIn("No Appwrite tools matched", self.text(result))
        self.assertEqual(
            collector().wait("mcp.tool.search.empty", empty + 1, client_id="other"),
            empty + 1,
        )

    def test_reads_and_writes_run_only_through_their_own_tool(self):
        wrong = collector().count(
            "mcp.tool.errors",
            error_category="wrong_call_tool",
            catalog_tool="webhooks_create",
            client_id="other",
        )
        invalid = collector().count(
            "mcp.tool.errors", error_category="input_validation"
        )
        unknown = collector().count(
            "mcp.tool.errors", error_category="input_validation", catalog_tool="unknown"
        )
        listed = cloud.calls("GET", "/v1/webhooks")
        created = cloud.calls("POST", "/v1/webhooks")

        result = self.call(
            "appwrite_call_tool",
            {"tool_name": "webhooks_list", "project_id": PROJECT},
        )
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(cloud.calls("GET", "/v1/webhooks"), listed + 1)

        # A mutation through the read-only tool never reaches Appwrite, even
        # with confirm_write, and names the tool that runs it.
        result = self.call(
            "appwrite_call_tool",
            {
                "tool_name": "webhooks_create",
                "project_id": PROJECT,
                "confirm_write": True,
                "arguments": WEBHOOK,
            },
        )
        self.assertTrue(result["isError"])
        self.assertEqual(
            self.text(result),
            "Tool webhooks_create is write. Call it through "
            "appwrite_call_write_tool with confirm_write=true.",
        )

        # So does a read through the write tool.
        result = self.call(
            "appwrite_call_write_tool",
            {"tool_name": "webhooks_list", "project_id": PROJECT},
        )
        self.assertTrue(result["isError"])
        self.assertEqual(
            self.text(result),
            "Tool webhooks_list is read. Call it through appwrite_call_tool.",
        )
        self.assertEqual(cloud.calls("GET", "/v1/webhooks"), listed + 1)

        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "webhooks_create",
                "project_id": PROJECT,
                "arguments": WEBHOOK,
            },
        )
        self.assertTrue(result["isError"])
        self.assertIn("confirm_write=true", self.text(result))
        self.assertEqual(cloud.calls("POST", "/v1/webhooks"), created)

        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "webhooks_create",
                "project_id": PROJECT,
                "confirm_write": True,
                "reason": "Hook sign-ups into the CRM",
                "arguments": WEBHOOK,
            },
        )
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(cloud.calls("POST", "/v1/webhooks"), created + 1)
        signing = cloud.documents(PROJECT)[WEBHOOK["webhook_id"]]["signatureKey"]

        # The signing key Appwrite returns stays out of the model's context:
        # only a fingerprint of it, and a note on how to see it if asked.
        self.assertNotIn(signing, json.dumps(result["content"]))
        webhook = json.loads(self.text(result))
        self.assertEqual(webhook["secret"], "[redacted]")
        self.assertEqual(
            webhook["secretFingerprint"],
            "sha256:" + hashlib.sha256(signing.encode()).hexdigest()[:12],
        )
        self.assertIn(
            "Secrets redacted from this result: secret.", result["content"][1]["text"]
        )

        # Asked for, a rotated key comes back in full.
        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "webhooks_update_secret",
                "project_id": PROJECT,
                "confirm_write": True,
                "reason": "Show the user the rotated signing key",
                "reveal_secrets": True,
                "arguments": {"webhook_id": WEBHOOK["webhook_id"]},
            },
        )
        self.assertFalse(result.get("isError"), result)
        signing = cloud.documents(PROJECT)[WEBHOOK["webhook_id"]]["signatureKey"]
        self.assertEqual(json.loads(self.text(result))["secret"], signing)
        self.assertEqual(len(result["content"]), 1)

        self.assertEqual(
            collector().wait(
                "mcp.tool.errors",
                wrong + 1,
                error_category="wrong_call_tool",
                catalog_tool="webhooks_create",
                client_id="other",
            ),
            wrong + 1,
        )

        # Mistakes in the call's own input are the model's to fix, not
        # internal errors. A tool the catalog does not have is labeled
        # unknown, so a caller cannot mint label values.
        for arguments in (
            {"tool_name": "webhooks_invent", "project_id": PROJECT},
            {"tool_name": "webhooks_list", "project_id": PROJECT, "arguments": "{"},
            {
                "tool_name": "webhooks_list",
                "project_id": PROJECT,
                "arguments": {"color": "blue"},
            },
        ):
            with self.subTest(arguments=arguments):
                result = self.call("appwrite_call_tool", arguments)
                self.assertTrue(result["isError"])
        # So is a file URL the server refuses to fetch.
        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "storage_create_file",
                "project_id": PROJECT,
                "arguments": {
                    "bucket_id": "photos",
                    "file_id": "unique()",
                    "file": {"url": "http://127.0.0.1/avatar.png"},
                },
                "confirm_write": True,
                "reason": "Upload the team avatar",
            },
        )
        self.assertTrue(result["isError"])
        self.assertIn("private, loopback", self.text(result))

        def upload(url: str) -> dict[str, Any]:
            return self.call(
                "appwrite_call_write_tool",
                {
                    "tool_name": "storage_create_file",
                    "project_id": PROJECT,
                    "arguments": {
                        "bucket_id": "photos",
                        "file_id": "unique()",
                        "file": {"url": url},
                    },
                    "confirm_write": True,
                    "reason": "Upload the team avatar",
                },
            )

        # A host that does not exist is the model's mistake too; a resolver
        # that failed for now is the server's.
        def lookup(code: int) -> Any:
            def fail(*_: Any, **__: Any) -> Any:
                raise socket.gaierror(code, "lookup failed")

            return mock.patch("socket.getaddrinfo", fail)

        with lookup(socket.EAI_NONAME):
            self.assertTrue(upload("https://avatars.example/a.png")["isError"])
        internal = collector().count("mcp.tool.errors", error_category="internal")
        with lookup(socket.EAI_AGAIN):
            self.assertTrue(upload("https://avatars.example/a.png")["isError"])
        self.assertEqual(
            collector().wait(
                "mcp.tool.errors", invalid + 5, error_category="input_validation"
            ),
            invalid + 5,
        )
        self.assertEqual(
            collector().wait(
                "mcp.tool.errors", internal + 1, error_category="internal"
            ),
            internal + 1,
        )
        self.assertEqual(
            collector().count(
                "mcp.tool.errors",
                error_category="input_validation",
                catalog_tool="unknown",
            ),
            unknown + 1,
        )

    def test_deprecated_tools_are_counted(self):
        deprecated = collector().count(
            "mcp.tool.deprecated", catalog_tool="databases_list_documents"
        )
        self.call(
            "appwrite_call_tool",
            {
                "tool_name": "databases_list_documents",
                "project_id": PROJECT,
                "arguments": {"database_id": "main", "collection_id": "posts"},
            },
        )
        self.call(
            "appwrite_call_tool",
            {"tool_name": "webhooks_list", "project_id": PROJECT},
        )
        self.assertEqual(
            collector().wait(
                "mcp.tool.deprecated",
                deprecated + 1,
                catalog_tool="databases_list_documents",
                client_id="other",
            ),
            deprecated + 1,
        )
        self.assertEqual(
            collector().count("mcp.tool.deprecated", catalog_tool="webhooks_list"), 0
        )

    def test_binary_reads_reach_the_project(self):
        # The SDK sends the project header in the call's own headers too; sent
        # twice, Appwrite reads "id, id" and finds no such project.
        result = self.call(
            "appwrite_call_tool",
            {
                "tool_name": "storage_get_file_preview",
                "project_id": PROJECT,
                "arguments": {"bucket_id": "photos", "file_id": "sunrise", "width": 64},
            },
        )
        self.assertFalse(result.get("isError"), result)
        (image,) = result["content"]
        self.assertEqual(image["type"], "image")
        self.assertEqual(image["mimeType"], "image/png")
        self.assertEqual(base64.b64decode(image["data"]), PNG)

    def test_writes_give_the_reason_appwrite_records(self):
        refused = collector().count(
            "mcp.tool.errors", error_category="write_confirmation"
        )
        created = cloud.calls("POST", "/v1/webhooks")
        write = {
            "tool_name": "webhooks_create",
            "project_id": PROJECT,
            "confirm_write": True,
            "arguments": {**WEBHOOK, "webhook_id": "e2e-reason"},
        }

        # What Appwrite would refuse never reaches it, and the model is told
        # how to fix it.
        for reason, message in (
            (None, "Re-run appwrite_call_write_tool with reason set to why"),
            ("   ", "Re-run appwrite_call_write_tool with reason set to why"),
            ("x" * 257, "at most 256 characters; it has 257"),
            ("Rotate\nthe hook", "one line of text without control characters"),
            ("Rotate \u202ethe hook", "one line of text without control characters"),
        ):
            with self.subTest(reason=reason):
                arguments = write if reason is None else {**write, "reason": reason}
                result = self.call("appwrite_call_write_tool", arguments)
                self.assertTrue(result["isError"])
                self.assertIn(message, self.text(result))
        self.assertEqual(cloud.calls("POST", "/v1/webhooks"), created)

        # Surrounding whitespace is dropped; the rest is sent percent-encoded,
        # spaces as %20, which Appwrite decodes back.
        result = self.call(
            "appwrite_call_write_tool", {**write, "reason": f"  {REASON}\n"}
        )
        self.assertFalse(result.get("isError"), result)
        sent = cloud.headers("POST", "/v1/webhooks")[-1]["x-appwrite-reason"]
        self.assertEqual(sent, REASON_HEADER)
        self.assertEqual(unquote(sent), REASON)
        # Classified like a missing confirm_write: a model mistake, not an outage.
        self.assertEqual(
            collector().wait(
                "mcp.tool.errors", refused + 5, error_category="write_confirmation"
            ),
            refused + 5,
        )

        # A read sends no reason, even when given one.
        result = self.call(
            "appwrite_call_tool",
            {"tool_name": "webhooks_list", "project_id": PROJECT, "reason": REASON},
        )
        self.assertFalse(result.get("isError"), result)
        self.assertNotIn("x-appwrite-reason", cloud.headers("GET", "/v1/webhooks")[-1])

    def test_deletes_wait_for_the_user_when_the_client_can_ask(self):
        deleted = cloud.calls("DELETE", "/v1/webhooks/e2e-approval")
        outcomes = ("offered", "accepted", "declined", "cancelled")
        answered = {
            outcome: collector().count("mcp.elicitation", outcome=outcome)
            for outcome in outcomes
        }
        delete = {
            "name": "appwrite_call_write_tool",
            "arguments": {
                "tool_name": "webhooks_delete",
                "project_id": PROJECT,
                "confirm_write": True,
                "reason": "Remove the retired CRM hook",
                "arguments": {"webhook_id": "e2e-approval"},
            },
        }
        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "webhooks_create",
                "project_id": PROJECT,
                "confirm_write": True,
                "reason": "Hook sign-ups into the CRM",
                "arguments": {**WEBHOOK, "webhook_id": "e2e-approval"},
            },
        )
        self.assertFalse(result.get("isError"), result)

        with self.server.client(capabilities={"elicitation": {"form": {}}}) as client:
            # The model's confirm_write is not enough: the user is shown the
            # call and the reason, and nothing reaches Appwrite yet.
            status, response = client.call("tools/call", delete)
            self.assertEqual(status, 200)
            asked = response["result"]
            self.assertEqual(asked["resultType"], "input_required")
            form = asked["inputRequests"]["confirm"]
            self.assertEqual(form["method"], "elicitation/create")
            self.assertEqual(form["params"]["mode"], "form")
            self.assertEqual(
                form["params"]["message"],
                "Allow webhooks_delete?\n"
                f"Project: {PROJECT}\n"
                'Arguments: {"webhook_id": "e2e-approval"}\n'
                "Reason: Remove the retired CRM hook",
            )
            self.assertEqual(
                cloud.calls("DELETE", "/v1/webhooks/e2e-approval"), deleted
            )

            # Declined or dismissed, the webhook stays and the model is told why.
            for action in ("decline", "cancel"):
                with self.subTest(action=action):
                    status, response = client.call(
                        "tools/call",
                        {**delete, "inputResponses": {"confirm": {"action": action}}},
                    )
                    result = response["result"]
                    self.assertTrue(result["isError"])
                    self.assertIn(
                        "The user did not approve this change", self.text(result)
                    )
            self.assertIn("e2e-approval", cloud.documents(PROJECT))

            # Approved, the retried call runs.
            status, response = client.call(
                "tools/call",
                {
                    **delete,
                    "inputResponses": {"confirm": {"action": "accept", "content": {}}},
                },
            )
            self.assertFalse(response["result"].get("isError"), response)
            self.assertEqual(
                cloud.calls("DELETE", "/v1/webhooks/e2e-approval"), deleted + 1
            )
            self.assertNotIn("e2e-approval", cloud.documents(PROJECT))

            # Writes that neither delete nor spend run without asking.
            status, response = client.call(
                "tools/call",
                {
                    "name": "appwrite_call_write_tool",
                    "arguments": {
                        "tool_name": "webhooks_create",
                        "project_id": PROJECT,
                        "confirm_write": True,
                        "reason": "Hook sign-ups into the CRM",
                        "arguments": {**WEBHOOK, "webhook_id": "e2e-approval"},
                    },
                },
            )
            self.assertFalse(response["result"].get("isError"), response)
            self.assertEqual(response["result"]["resultType"], "complete")

            # Writes that spend money are asked about too, and the accepted
            # retry reaches Appwrite.
            upgrade = {
                "name": "appwrite_call_write_tool",
                "arguments": {
                    "tool_name": "organizations_update_plan",
                    "organization_id": "org-e2e",
                    "confirm_write": True,
                    "reason": "Upgrade to Pro for the launch",
                    "arguments": {
                        "organization_id": "org-e2e",
                        "billing_plan": "tier-1",
                    },
                },
            }
            path = "/v1/organizations/org-e2e/plan"
            upgraded = cloud.calls("PATCH", path)
            status, response = client.call("tools/call", upgrade)
            self.assertEqual(response["result"]["resultType"], "input_required")
            self.assertTrue(
                response["result"]["inputRequests"]["confirm"]["params"][
                    "message"
                ].startswith("Allow organizations_update_plan?\nOrganization: org-e2e")
            )
            self.assertEqual(cloud.calls("PATCH", path), upgraded)
            status, response = client.call(
                "tools/call",
                {**upgrade, "inputResponses": {"confirm": {"action": "accept"}}},
            )
            self.assertEqual(response["result"]["resultType"], "complete")
            self.assertEqual(cloud.calls("PATCH", path), upgraded + 1)

            # A synthetic monitor past the plan's included amount is billed,
            # so creating one waits for approval as well.
            monitored = cloud.calls("POST", "/v1/monitors/http")
            status, response = client.call(
                "tools/call",
                {
                    "name": "appwrite_call_write_tool",
                    "arguments": {
                        "tool_name": "monitors_create_http_monitor",
                        "project_id": PROJECT,
                        "confirm_write": True,
                        "reason": "Watch the checkout API",
                        "arguments": {
                            "monitor_id": "e2e-checkout",
                            "name": "Checkout",
                            "url": "https://example.com/checkout",
                        },
                    },
                },
            )
            self.assertEqual(response["result"]["resultType"], "input_required")
            self.assertTrue(
                response["result"]["inputRequests"]["confirm"]["params"][
                    "message"
                ].startswith("Allow monitors_create_http_monitor?")
            )
            self.assertEqual(cloud.calls("POST", "/v1/monitors/http"), monitored)

            # Each rendition is an encode the project pays compute for.
            path = "/v1/videos/e2e-video/renditions"
            rendered = cloud.calls("POST", path)
            status, response = client.call(
                "tools/call",
                {
                    "name": "appwrite_call_write_tool",
                    "arguments": {
                        "tool_name": "videos_create_rendition",
                        "project_id": PROJECT,
                        "confirm_write": True,
                        "reason": "Encode the launch video for HLS",
                        "arguments": {
                            "video_id": "e2e-video",
                            "profile_id": "e2e-720p",
                            "output": "hls",
                        },
                    },
                },
            )
            self.assertEqual(response["result"]["resultType"], "input_required")
            self.assertTrue(
                response["result"]["inputRequests"]["confirm"]["params"][
                    "message"
                ].startswith("Allow videos_create_rendition?")
            )
            self.assertEqual(cloud.calls("POST", path), rendered)

        # Every form offered and every answer is counted.
        for outcome, added in zip(outcomes, (4, 2, 1, 1)):
            self.assertEqual(
                collector().wait(
                    "mcp.elicitation",
                    answered[outcome] + added,
                    outcome=outcome,
                    client_id="other",
                ),
                answered[outcome] + added,
                outcome,
            )

        # A client that cannot show a form keeps the confirm_write flow alone.
        result = self.call("appwrite_call_write_tool", delete["arguments"])
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(
            cloud.calls("DELETE", "/v1/webhooks/e2e-approval"), deleted + 2
        )

    def test_calls_act_in_a_project_environment(self):
        listed = cloud.calls("GET", "/v1/webhooks")
        result = self.call(
            "appwrite_call_tool",
            {"tool_name": "webhooks_list", "environment_id": "staging"},
        )
        self.assertTrue(result["isError"])
        self.assertIn("environment_id requires project_id", self.text(result))
        self.assertEqual(cloud.calls("GET", "/v1/webhooks"), listed)

        result = self.call(
            "appwrite_call_write_tool",
            {
                "tool_name": "webhooks_create",
                "project_id": PROJECT,
                "environment_id": "staging",
                "confirm_write": True,
                "reason": "Mirror the sign-up hook in staging",
                "arguments": {**WEBHOOK, "webhook_id": "e2e-staging"},
            },
        )
        self.assertFalse(result.get("isError"), result)
        headers = cloud.headers("POST", "/v1/webhooks")[-1]
        # The environment is reached through its project's ID, never its own.
        self.assertEqual(headers["x-appwrite-project"], PROJECT)
        self.assertEqual(headers["x-appwrite-environment"], "staging")
        self.assertIn("e2e-staging", STAGING.webhooks)
        self.assertNotIn("e2e-staging", cloud.documents(PROJECT))

        # Binary reads take their own request path.
        result = self.call(
            "appwrite_call_tool",
            {
                "tool_name": "storage_get_file_preview",
                "project_id": PROJECT,
                "environment_id": "staging",
                "arguments": {"bucket_id": "photos", "file_id": "sunrise"},
            },
        )
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(result["content"][0]["type"], "image")
        preview = cloud.headers(
            "GET", "/v1/storage/buckets/photos/files/sunrise/preview"
        )
        self.assertEqual(preview[-1]["x-appwrite-environment"], "staging")
        # Environments live in their project's region, so only the project's
        # region is ever looked up.
        self.assertEqual(
            cloud.calls("GET", "/v1/projects/(staging|internal-staging)"), 0
        )

        result = self.call(
            "appwrite_call_tool",
            {
                "tool_name": "webhooks_list",
                "project_id": PROJECT,
                "environment_id": "production",
            },
        )
        self.assertTrue(result["isError"])
        self.assertIn("project_environment_not_found", self.text(result))

        result = self.call(
            "appwrite_call_tool", {"tool_name": "webhooks_list", "project_id": PROJECT}
        )
        self.assertFalse(result.get("isError"), result)
        self.assertNotIn(
            "x-appwrite-environment", cloud.headers("GET", "/v1/webhooks")[-1]
        )

    def test_context_probes_overlap_without_crossing_environments(self):
        started = threading.Event()
        release = threading.Event()
        other_probe = threading.Event()

        def hold():
            started.set()
            release.wait(10)

        cloud.before("GET", "/v1/tablesdb", hold)
        cloud.before("GET", "/v1/users", other_probe.set)
        cloud.fail("GET", "/v1/users", status=503, times=2)
        arguments = {"project_id": PROJECT, "environment_id": "staging"}
        with ThreadPoolExecutor(max_workers=1) as pool:
            first = pool.submit(self.call, "appwrite_get_context", arguments)
            try:
                self.assertTrue(started.wait(5))
                self.assertTrue(other_probe.wait(5))
                # A concurrent context must make progress while the first
                # batch is blocked, using its own project headers.
                second = self.call("appwrite_get_context", {"project_id": PROJECT})
                self.assertFalse(second.get("isError"), second)
                self.assertFalse(first.done())
            finally:
                release.set()
        result = first.result()
        project = json.loads(self.text(result))["projects"][0]
        self.assertEqual(project["environmentId"], "staging")
        self.assertEqual(
            list(project["services"]),
            [
                "tablesdb",
                "users",
                "storage",
                "functions",
                "sites",
                "analytics",
                "messaging",
                "teams",
            ],
        )
        self.assertIn("503", project["services"]["users"]["error"])
        headers = cloud.headers("GET", "/v1/users")
        self.assertCountEqual(
            [h.get("x-appwrite-environment") for h in headers[-2:]], ["staging", None]
        )

    def test_context_lists_and_summarizes_environments(self):
        result = self.call(
            "appwrite_get_context", {"project_id": PROJECT, "include_services": False}
        )
        (project,) = json.loads(self.text(result))["projects"]
        self.assertEqual(
            project["environments"], [{"$id": "staging", "name": "Staging"}]
        )
        self.assertNotIn("environmentId", project)

        result = self.call(
            "appwrite_get_context",
            {
                "project_id": PROJECT,
                "environment_id": "staging",
                "include_services": False,
            },
        )
        (project,) = json.loads(self.text(result))["projects"]
        self.assertEqual(project["environmentId"], "staging")
        self.assertEqual(
            cloud.headers("GET", "/v1/project")[-1]["x-appwrite-environment"], "staging"
        )

        result = self.call("appwrite_get_context", {"environment_id": "staging"})
        self.assertTrue(result["isError"])
        self.assertIn("environment_id requires project_id", self.text(result))


if __name__ == "__main__":
    unittest.main()
