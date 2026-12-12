"""Exercise SDK transport parity and socket reuse directly.

The e2e Cloud fixture speaks HTTP/1.0, closes connections and does not
expose peer addresses. Use a keep-alive origin to test isolation here.
"""

import contextlib
import io
import json
import threading
import unittest
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from appwrite_console.client import Client
from appwrite_console.exception import AppwriteException
from appwrite_console.query import Query

from mcp_server_appwrite.read_client import ReadClient


class Handler(BaseHTTPRequestHandler):
    protocol_version = "HTTP/1.1"

    def log_message(self, *args):
        pass

    def do_GET(self):
        path = self.path.split("?")[0]
        code = {"/json-error": 403, "/text-error": 500, "/redirect": 307}.get(path, 200)
        data = {
            "path": self.path,
            "message": "fixture",
            "type": "fixture_error",
            "cookie": self.headers.get("cookie"),
            "bearer": self.headers.get("authorization"),
            "project": self.headers.get("x-appwrite-project"),
            "key": self.headers.get("x-appwrite-key"),
            "environment": self.headers.get("x-appwrite-environment"),
        }
        body = json.dumps(data).encode()
        self.send_response(code)
        self.send_header(
            "Content-Type",
            "text/plain" if path in {"/text-error", "/bytes"} else "application/json",
        )
        self.send_header("Content-Length", str(len(body)))
        self.send_header("Set-Cookie", "fixture=first; Path=/")
        self.send_header("X-Appwrite-Warning", "first;second")
        self.send_header("Location", "/unexpected")
        self.send_header("Connection", "close" if path == "/close" else "keep-alive")
        self.end_headers()
        self.wfile.write(body)


class Origin(ThreadingHTTPServer):
    def get_request(self):
        conn, address = super().get_request()
        self.accepts += 1
        return conn, address


class ReadClientTests(unittest.TestCase):
    def setUp(self):
        origin = Origin(("127.0.0.1", 0), Handler)
        origin.accepts = 0
        thread = threading.Thread(target=origin.serve_forever, daemon=True)
        thread.start()
        self.addCleanup(origin.server_close)
        self.addCleanup(thread.join)
        self.addCleanup(origin.shutdown)
        self.server = origin
        self.endpoint = f"http://127.0.0.1:{origin.server_port}"

    def test_connections_do_not_share_request_state(self):
        first = ReadClient().set_endpoint(self.endpoint).set_bearer("fixture")
        first.add_header("x-appwrite-environment", "test")
        second = ReadClient().set_endpoint(self.endpoint).set_key("other")
        with contextlib.redirect_stderr(io.StringIO()):
            a = first.call("get", "/data", headers={"x-appwrite-project": "one"})
            b = second.call("get", "/close", headers={"x-appwrite-project": "two"})
            self.assertEqual(self.server.accepts, 1)
            second.call("get", "/data")
            self.assertEqual(self.server.accepts, 2)
        self.assertEqual(a["bearer"], "Bearer fixture")
        self.assertEqual(a["environment"], "test")
        self.assertEqual(b["key"], "other")
        self.assertEqual(b["project"], "two")
        self.assertIsNone(b["bearer"])
        self.assertIsNone(b["environment"])
        self.assertIsNone(b["cookie"])

    def test_get_matches_generated_sdk(self):
        def observe(client, path):
            with contextlib.redirect_stderr(io.StringIO()) as warnings:
                try:
                    value = client.call(
                        "get",
                        path,
                        params={
                            "queries": [Query.limit(2)],
                            "nested": {"flag": False},
                            "name": "a / b",
                        },
                    )
                except AppwriteException as exc:
                    value = (str(exc), exc.code, exc.type, exc.response)
            return value, warnings.getvalue()

        for path in ["/data", "/json-error", "/text-error", "/redirect", "/bytes"]:
            with self.subTest(path=path):
                self.assertEqual(
                    observe(Client().set_endpoint(self.endpoint), path),
                    observe(ReadClient().set_endpoint(self.endpoint), path),
                )
