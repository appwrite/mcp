"""MCP Apps through the real hosted server, as a host that renders them drives it.

The host lists tools, finds ``appwrite_show`` pointing at ``ui://appwrite/view``
and reads that resource. It then calls the tool for the model, and calls it
again (and the app-only ``appwrite_view_write``) for the view, which is how
the view pages, refreshes, follows a build and saves an edit.
:class:`support.Cloud` is the Appwrite API behind it, so every refusal is also
checked to have reached no Appwrite write at all.
"""

import base64
import datetime
import hashlib
import json
import re
import unittest
from typing import Any

from support import (
    APPS_SCOPES,
    PNG,
    SCOPES,
    TOKEN,
    Client,
    Cloud,
    Project,
    Server,
    collector,
    column,
    deployment,
    execution,
    file,
    row,
    session,
    user,
)

PROJECT = "6630f1a2b3c4d5e6f7a8"
DATABASE = "commerce"
TABLE = "orders"
FUNCTION = "checkout"
EXTENSION = "io.modelcontextprotocol/ui"
MIME_TYPE = "text/html;profile=mcp-app"
VIEW_URI = "ui://appwrite/view"
UI = {"extensions": {EXTENSION: {"mimeTypes": [MIME_TYPE]}}}
FROM_VIEW = {"io.appwrite/origin": "view"}
"""The ``_meta`` the view sends on its own calls."""
VIEWS = "mcp.apps.views"
WRITES = "mcp.apps.writes"
ROWS = 30
PAGE = 25
LOG_LINES = 250
EXECUTIONS = 30
BUCKET = "photos"
PHOTOS = 30
USERS = 27
PROPERTY = "docs"
SECRETS = (
    "argon2",
    "c2FsdA",
    "theme",
    "target",
    "provider-access-token",
    "provider-refresh-token",
    "session-secret",
)
"""Values of the user and session fields the view must never carry."""
# How open-runtimes colors a build log line.
ANSI_LINE = (
    "\x1b[90m[13:23:45] \x1b[31m[\x1b[0mopen-runtimes\x1b[31m] "
    "\x1b[32mBuild finished. \x1b[0m"
)

cloud: Cloud


def setUpModule() -> None:
    global cloud
    cloud = Cloud()
    project = cloud.add(
        Project(
            PROJECT,
            tables={(DATABASE, TABLE)},
            functions={FUNCTION},
            buckets={BUCKET},
        )
    )
    project.columns[(DATABASE, TABLE)] = [
        column("customer", "string"),
        column("total", "double"),
        column("status", "string"),
        column("paid", "boolean"),
    ]
    project.rows[(DATABASE, TABLE)] = [
        row(
            f"ord_{index:03d}",
            DATABASE,
            TABLE,
            index,
            customer=f"Customer {index}",
            total=index * 1.5,
            status="paid",
            paid=True,
        )
        for index in range(1, ROWS + 1)
    ]
    project.deployments[FUNCTION] = [
        deployment("dep_old", FUNCTION, "ready", "done"),
        deployment(
            "dep_new",
            FUNCTION,
            "building",
            "\n".join(f"line {index}" for index in range(1, LOG_LINES))
            + f"\n{ANSI_LINE}",
            providerBranch="main",
            providerCommitHash="a91c3e0f00",
        ),
    ]
    project.executions[FUNCTION] = [
        execution(
            f"exe_{index:03d}",
            FUNCTION,
            "failed" if index % 10 == 0 else "completed",
            requestPath=f"/orders/{index}",
            responseStatusCode=500 if index % 10 == 0 else 200,
        )
        for index in range(1, EXECUTIONS)
    ] + [
        execution(
            "exe_running",
            FUNCTION,
            "processing",
            requestMethod="POST",
            requestPath="/charge",
            requestHeaders=[{"name": "content-type", "value": "application/json"}],
            logs="\n".join(f"step {index}" for index in range(1, LOG_LINES + 1)),
            errors="card_declined\n    at charge (index.js:14:11)",
        )
    ]
    project.files[BUCKET] = [
        file(
            f"img_{index:03d}", BUCKET, f"photo-{index}.jpg", "image/jpeg", 2048 * index
        )
        for index in range(1, PHOTOS)
    ] + [file("invoice", BUCKET, "invoice.pdf", "application/pdf", 40_000)]
    project.users = [
        user(
            f"usr_{index:03d}",
            f"Member {index}",
            f"member{index}@example.com",
            labels=["beta"] if index % 2 else [],
        )
        for index in range(1, USERS - 1)
    ] + [
        user("grace", "Grace Hopper", "grace@navy.example", emailVerification=True),
        user("ada", "Ada Lovelace", "ada@engine.example", mfa=True, labels=["vip"]),
    ]
    project.sessions["ada"] = [
        session(f"ses_{index}", "ada", ip=f"203.0.113.{index}")
        for index in range(1, 13)
    ]
    project.environments["staging"] = Project(
        "internal-staging", users=[user("lin", "Lin Tester", "lin@staging.example")]
    )
    today = datetime.datetime.now(datetime.UTC).replace(
        hour=0, minute=0, second=0, microsecond=0
    )

    def day(back: int) -> str:
        return (today - datetime.timedelta(days=back)).isoformat()

    project.usage = {
        # The day ten days back is outside a 7d range.
        "network.requests": {day(0): 120, day(2): 30, day(10): 999},
        "network.inbound": {day(0): 2_000, day(2): 500},
        "network.outbound": {day(0): 1_500_000},
        "executions": {day(1): 4},
        "executions.compute": {day(1): 9_500},
        "users": {day(3): 40, day(0): 42},
        "files.storage": {day(0): 3_200_000},
        "functions": {day(0): 3},
    }
    now = datetime.datetime.now(datetime.UTC)

    def hit(back: datetime.timedelta, name: str, **values: Any) -> dict[str, Any]:
        return {
            "time": (now - back).isoformat(),
            "name": name,
            "trafficType": "human",
            "botName": "",
            "botCategory": "",
            "channel": "direct",
            **values,
        }

    hour = datetime.timedelta(hours=1)
    project.analytics = {
        PROPERTY: {
            "$id": PROPERTY,
            "name": "Docs",
            "domain": "docs.example.dev",
            "type": "web",
            "enabled": True,
            "$createdAt": day(20),
            "firstAccessedAt": day(20),
        },
        "blog": {
            "$id": "blog",
            "name": "Blog",
            "domain": "blog.example.dev",
            "type": "web",
            "enabled": True,
            "$createdAt": day(5),
            "firstAccessedAt": day(5),
        },
        "landing": {
            "$id": "landing",
            "name": "Landing",
            "domain": "launch.example.dev",
            "type": "web",
            "enabled": True,
            "$createdAt": day(0),
            "firstAccessedAt": "",
        },
    }
    search = {"visitor": "v1", "session": "s1", "channel": "search"}
    gpt = {
        "visitor": "v3",
        "session": "s3",
        "trafficType": "bot",
        "botName": "GPTBot",
        "botCategory": "ai crawler",
    }
    project.hits = {
        PROPERTY: [
            # The previous week: one visitor.
            hit(
                datetime.timedelta(days=8),
                "pageview",
                visitor="v0",
                session="s0",
                page="/",
            ),
            hit(3 * hour, "pageview", page="/docs", **gpt),
            hit(3 * hour, "pageview", page="/docs/auth", **gpt),
            hit(2 * hour, "pageview", page="/", **search),
            hit(2 * hour, "pageview", page="/pricing", **search),
            hit(2 * hour, "cta_click", page="/", props={"button": "hero"}, **search),
            hit(2 * hour, "cta_click", page="/", props={"button": "nav"}, **search),
            hit(
                2 * hour,
                "signup",
                page="/pricing",
                userId="u1",
                props={"plan": "pro"},
                **search,
            ),
            # A bounce.
            hit(hour, "pageview", visitor="v2", session="s2", page="/"),
        ]
    }
    # Pageviews, but no custom event yet.
    project.hits["blog"] = [
        hit(hour, "pageview", visitor="b1", session="b1", page="/hello")
    ]
    cloud.grant(TOKEN, {PROJECT}, SCOPES | APPS_SCOPES)


def tearDownModule() -> None:
    cloud.close()


def tools(client: Client) -> dict[str, Any]:
    _, response = client.call("tools/list")
    return {tool["name"]: tool for tool in response["result"]["tools"]}


class AppsFlow(unittest.TestCase):
    server: Server
    host: Client

    @classmethod
    def setUpClass(cls) -> None:
        cls.server = Server({"APPWRITE_ENDPOINT": cloud.endpoint}).__enter__()
        cls.host = cls.server.client(capabilities=UI)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.host.__exit__(None, None, None)
        cls.server.__exit__(None, None, None)

    def call(
        self,
        name: str,
        arguments: dict[str, Any],
        meta: dict[str, Any] | None = None,
    ) -> dict[str, Any]:
        params: dict[str, Any] = {"name": name, "arguments": arguments}
        if meta is not None:
            params["_meta"] = meta
        status, response = self.host.call("tools/call", params)
        self.assertEqual(status, 200, response)
        return response["result"]

    def show_table(self, **arguments: Any) -> dict[str, Any]:
        result = self.call(
            "appwrite_show",
            {
                "view": "table",
                "project_id": PROJECT,
                "database_id": DATABASE,
                "table_id": TABLE,
                **arguments,
            },
        )
        self.assertFalse(result.get("isError"), result)
        return result

    def test_host_discovers_the_view(self):
        _, response = self.host.call("server/discover")
        extensions = response["result"]["capabilities"]["extensions"]
        self.assertEqual(extensions[EXTENSION], {"mimeTypes": [MIME_TYPE]})

        listed = tools(self.host)
        show = listed["appwrite_show"]
        # Hosts cache UI resources by URI, so the URI carries the HTML's hash:
        # a release that changes the view makes hosts fetch it again.
        uri = show["_meta"]["ui"]["resourceUri"]
        self.assertRegex(uri, rf"^{re.escape(VIEW_URI)}/[0-9a-f]{{12}}$")
        self.assertEqual(
            show["_meta"]["ui"], {"resourceUri": uri, "visibility": ["model", "app"]}
        )
        self.assertEqual(show["_meta"]["ui/resourceUri"], uri)
        self.assertTrue(show["annotations"]["readOnlyHint"])
        write = listed["appwrite_view_write"]
        self.assertEqual(
            write["_meta"]["ui"], {"resourceUri": uri, "visibility": ["app"]}
        )
        self.assertTrue(write["annotations"]["destructiveHint"])
        # The operator tools are unchanged.
        self.assertLessEqual(
            {"appwrite_call_tool", "appwrite_call_write_tool"}, set(listed)
        )

        _, response = self.host.call("resources/list")
        view = next(
            each for each in response["result"]["resources"] if each["uri"] == uri
        )
        self.assertEqual(view["mimeType"], MIME_TYPE)

        _, response = self.host.call("resources/read", {"uri": uri})
        (contents,) = response["result"]["contents"]
        self.assertEqual(contents["uri"], uri)
        self.assertEqual(contents["mimeType"], MIME_TYPE)
        # No CSP domains: the host's restrictive default, no network access.
        self.assertEqual(contents["_meta"]["ui"], {"csp": {}, "prefersBorder": True})
        html = contents["text"]
        self.assertTrue(html.startswith("<!doctype html>"))
        self.assertIn('"ui/initialize"', html)
        # Appwrite data reaches the DOM as text only.
        self.assertNotIn("innerHTML", html)
        self.assertNotIn("insertAdjacentHTML", html)
        # The view tags its own calls so telemetry can tell them apart.
        self.assertIn('"io.appwrite/origin": "view"', html)
        self.assertIn("_meta: ORIGIN", html)
        digest = hashlib.sha256(html.encode("utf-8")).hexdigest()[:12]
        self.assertEqual(uri, f"{VIEW_URI}/{digest}")

        # Tool lists cached before the URI was versioned still resolve.
        _, response = self.host.call("resources/read", {"uri": VIEW_URI})
        self.assertEqual(response["result"]["contents"][0]["text"], html)

    def test_hosts_without_apps_are_not_offered_the_view(self):
        with self.server.client() as plain:
            listed = tools(plain)
            self.assertNotIn("appwrite_show", listed)
            self.assertNotIn("appwrite_view_write", listed)
            _, response = plain.call("resources/list")
            uris = {each["uri"] for each in response["result"]["resources"]}
            self.assertFalse(any(each.startswith(VIEW_URI) for each in uris))

        # A 2025-era client on the stateless transport lists tools without a
        # session, so its capabilities are unknown and the view is offered.
        with self.server.client() as legacy:
            status, response = legacy.legacy("tools/list")
            self.assertEqual(status, 200, response)
            names = {tool["name"] for tool in response["result"]["tools"]}
            self.assertIn("appwrite_show", names)

    def test_table_view_pages_through_rows(self):
        listed = cloud.calls("GET", rf"/v1/tablesdb/{DATABASE}/tables/{TABLE}/rows")
        opened = collector().count(VIEWS, view="table", origin="model")
        paged = collector().count(VIEWS, view="table", origin="view")
        result = self.show_table()
        data = result["structuredContent"]
        self.assertEqual(data["view"], "table")
        self.assertEqual(data["name"], TABLE)
        self.assertEqual(data["total"], ROWS)
        self.assertEqual(
            [each["key"] for each in data["columns"]],
            ["customer", "total", "status", "paid"],
        )
        # Newest first, one page.
        ids = [each["$id"] for each in data["rows"]]
        self.assertEqual(ids[0], f"ord_{ROWS:03d}")
        self.assertEqual(len(ids), 25)
        self.assertEqual(data["next"], ids[-1])

        text = result["content"][0]["text"]
        self.assertIn(f"Table {TABLE} ({DATABASE}/{TABLE}): {ROWS} rows", text)
        self.assertIn(f"ord_{ROWS:03d} | Customer {ROWS}", text)
        self.assertIn(f"cursor={data['next']}", text)

        second = self.show_table(cursor=data["next"])["structuredContent"]
        self.assertEqual(
            [each["$id"] for each in second["rows"]],
            [f"ord_{index:03d}" for index in range(5, 0, -1)],
        )
        self.assertIsNone(second["next"])

        # A last page that is exactly full has no next page either.
        full = self.show_table(cursor=f"ord_{PAGE + 1:03d}")["structuredContent"]
        self.assertEqual(len(full["rows"]), PAGE)
        self.assertEqual(full["rows"][-1]["$id"], "ord_001")
        self.assertIsNone(full["next"])
        self.assertEqual(
            cloud.calls("GET", rf"/v1/tablesdb/{DATABASE}/tables/{TABLE}/rows"),
            listed + 3,
        )

        # The model opened the view; the view pages itself under its own origin.
        self.call(
            "appwrite_show",
            {
                "view": "table",
                "project_id": PROJECT,
                "database_id": DATABASE,
                "table_id": TABLE,
                "cursor": "ord_002",
            },
            meta=FROM_VIEW,
        )
        self.assertEqual(
            collector().count(VIEWS, view="table", origin="view", status="success"),
            paged + 1,
        )
        self.assertGreater(
            collector().count(VIEWS, view="table", origin="model", status="success"),
            opened,
        )
        self.assertEqual(
            collector().count(VIEWS, view="table", origin="view"), paged + 1
        )

    def test_view_writes_only_its_allowlist_and_only_when_confirmed(self):
        row_path = rf"/v1/tablesdb/{DATABASE}/tables/{TABLE}/rows/ord_001"
        writes = cloud.calls("PATCH", row_path)
        action = "tables_db_update_row"
        refused = collector().count(WRITES, action=action, status="error")
        succeeded = collector().count(WRITES, action=action, status="success")
        invalid = collector().count(WRITES, action="invalid")
        update = {
            "tool_name": "tables_db_update_row",
            "project_id": PROJECT,
            "arguments": {
                "database_id": DATABASE,
                "table_id": TABLE,
                "row_id": "ord_001",
                "data": {"status": "refunded"},
            },
        }

        # Only the literal true confirms; a truthy string must not.
        for refusal in (False, "false", "true", 1):
            with self.subTest(confirm_write=refusal):
                result = self.call(
                    "appwrite_view_write", {**update, "confirm_write": refusal}
                )
                self.assertTrue(result["isError"])
                self.assertIn("confirm_write=true", result["content"][0]["text"])

        result = self.call(
            "appwrite_view_write",
            {
                **update,
                "tool_name": "tables_db_delete_row",
                "confirm_write": True,
            },
        )
        self.assertTrue(result["isError"])
        self.assertIn(
            "appwrite_view_write runs only tables_db_update_row",
            result["content"][0]["text"],
        )
        self.assertEqual(cloud.calls("DELETE", row_path), 0)
        self.assertEqual(cloud.calls("PATCH", row_path), writes)

        result = self.call("appwrite_view_write", {**update, "confirm_write": True})
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(result["structuredContent"]["status"], "refunded")
        self.assertEqual(cloud.calls("PATCH", row_path), writes + 1)
        # Every refusal and the write itself are counted by action; a tool off
        # the allowlist is never named.
        self.assertEqual(
            collector().count(WRITES, action=action, status="error"), refused + 4
        )
        self.assertEqual(
            collector().count(WRITES, action=action, status="success"), succeeded + 1
        )
        self.assertEqual(collector().count(WRITES, action="invalid"), invalid + 1)
        self.assertEqual(collector().count(WRITES, action="tables_db_delete_row"), 0)
        last = self.show_table(cursor="ord_002")["structuredContent"]["rows"]
        self.assertEqual(last[0]["$id"], "ord_001")
        self.assertEqual(last[0]["status"], "refunded")

    def test_deployment_view_follows_a_build_and_cancels_it(self):
        show = {"view": "deployment", "project_id": PROJECT, "function_id": FUNCTION}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "deployment")
        self.assertEqual(data["kind"], "function")
        self.assertEqual(data["resourceId"], FUNCTION)
        build = data["deployment"]
        self.assertEqual(build["id"], "dep_new")
        self.assertEqual(build["status"], "building")
        self.assertEqual(build["branch"], "main")
        self.assertFalse(data["done"])
        # Only the end of a long log is carried.
        self.assertEqual(len(build["logs"]), 200)
        # The view gets the colors; the model's summary gets plain text.
        self.assertEqual(build["logs"][-1], ANSI_LINE)
        self.assertTrue(build["truncated"])
        text = result["content"][0]["text"]
        self.assertIn(f"Deployment dep_new of function {FUNCTION} is building.", text)
        self.assertIn("Source: main @ a91c3e0.", text)
        self.assertTrue(
            text.endswith("[13:23:45] [open-runtimes] Build finished. "), text
        )
        self.assertNotIn("\x1b", text)

        status_path = rf"/v1/functions/{FUNCTION}/deployments/dep_new/status"
        result = self.call(
            "appwrite_view_write",
            {
                "tool_name": "functions_update_deployment_status",
                "project_id": PROJECT,
                "confirm_write": True,
                "arguments": {"function_id": FUNCTION, "deployment_id": "dep_new"},
            },
        )
        self.assertFalse(result.get("isError"), result)
        self.assertEqual(cloud.calls("PATCH", status_path), 1)

        result = self.call("appwrite_show", {**show, "deployment_id": "dep_new"})
        data = result["structuredContent"]
        self.assertEqual(data["deployment"]["status"], "canceled")
        self.assertTrue(data["done"])

    def test_executions_view_lists_filters_and_opens_one(self):
        show = {"view": "executions", "project_id": PROJECT, "function_id": FUNCTION}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "executions")
        self.assertEqual(data["name"], "Checkout")
        self.assertEqual(data["runtime"], "node-22")
        self.assertEqual(data["total"], EXECUTIONS)
        ids = [each["id"] for each in data["executions"]]
        self.assertEqual(len(ids), PAGE)
        self.assertEqual(ids[0], "exe_running")
        self.assertEqual(data["next"], ids[-1])
        self.assertIsNone(data["execution"])
        # A running execution on the page keeps the view polling.
        self.assertTrue(data["running"])
        first = data["executions"][0]
        self.assertEqual(first["method"], "POST")
        self.assertEqual(first["path"], "/charge")
        self.assertNotIn("logs", first)
        text = result["content"][0]["text"]
        self.assertIn(
            f"Function Checkout ({FUNCTION}): {EXECUTIONS} executions, "
            "showing 25 newest.",
            text,
        )
        self.assertIn("exe_running | processing | http | POST /charge", text)
        self.assertIn(f"cursor={data['next']}", text)

        second = self.call("appwrite_show", {**show, "cursor": data["next"]})
        rest = second["structuredContent"]
        self.assertEqual(len(rest["executions"]), EXECUTIONS - PAGE)
        self.assertIsNone(rest["next"])
        self.assertFalse(rest["running"])

        failed = self.call("appwrite_show", {**show, "status": "failed"})
        data = failed["structuredContent"]
        self.assertEqual(
            [each["id"] for each in data["executions"]],
            ["exe_020", "exe_010"],
        )
        self.assertEqual(data["total"], 2)
        self.assertEqual(data["executions"][0]["statusCode"], 500)
        self.assertIn("2 failed executions", failed["content"][0]["text"])

        opened = self.call("appwrite_show", {**show, "execution_id": "exe_running"})
        detail = opened["structuredContent"]["execution"]
        self.assertEqual(detail["status"], "processing")
        self.assertEqual(
            detail["requestHeaders"],
            [{"name": "content-type", "value": "application/json"}],
        )
        # Only the end of long logs is carried.
        self.assertEqual(len(detail["logs"]), 200)
        self.assertEqual(detail["logs"][-1], f"step {LOG_LINES}")
        self.assertTrue(detail["logsTruncated"])
        self.assertEqual(
            detail["errors"], ["card_declined", "    at charge (index.js:14:11)"]
        )
        text = opened["content"][0]["text"]
        self.assertIn("Execution exe_running: processing, POST /charge", text)
        self.assertIn("Errors (last lines):\ncard_declined", text)

    def test_files_view_pages_a_bucket_with_previews_for_the_view_only(self):
        show = {"view": "files", "project_id": PROJECT, "bucket_id": BUCKET}
        previews = rf"/v1/storage/buckets/{BUCKET}/files/[^/]+/preview"
        before = cloud.calls("GET", previews)
        # The model's call carries no previews.
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "files")
        self.assertEqual(data["bucket"]["name"], "Photos")
        self.assertTrue(data["bucket"]["encryption"])
        self.assertEqual(data["total"], PHOTOS)
        self.assertEqual(len(data["files"]), 24)
        self.assertEqual(data["files"][0]["id"], "invoice")
        self.assertEqual(data["next"], data["files"][-1]["id"])
        self.assertFalse(data["thumbnails"])
        self.assertTrue(all(each["thumbnail"] is None for each in data["files"]))
        self.assertEqual(cloud.calls("GET", previews), before)
        text = result["content"][0]["text"]
        self.assertIn(
            f"Bucket Photos ({BUCKET}): {PHOTOS} files, showing 24 newest.", text
        )
        self.assertIn("invoice | invoice.pdf | application/pdf | 39.1 KB", text)
        self.assertNotIn("base64", text)

        # The view asks for them: one per image on the page, none for the PDF.
        result = self.call("appwrite_show", {**show, "thumbnails": True})
        data = result["structuredContent"]
        self.assertEqual(cloud.calls("GET", previews), before + 23)
        thumbnails = {each["id"]: each["thumbnail"] for each in data["files"]}
        self.assertIsNone(thumbnails.pop("invoice"))
        self.assertEqual(
            set(thumbnails.values()),
            {"data:image/png;base64," + base64.b64encode(PNG).decode()},
        )

        rest = self.call("appwrite_show", {**show, "cursor": data["next"]})
        self.assertEqual(len(rest["structuredContent"]["files"]), PHOTOS - 24)
        self.assertIsNone(rest["structuredContent"]["next"])

        found = self.call("appwrite_show", {**show, "search": "photo-2"})
        names = [each["name"] for each in found["structuredContent"]["files"]]
        self.assertEqual(names[0], "photo-29.jpg")
        self.assertTrue(all(name.startswith("photo-2") for name in names))

        opened = self.call(
            "appwrite_show", {**show, "file_id": "img_003", "thumbnails": True}
        )
        detail = opened["structuredContent"]["file"]
        self.assertEqual(detail["name"], "photo-3.jpg")
        self.assertEqual(detail["size"], 6144)
        self.assertEqual(detail["permissions"], ['read("any")'])
        self.assertTrue(detail["preview"].startswith("data:image/png;base64,"))
        self.assertIn(
            "File img_003 (photo-3.jpg): image/jpeg, 6.0 KB",
            opened["content"][0]["text"],
        )
        # A file Appwrite cannot render opens without a preview.
        pdf = self.call(
            "appwrite_show", {**show, "file_id": "invoice", "thumbnails": True}
        )
        self.assertFalse(pdf.get("isError"), pdf)
        self.assertIsNone(pdf["structuredContent"]["file"]["preview"])

    def test_users_view_searches_opens_and_changes_a_user(self):
        show = {"view": "users", "project_id": PROJECT}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "users")
        self.assertEqual(data["total"], USERS)
        self.assertEqual(len(data["users"]), PAGE)
        self.assertEqual(data["users"][0]["id"], "ada")
        self.assertEqual(data["next"], data["users"][-1]["id"])
        self.assertIsNone(data["user"])
        ada = data["users"][0]
        self.assertEqual(ada["labels"], ["vip"])
        self.assertTrue(ada["mfa"])
        text = result["content"][0]["text"]
        self.assertIn(f"{USERS} users, showing 25 newest.", text)
        self.assertIn(
            "ada | Ada Lovelace | ada@engine.example | active, unverified", text
        )
        rest = self.call("appwrite_show", {**show, "cursor": data["next"]})
        self.assertEqual(len(rest["structuredContent"]["users"]), USERS - PAGE)
        self.assertIsNone(rest["structuredContent"]["next"])

        found = self.call("appwrite_show", {**show, "search": "navy"})
        data = found["structuredContent"]
        self.assertEqual([each["id"] for each in data["users"]], ["grace"])
        self.assertTrue(data["users"][0]["emailVerification"])
        self.assertIn("1 users matching 'navy'", found["content"][0]["text"])

        opened = self.call("appwrite_show", {**show, "user_id": "ada"})
        detail = opened["structuredContent"]["user"]
        self.assertEqual(detail["sessionsTotal"], 12)
        # The newest ten sessions, newest first.
        self.assertEqual(
            [each["ip"] for each in detail["sessions"]],
            [f"203.0.113.{index}" for index in range(12, 2, -1)],
        )
        self.assertEqual(detail["sessions"][0]["client"], "Chrome 131.0")
        self.assertEqual(detail["sessions"][0]["os"], "Mac 15.1")
        self.assertIn(
            "User ada (Ada Lovelace): active, unverified, mfa; 12 sessions",
            opened["content"][0]["text"],
        )
        # Password hashes, prefs, targets and session tokens never leave the server.
        for secret in SECRETS:
            self.assertNotIn(secret, json.dumps(opened), secret)

        block = {
            "tool_name": "users_update_status",
            "project_id": PROJECT,
            "arguments": {"user_id": "grace", "status": False},
        }
        status_path = r"/v1/users/grace/status"
        result = self.call("appwrite_view_write", {**block, "confirm_write": "true"})
        self.assertTrue(result["isError"])
        self.assertEqual(cloud.calls("PATCH", status_path), 0)
        for tool_name, arguments in (
            ("users_delete", {"user_id": "grace"}),
            ("users_update_password", {"user_id": "grace", "password": "x" * 12}),
        ):
            with self.subTest(tool_name=tool_name):
                result = self.call(
                    "appwrite_view_write",
                    {
                        **block,
                        "tool_name": tool_name,
                        "arguments": arguments,
                        "confirm_write": True,
                    },
                )
                self.assertTrue(result["isError"])
                self.assertIn(
                    "appwrite_view_write runs only", result["content"][0]["text"]
                )
        self.assertEqual(cloud.calls("DELETE", r"/v1/users/grace"), 0)

        result = self.call("appwrite_view_write", {**block, "confirm_write": True})
        self.assertFalse(result.get("isError"), result)
        self.assertFalse(result["structuredContent"]["status"])
        for secret in SECRETS:
            self.assertNotIn(secret, json.dumps(result), secret)
        self.assertEqual(cloud.calls("PATCH", status_path), 1)

        result = self.call(
            "appwrite_view_write",
            {
                "tool_name": "users_update_labels",
                "project_id": PROJECT,
                "confirm_write": True,
                "arguments": {"user_id": "grace", "labels": ["admin", "navy"]},
            },
        )
        self.assertEqual(result["structuredContent"]["labels"], ["admin", "navy"])
        result = self.call(
            "appwrite_view_write",
            {
                "tool_name": "users_update_email_verification",
                "project_id": PROJECT,
                "confirm_write": True,
                "arguments": {"user_id": "grace", "email_verification": False},
            },
        )
        self.assertFalse(result["structuredContent"]["emailVerification"])

        grace = self.call("appwrite_show", {**show, "search": "navy"})
        row = grace["structuredContent"]["users"][0]
        self.assertFalse(row["status"])
        self.assertEqual(row["labels"], ["admin", "navy"])
        self.assertIn(
            "grace | Grace Hopper | grace@navy.example | blocked, unverified | admin,navy",
            grace["content"][0]["text"],
        )

    def test_views_stay_in_a_project_environment(self):
        show = {"view": "users", "project_id": PROJECT, "environment_id": "staging"}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        # The view sends it back on its own calls, as it does projectId.
        self.assertEqual(data["environmentId"], "staging")
        self.assertEqual([each["id"] for each in data["users"]], ["lin"])
        headers = cloud.headers("GET", "/v1/users")[-1]
        self.assertEqual(headers["x-appwrite-project"], PROJECT)
        self.assertEqual(headers["x-appwrite-environment"], "staging")

        # A person confirms the view's writes, so a reason is optional there,
        # and passed on when the view gives one.
        result = self.call(
            "appwrite_view_write",
            {
                "tool_name": "users_update_status",
                "project_id": PROJECT,
                "environment_id": "staging",
                "confirm_write": True,
                "reason": "Blocked from the view",
                "arguments": {"user_id": "lin", "status": False},
            },
            FROM_VIEW,
        )
        self.assertFalse(result.get("isError"), result)
        self.assertFalse(result["structuredContent"]["status"])
        headers = cloud.headers("PATCH", r"/v1/users/lin/status")[-1]
        self.assertEqual(headers["x-appwrite-environment"], "staging")
        self.assertEqual(headers["x-appwrite-reason"], "Blocked%20from%20the%20view")

    def test_usage_view_charts_a_range(self):
        show = {"view": "usage", "project_id": PROJECT}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "usage")
        self.assertEqual(data["range"], "7d")
        self.assertEqual(data["interval"], "1d")
        self.assertEqual(len(data["times"]), 7)
        # Days without traffic are zeros, so the chart keeps its shape.
        self.assertEqual(data["series"]["requests"], [0, 0, 0, 0, 30, 0, 120])
        self.assertEqual(data["series"]["executions"], [0, 0, 0, 0, 0, 4, 0])
        self.assertEqual(
            data["totals"],
            {
                "requests": 150,
                "inbound": 2_500,
                "outbound": 1_500_000,
                "executions": 4,
                "compute": 9_500,
            },
        )
        # Gauges are the newest snapshot; a metric with none is null.
        self.assertEqual(data["resources"]["users"], 42)
        self.assertEqual(data["resources"]["filesStorage"], 3_200_000)
        self.assertIsNone(data["resources"]["sites"])
        text = result["content"][0]["text"]
        self.assertIn(f"Usage of project {PROJECT} over the last 7d", text)
        self.assertIn("Requests: 150", text)
        self.assertIn("Bandwidth: 1.5 MB (2.5 KB in, 1.5 MB out)", text)
        self.assertIn("Executions: 4 (9.5 s of compute)", text)
        self.assertIn("Now: users 42, functions 3.", text)
        self.assertIn(f"Busiest interval: {data['times'][-1]} with 120 requests.", text)

        day = self.call("appwrite_show", {**show, "range": "24h"})["structuredContent"]
        self.assertEqual(day["interval"], "1h")
        self.assertEqual(len(day["times"]), 24)
        month = self.call("appwrite_show", {**show, "range": "30d"})[
            "structuredContent"
        ]
        self.assertEqual(month["totals"]["requests"], 1_149)

        # The same points read by the model come back as a Prometheus matrix too,
        # which Claude Code charts under the result, in time order.
        read = self.call(
            "appwrite_call_tool",
            {
                "tool_name": "usage_list_events",
                "project_id": PROJECT,
                "arguments": {"metrics": ["network.requests", "executions"]},
            },
        )
        self.assertFalse(read.get("isError"), read)
        self.assertIn('"metric": "network.requests"', read["content"][0]["text"])
        series = read["structuredContent"]
        self.assertEqual(series["resultType"], "matrix")
        requests, executions = series["result"]
        self.assertEqual(requests["metric"], {"__name__": "network.requests"})
        self.assertEqual([v for _, v in requests["values"]], ["999", "30", "120"])
        times = [t for t, _ in requests["values"]]
        self.assertEqual(times, sorted(times))
        self.assertEqual(executions["values"][0][1], "4")
        # A get_usage read charts each of its point lists.
        users = self.call(
            "appwrite_call_tool",
            {"tool_name": "users_get_usage", "project_id": PROJECT},
        )
        self.assertFalse(users.get("isError"), users)
        self.assertIn('"usersTotal"', users["content"][0]["text"])
        (counted,) = users["structuredContent"]["result"]
        self.assertEqual(counted["metric"], {"__name__": "users"})
        self.assertEqual([v for _, v in counted["values"]], ["40", "42"])
        # Reads without a time series carry no structured content.
        plain = self.call(
            "appwrite_call_tool", {"tool_name": "webhooks_list", "project_id": PROJECT}
        )
        self.assertFalse(plain.get("isError"), plain)
        self.assertNotIn("structuredContent", plain)

        # A range past the plan's history is Appwrite's own refusal.
        cloud.fail("GET", r"/v1/usage/events", 402, "limit_history_exceeded")
        refused = self.call("appwrite_show", {**show, "range": "30d"})
        self.assertTrue(refused["isError"])
        self.assertIn("limit_history_exceeded", refused["content"][0]["text"])

    def test_analytics_view_shows_a_property(self):
        show = {"view": "analytics", "project_id": PROJECT, "property_id": PROPERTY}
        result = self.call("appwrite_show", show)
        self.assertFalse(result.get("isError"), result)
        data = result["structuredContent"]
        self.assertEqual(data["view"], "analytics")
        self.assertEqual(
            (data["panel"], data["range"], data["state"]), ("overview", "7d", "ready")
        )
        # The property, both totals, both series, the split and one breakdown.
        self.assertEqual(data["calls"], 7)
        self.assertEqual(data["totals"]["visitors"], 3)
        self.assertEqual(data["totals"]["pageviews"], 5)
        self.assertEqual(data["totals"]["visits"], 3)
        self.assertAlmostEqual(data["totals"]["bounceRate"], 100 / 3)
        self.assertEqual(data["change"]["visitors"], 200.0)
        self.assertEqual(data["split"]["human"]["visitors"], 2)
        self.assertEqual(data["split"]["bot"]["visitors"], 1)
        self.assertEqual(len(data["times"]), 7)
        self.assertEqual(sum(data["series"]["pageviews"]), 5)
        # Days without traffic are zeros, so the chart keeps its shape.
        self.assertEqual(data["series"]["visitors"][:5], [0, 0, 0, 0, 0])
        self.assertEqual(
            [(row["value"], row["visitors"]) for row in data["breakdown"]["rows"]],
            [("direct", 2), ("search", 1)],
        )
        text = result["content"][0]["text"]
        self.assertIn(
            "Analytics for Docs (docs, docs.example.dev) over the last 7d", text
        )
        self.assertIn("Visitors 3 (+200% vs the previous 7d)", text)
        self.assertIn("Humans 2 visitors, bots 1 (included in the totals).", text)
        self.assertIn("Channels: direct 2, search 1.", text)

        # An event filter is refused by the totals row: the view counts
        # visitors from the human/bot split and leaves visit metrics out.
        signup = self.call(
            "appwrite_show",
            {**show, "filters": [{"attribute": "eventName", "value": "signup"}]},
        )
        self.assertFalse(signup.get("isError"), signup)
        data = signup["structuredContent"]
        self.assertEqual(data["calls"], 6)
        self.assertEqual(data["totals"]["visitors"], 1)
        self.assertEqual(data["totals"]["events"], 1)
        self.assertIsNone(data["totals"]["visits"])
        self.assertIn(
            "aren't available with a page, event, user or prop filter",
            data["unavailable"][0],
        )

        # Entry pages filtered on trafficType fail on Appwrite; the view shows pages.
        human = self.call(
            "appwrite_show",
            {
                **show,
                "dimension": "entryPage",
                "filters": [{"attribute": "trafficType", "value": "human"}],
            },
        )
        self.assertFalse(human.get("isError"), human)
        self.assertEqual(human["structuredContent"]["breakdown"]["dimension"], "page")
        self.assertIn(
            "Entry pages can't be combined",
            human["structuredContent"]["unavailable"][0],
        )
        entry = self.call("appwrite_show", {**show, "dimension": "entryPage"})
        rows = entry["structuredContent"]["breakdown"]
        self.assertFalse(rows["filterable"])
        self.assertEqual(rows["rows"][0]["value"], "/")

        agents = self.call("appwrite_show", {**show, "panel": "agents", "range": "24h"})
        data = agents["structuredContent"]
        self.assertEqual(data["interval"], "1h")
        self.assertEqual(len(data["times"]), 24)
        self.assertEqual(sum(data["series"]["bots"]), 1)
        self.assertEqual(data["agents"]["rows"][0]["value"], "GPTBot")
        self.assertEqual(data["categories"]["rows"][0]["value"], "ai crawler")
        self.assertEqual(
            {row["value"] for row in data["pages"]["rows"]}, {"/docs", "/docs/auth"}
        )

        events = self.call("appwrite_show", {**show, "panel": "events"})
        data = events["structuredContent"]
        # The most frequent custom event and its first prop open by default.
        self.assertEqual((data["event"], data["prop"]), ("cta_click", "button"))
        self.assertEqual(data["totals"], {"events": 2, "visitors": 1, "users": 0})

        # An eventName filter names the event to open; other filters stay.
        signup = self.call(
            "appwrite_show",
            {
                **show,
                "panel": "events",
                "filters": [
                    {"attribute": "eventName", "value": "signup"},
                    {"attribute": "channel", "value": "search"},
                ],
            },
        )
        data = signup["structuredContent"]
        self.assertEqual((data["event"], data["prop"]), ("signup", "plan"))
        self.assertEqual(data["totals"], {"events": 1, "visitors": 1, "users": 1})
        self.assertEqual(data["values"]["rows"][0]["value"], "pro")
        self.assertEqual(
            {(each["attribute"], each["values"][0]) for each in data["filters"]},
            {("eventName", "signup"), ("channel", "search")},
        )
        self.assertIn("signup by plan: pro 1.", signup["content"][0]["text"])

        # Pageviews without a custom event are traffic, not a quiet range.
        blog = self.call(
            "appwrite_show", {**show, "property_id": "blog", "panel": "events"}
        )
        data = blog["structuredContent"]
        self.assertEqual((data["state"], data["event"]), ("ready", None))
        self.assertEqual(data["events"]["rows"][0]["value"], "pageview")

        # A property that never received an event is an install check.
        landing = self.call("appwrite_show", {**show, "property_id": "landing"})
        data = landing["structuredContent"]
        self.assertEqual((data["state"], data["calls"]), ("install", 1))
        self.assertIn(
            "No event has reached this property yet", landing["content"][0]["text"]
        )

        missing = self.call("appwrite_show", {**show, "property_id": "gone"})
        self.assertTrue(missing["isError"])
        self.assertIn("analytics_property_not_found", missing["content"][0]["text"])

    def test_bad_requests_are_tool_errors(self):
        invalid = collector().count(VIEWS, view="invalid", status="error")
        files = collector().count(VIEWS, view="files", status="error")
        cases = [
            (
                {"view": "chart"},
                "view must be one of: table, deployment, executions, files, users, usage, analytics",
            ),
            (
                {"view": "table", "project_id": PROJECT, "table_id": TABLE},
                "database_id is required for view=table.",
            ),
            (
                {"view": "deployment", "project_id": PROJECT},
                "Pass exactly one of function_id or site_id.",
            ),
            (
                {"view": "executions", "project_id": PROJECT},
                "function_id is required for view=executions.",
            ),
            (
                {
                    "view": "executions",
                    "project_id": PROJECT,
                    "function_id": FUNCTION,
                    "status": "done",
                },
                "status must be one of: waiting, processing, completed",
            ),
            (
                {"view": "files", "project_id": PROJECT},
                "bucket_id is required for view=files.",
            ),
            (
                {"view": "usage", "project_id": PROJECT, "range": "1y"},
                "range must be one of: 24h, 7d, 30d.",
            ),
            (
                {"view": "analytics", "project_id": PROJECT},
                "view=analytics needs property_id",
            ),
            (
                {
                    "view": "analytics",
                    "project_id": PROJECT,
                    "property_id": PROPERTY,
                    "range": "1y",
                },
                "range must be one of: 24h, 7d, 30d, 90d.",
            ),
            (
                {
                    "view": "analytics",
                    "project_id": PROJECT,
                    "property_id": PROPERTY,
                    "filters": [{"attribute": "entryPage", "value": "/"}],
                },
                "Can't filter on 'entryPage'",
            ),
        ]
        for arguments, error in cases:
            with self.subTest(arguments=json.dumps(arguments)):
                result = self.call("appwrite_show", arguments)
                self.assertTrue(result["isError"])
                self.assertIn(error, result["content"][0]["text"])
        # An unknown view name is not a label; a known one fails under its name.
        self.assertEqual(
            collector().count(VIEWS, view="invalid", status="error"), invalid + 1
        )
        self.assertEqual(collector().count(VIEWS, view="chart"), 0)
        self.assertEqual(
            collector().count(VIEWS, view="files", status="error"), files + 1
        )


if __name__ == "__main__":
    unittest.main()
