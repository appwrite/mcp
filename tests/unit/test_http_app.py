import argparse
import asyncio
import json
import logging
import os
import unittest
from unittest import mock

from mcp.server.auth.provider import AccessToken
from opentelemetry.sdk.metrics import MeterProvider
from opentelemetry.sdk.metrics.export import InMemoryMetricReader
from starlette.testclient import TestClient

from mcp_server_appwrite import auth, telemetry
from mcp_server_appwrite.http_app import (
    HealthzAccessLogFilter,
    MCPIdentityMiddleware,
    RequireBearer,
    _client_from_user_agent,
    _find_initialize_params,
    _find_request_meta,
    _is_modern_request,
    _send_401,
    authorization_server_metadata_endpoint,
    build_app,
    mcp_path_protected_resource_metadata_endpoint,
    oauth_authorize_proxy_endpoint,
    protected_resource_metadata_endpoint,
)


class HealthzAccessLogFilterTests(unittest.TestCase):
    def setUp(self):
        self.filter = HealthzAccessLogFilter()

    def _record(self, args):
        return logging.LogRecord(
            name="uvicorn.access",
            level=logging.INFO,
            pathname=__file__,
            lineno=1,
            msg='%s - "%s %s HTTP/%s" %d',
            args=args,
            exc_info=None,
        )

    def test_filters_healthz_access_logs(self):
        record = self._record(("127.0.0.1:12345", "GET", "/healthz", "1.1", 200))

        self.assertFalse(self.filter.filter(record))

    def test_filters_healthz_access_logs_with_query_string(self):
        record = self._record(
            ("127.0.0.1:12345", "GET", "/healthz?ready=1", "1.1", 200)
        )

        self.assertFalse(self.filter.filter(record))

    def test_keeps_non_healthz_access_logs(self):
        record = self._record(("127.0.0.1:12345", "GET", "/mcp", "1.1", 401))

        self.assertTrue(self.filter.filter(record))


class Send401Tests(unittest.TestCase):
    ENV = {
        "APPWRITE_ENDPOINT": "https://cloud.appwrite.io/v1",
        "MCP_PUBLIC_URL": "https://mcp.appwrite.io",
        "APPWRITE_PROJECT_ID": "console",
    }

    def setUp(self):
        patcher = mock.patch.dict(os.environ, self.ENV, clear=False)
        patcher.start()
        self.addCleanup(patcher.stop)
        auth._deprecated_scope_cache.clear()
        self.addCleanup(auth._deprecated_scope_cache.clear)
        auth._store_discovery(
            "console",
            {
                "issuer": "https://cloud.appwrite.io/v1/oauth2/console",
                "jwks_uri": "https://cloud.appwrite.io/v1/oauth2/console/jwks",
                "scopes_supported": [],
            },
        )
        self.addCleanup(lambda: auth._discovery_cache.pop("console", None))

    def _challenge(self, resource: str | None = None) -> str:
        messages = []

        async def send(message):
            messages.append(message)

        asyncio.run(_send_401(send, resource))
        start = messages[0]
        self.assertEqual(start["status"], 401)
        headers = dict(start["headers"])
        return headers[b"www-authenticate"].decode()

    def _empty_deprecated_scope_catalog(self):
        async def no_deprecated_scopes(_client, _kind):
            return set()

        return mock.patch.object(auth, "_load_deprecated_scopes", no_deprecated_scopes)

    def test_401_includes_scope_hint_from_discovery(self):
        # SEP-835: the challenge's `scope` parameter mirrors the advertised
        # catalog so clients know exactly what to request.
        pid = "console"
        auth._store_discovery(
            pid,
            {
                "issuer": "https://cloud.appwrite.io/v1/oauth2/console",
                "jwks_uri": "https://cloud.appwrite.io/v1/oauth2/console/jwks",
                "scopes_supported": ["openid", "all", "project:users.read"],
            },
        )
        try:
            with self._empty_deprecated_scope_catalog():
                challenge = self._challenge()
        finally:
            auth._discovery_cache.pop(pid, None)
        self.assertIn('resource_metadata="', challenge)
        self.assertIn('scope="openid all project:users.read"', challenge)

    def test_401_uses_metadata_for_requested_resource(self):
        with self._empty_deprecated_scope_catalog():
            root_challenge = self._challenge(auth.canonical_resource())
            mcp_path_challenge = self._challenge(auth.mcp_path_resource())

        self.assertIn(
            'resource_metadata="https://mcp.appwrite.io/'
            '.well-known/oauth-protected-resource"',
            root_challenge,
        )
        self.assertIn(
            'resource_metadata="https://mcp.appwrite.io/'
            '.well-known/oauth-protected-resource/mcp"',
            mcp_path_challenge,
        )

    def test_401_scope_hint_drops_tokens_outside_rfc6749_grammar(self):
        # The hint lands inside a quoted-string header value; a malicious or
        # misconfigured authorization server must not be able to inject headers
        # (CRLF) or break out of the quoted string (double quote, backslash).
        pid = "console"
        auth._store_discovery(
            pid,
            {
                "issuer": "https://cloud.appwrite.io/v1/oauth2/console",
                "jwks_uri": "https://cloud.appwrite.io/v1/oauth2/console/jwks",
                "scopes_supported": [
                    "openid",
                    'evil"',
                    "back\\slash",
                    "crlf\r\nSet-Cookie: pwned=1",
                    "tab\tseparated",
                    "spa ce",
                    "",
                    42,
                    "project:users.read",
                ],
            },
        )
        try:
            with self._empty_deprecated_scope_catalog():
                challenge = self._challenge()
        finally:
            auth._discovery_cache.pop(pid, None)
        self.assertIn('scope="openid project:users.read"', challenge)
        self.assertNotIn("Set-Cookie", challenge)
        self.assertNotIn("\r", challenge)
        self.assertNotIn("\n", challenge)
        self.assertNotIn("evil", challenge)
        self.assertNotIn("back", challenge)

    def test_401_omits_scope_hint_when_no_valid_scope_tokens_remain(self):
        pid = "console"
        auth._store_discovery(
            pid,
            {
                "issuer": "https://cloud.appwrite.io/v1/oauth2/console",
                "jwks_uri": "https://cloud.appwrite.io/v1/oauth2/console/jwks",
                "scopes_supported": ['bad"scope', "crlf\r\n"],
            },
        )
        try:
            challenge = self._challenge()
        finally:
            auth._discovery_cache.pop(pid, None)
        self.assertIn('resource_metadata="', challenge)
        self.assertNotIn("scope=", challenge)

    def test_401_omits_scope_hint_when_discovery_unavailable(self):
        # An unauthenticated 401 must never fail because discovery is down.
        with mock.patch.dict(
            os.environ,
            {
                "APPWRITE_ENDPOINT": "http://127.0.0.1:1/v1",
                "APPWRITE_PROJECT_ID": "unreachableproj",
            },
        ):
            challenge = self._challenge()
        self.assertIn('error="invalid_token"', challenge)
        self.assertIn('resource_metadata="', challenge)
        self.assertNotIn("scope=", challenge)


class RequireBearerTests(unittest.TestCase):
    def _challenge_for_path(
        self, path: str, headers: list[tuple[bytes, bytes]] | None = None
    ) -> str:
        messages = []

        async def app(scope, receive, send):  # pragma: no cover - must stay gated
            self.fail("unauthenticated request reached the MCP handler")

        async def receive():
            return {"type": "http.request", "body": b"", "more_body": False}

        async def send(message):
            messages.append(message)

        async def metadata(*, resource=None):
            return {"resource": resource, "scopes_supported": []}

        scope = {
            "type": "http",
            "method": "GET",
            "path": path,
            "headers": headers or [],
        }
        with (
            mock.patch.dict(
                os.environ, {"MCP_PUBLIC_URL": "http://localhost:8000"}, clear=False
            ),
            mock.patch(
                "mcp_server_appwrite.http_app.protected_resource_metadata", metadata
            ),
        ):
            asyncio.run(RequireBearer(app)(scope, receive, send))

        self.assertEqual(messages[0]["status"], 401)
        return dict(messages[0]["headers"])[b"www-authenticate"].decode()

    def test_rejected_token_counts_failure_for_user_agent_client(self):
        with mock.patch.object(telemetry, "record_handshake_failure") as record:
            self._challenge_for_path(
                "/",
                [
                    (b"authorization", b"Bearer expired"),
                    (b"user-agent", b"claude-code/2.1.332 (cli)"),
                ],
            )
        record.assert_called_once_with(
            reason="invalid_token", client_name="claude-code"
        )

    def test_challenge_matches_requested_endpoint(self):
        root_challenge = self._challenge_for_path("/")
        mcp_path_challenge = self._challenge_for_path("/mcp")

        self.assertIn(
            'resource_metadata="http://localhost:8000/'
            '.well-known/oauth-protected-resource"',
            root_challenge,
        )
        self.assertIn(
            'resource_metadata="http://localhost:8000/'
            '.well-known/oauth-protected-resource/mcp"',
            mcp_path_challenge,
        )


class WellKnownMetadataEndpointTests(unittest.TestCase):
    """Discovery endpoints, including the legacy shims for clients on the
    2025-03-26 MCP authorization spec (e.g. Raycast) that fetch
    ``/.well-known/oauth-authorization-server`` from the MCP origin instead of
    following ``resource_metadata`` from the 401 challenge."""

    ENV = {
        "APPWRITE_ENDPOINT": "https://cloud.appwrite.io/v1",
        "MCP_PUBLIC_URL": "https://mcp.appwrite.io",
        "APPWRITE_PROJECT_ID": "console",
        "MCP_CONSOLE_URL": "",
    }
    DISCOVERY = {
        "issuer": "https://cloud.appwrite.io/v1/oauth2/console",
        "authorization_endpoint": "https://cloud.appwrite.io/v1/oauth2/console/authorize",
        "token_endpoint": "https://cloud.appwrite.io/v1/oauth2/console/token",
        "registration_endpoint": "https://cloud.appwrite.io/v1/oauth2/console/register",
        "jwks_uri": "https://cloud.appwrite.io/v1/oauth2/console/.well-known/jwks.json",
        "scopes_supported": ["openid", "all"],
    }

    def setUp(self):
        patcher = mock.patch.dict(os.environ, self.ENV, clear=False)
        patcher.start()
        self.addCleanup(patcher.stop)
        auth._store_discovery("console", dict(self.DISCOVERY))
        self.addCleanup(lambda: auth._discovery_cache.pop("console", None))

    def _body(self, response) -> dict:
        return json.loads(response.body)

    def test_authorization_server_metadata_mirrors_discovery(self):
        response = asyncio.run(authorization_server_metadata_endpoint(mock.Mock()))
        self.assertEqual(response.status_code, 200)
        self.assertEqual(self._body(response), self.DISCOVERY)
        self.assertIn("access-control-allow-origin", response.headers)

    def test_protected_resource_metadata_names_canonical_resource(self):
        response = asyncio.run(protected_resource_metadata_endpoint(mock.Mock()))
        self.assertEqual(response.status_code, 200)
        body = self._body(response)
        self.assertEqual(body["resource"], "https://mcp.appwrite.io/")
        self.assertEqual(body["authorization_servers"], [self.DISCOVERY["issuer"]])

    def test_mcp_path_metadata_names_matching_resource(self):
        response = asyncio.run(
            mcp_path_protected_resource_metadata_endpoint(mock.Mock())
        )
        self.assertEqual(response.status_code, 200)
        body = self._body(response)
        self.assertEqual(body["resource"], "https://mcp.appwrite.io/mcp")
        self.assertEqual(body["authorization_servers"], [self.DISCOVERY["issuer"]])

    def test_app_routes_include_legacy_discovery_paths(self):
        # build_mcp_server flips the module-global upload transport to "http";
        # restore it so stdio-transport tests elsewhere keep seeing the default.
        from mcp_server_appwrite import server as server_module

        original_transport = server_module._UPLOAD_TRANSPORT
        self.addCleanup(setattr, server_module, "_UPLOAD_TRANSPORT", original_transport)
        paths = {getattr(route, "path", None) for route in build_app().routes}
        self.assertIn("/", paths)
        self.assertIn("/mcp", paths)
        self.assertIn("/.well-known/oauth-protected-resource/mcp", paths)
        self.assertIn("/.well-known/oauth-protected-resource", paths)
        self.assertIn("/.well-known/oauth-authorization-server", paths)

    def test_openai_challenge_is_public_plain_text(self):
        from mcp_server_appwrite import server as server_module

        original_transport = server_module._UPLOAD_TRANSPORT
        self.addCleanup(setattr, server_module, "_UPLOAD_TRANSPORT", original_transport)

        with TestClient(build_app()) as client:
            response = client.get(
                "/.well-known/openai-apps-challenge", follow_redirects=False
            )

        self.assertEqual(response.status_code, 200)
        self.assertEqual(
            response.content, b"Fv03Eal-vV7p7oIpvL3y2bRKrxVBJrSmscrDOdsVRuk"
        )
        media_type = response.headers["content-type"].split(";", 1)[0].strip()
        self.assertEqual(media_type, "text/plain")


class ModernHttpEntryTests(unittest.TestCase):
    """The real hosted app on the stateless 2026-07-28 HTTP entry, with the
    bearer check satisfied by a stub verifier."""

    HEADERS = {
        "Authorization": "Bearer test-token",
        "Accept": "application/json, text/event-stream",
        "Content-Type": "application/json",
        "MCP-Protocol-Version": "2026-07-28",
    }

    def setUp(self):
        from mcp_server_appwrite import server as server_module

        original_transport = server_module._UPLOAD_TRANSPORT
        self.addCleanup(setattr, server_module, "_UPLOAD_TRANSPORT", original_transport)

        async def verify_token(_verifier, token):
            return AccessToken(token=token, client_id="test-client", scopes=[])

        patcher = mock.patch.object(
            auth.AppwriteTokenVerifier, "verify_token", verify_token
        )
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_cancelled_notification_is_acknowledged_with_202(self):
        # Clients still POST notifications such as ``notifications/cancelled``
        # on this entry; they must be acknowledged, not rejected with a 400.
        body = {
            "jsonrpc": "2.0",
            "method": "notifications/cancelled",
            "params": {"requestId": 1, "reason": "user aborted"},
        }

        with TestClient(build_app()) as client:
            for path in ("/", "/mcp"):
                with self.subTest(path=path):
                    response = client.post(path, json=body, headers=self.HEADERS)
                    self.assertEqual(response.status_code, 202, response.text)
                    self.assertEqual(response.content, b"")

    def test_tool_call_does_not_run_an_internal_tools_list(self):
        # Mcp-Param-* header validation needs the called tool's input schema.
        # Without a direct lookup the SDK runs our tools/list handler for every
        # tools/call, which double-counts tools/list in telemetry.
        body = {
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "appwrite_search_tools",
                "arguments": {"query": "create row", "limit": 1},
                "_meta": {
                    "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                    "io.modelcontextprotocol/clientCapabilities": {},
                },
            },
        }
        headers = {
            **self.HEADERS,
            "Mcp-Method": "tools/call",
            "Mcp-Name": "appwrite_search_tools",
        }

        with (
            mock.patch.object(telemetry, "record_message") as record_message,
            TestClient(build_app()) as client,
        ):
            response = client.post("/", json=body, headers=headers)

        self.assertEqual(response.status_code, 200, response.text)
        self.assertNotIn('"isError":true', response.text)
        methods = [call.args[0] for call in record_message.call_args_list]
        self.assertEqual(methods, ["tools/call"])


class ConsoleOverrideTests(unittest.TestCase):
    """The MCP_CONSOLE_URL tester flag: discovery rewrites plus the local
    authorize proxy that sends login/consent to an alternative console."""

    ENV = {
        "APPWRITE_ENDPOINT": "https://cloud.appwrite.io/v1",
        "MCP_PUBLIC_URL": "https://mcp.appwrite.io",
        "APPWRITE_PROJECT_ID": "console",
        "MCP_CONSOLE_URL": "https://new.appwrite.io",
    }
    DISCOVERY = dict(WellKnownMetadataEndpointTests.DISCOVERY)

    def setUp(self):
        patcher = mock.patch.dict(os.environ, self.ENV, clear=False)
        patcher.start()
        self.addCleanup(patcher.stop)
        auth._store_discovery("console", dict(self.DISCOVERY))
        self.addCleanup(lambda: auth._discovery_cache.pop("console", None))

    def _body(self, response) -> dict:
        return json.loads(response.body)

    @staticmethod
    def _fake_httpx_client(response):
        client = mock.AsyncMock()
        client.get.return_value = response
        context = mock.AsyncMock()
        context.__aenter__.return_value = client
        return mock.Mock(return_value=context), client

    @staticmethod
    def _upstream_response(status_code, headers=None, content=b""):
        response = mock.Mock()
        response.status_code = status_code
        response.headers = headers or {}
        response.content = content
        return response

    def test_discovery_rewrites_authorize_step_only(self):
        response = asyncio.run(authorization_server_metadata_endpoint(mock.Mock()))
        body = self._body(response)
        self.assertEqual(body["issuer"], "https://mcp.appwrite.io")
        self.assertEqual(
            body["authorization_endpoint"],
            "https://mcp.appwrite.io/oauth2/authorize",
        )
        # Everything else mirrors the upstream document.
        self.assertEqual(body["token_endpoint"], self.DISCOVERY["token_endpoint"])
        self.assertEqual(body["jwks_uri"], self.DISCOVERY["jwks_uri"])

        response = asyncio.run(protected_resource_metadata_endpoint(mock.Mock()))
        self.assertEqual(
            self._body(response)["authorization_servers"],
            ["https://mcp.appwrite.io"],
        )

    def _request(self, query: str) -> mock.Mock:
        request = mock.Mock()
        request.url.query = query
        return request

    def test_authorize_proxy_rewrites_consent_redirect(self):
        upstream = self._upstream_response(
            303,
            {
                "location": "https://cloud.appwrite.io/console/oauth2/consent"
                "?client_id=abc&state=xyz"
            },
        )
        factory, client = self._fake_httpx_client(upstream)
        with mock.patch("mcp_server_appwrite.http_app.httpx.AsyncClient", factory):
            response = asyncio.run(
                oauth_authorize_proxy_endpoint(self._request("client_id=abc"))
            )
        client.get.assert_awaited_once_with(
            f"{self.DISCOVERY['authorization_endpoint']}?client_id=abc"
        )
        self.assertEqual(response.status_code, 303)
        self.assertEqual(
            response.headers["location"],
            "https://new.appwrite.io/oauth2/consent?client_id=abc&state=xyz",
        )

    def test_authorize_proxy_rewrites_queryless_consent_redirect_without_bare_qmark(
        self,
    ):
        upstream = self._upstream_response(
            303, {"location": "https://cloud.appwrite.io/console/oauth2/consent"}
        )
        factory, _client = self._fake_httpx_client(upstream)
        with mock.patch("mcp_server_appwrite.http_app.httpx.AsyncClient", factory):
            response = asyncio.run(oauth_authorize_proxy_endpoint(self._request("")))
        self.assertEqual(
            response.headers["location"], "https://new.appwrite.io/oauth2/consent"
        )

    def test_authorize_proxy_passes_through_error_redirect(self):
        upstream = self._upstream_response(
            303,
            {"location": "http://localhost:33418/callback?error=invalid_scope"},
        )
        factory, _client = self._fake_httpx_client(upstream)
        with mock.patch("mcp_server_appwrite.http_app.httpx.AsyncClient", factory):
            response = asyncio.run(
                oauth_authorize_proxy_endpoint(self._request("client_id=abc"))
            )
        self.assertEqual(response.status_code, 303)
        self.assertEqual(
            response.headers["location"],
            "http://localhost:33418/callback?error=invalid_scope",
        )

    def test_authorize_proxy_404_when_flag_unset(self):
        with mock.patch.dict(os.environ, {"MCP_CONSOLE_URL": ""}):
            response = asyncio.run(oauth_authorize_proxy_endpoint(mock.Mock()))
        self.assertEqual(response.status_code, 404)

    def test_cli_empty_value_clears_env_flag(self):
        from mcp_server_appwrite import flags

        parser = argparse.ArgumentParser()
        flags.register_cli_args(parser)

        flags.apply_cli_args(parser.parse_args([]))
        self.assertEqual(flags.value(flags.CONSOLE_URL), "https://new.appwrite.io")

        flags.apply_cli_args(parser.parse_args(["--console-url", ""]))
        self.assertIsNone(flags.value(flags.CONSOLE_URL))


class ClientFromUserAgentTests(unittest.TestCase):
    def test_product_token(self):
        self.assertEqual(
            _client_from_user_agent("claude-code/2.0.1 (darwin)"), "claude-code"
        )
        self.assertEqual(_client_from_user_agent("Cursor/1.2"), "cursor")
        # Multi-word products keep every word, so they map like clientInfo.
        self.assertEqual(
            _client_from_user_agent("Visual Studio Code/1.148.0"),
            "visual studio code",
        )
        self.assertEqual(_client_from_user_agent("Claude-User"), "claude-user")

    def test_missing_or_garbage(self):
        self.assertIsNone(_client_from_user_agent(None))
        self.assertIsNone(_client_from_user_agent(""))
        self.assertIsNone(_client_from_user_agent("!!"))


class FindInitializeParamsTests(unittest.TestCase):
    def test_single_initialize(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "clientInfo": {"name": "claude-code", "version": "2.0"},
                },
            }
        ).encode()
        params = _find_initialize_params(body)
        assert params is not None
        self.assertEqual(params["clientInfo"]["name"], "claude-code")

    def test_batch_with_initialize(self):
        body = json.dumps(
            [
                {"jsonrpc": "2.0", "method": "notifications/initialized"},
                {"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {}},
            ]
        ).encode()
        self.assertEqual(_find_initialize_params(body), {})

    def test_non_initialize_and_invalid(self):
        self.assertIsNone(
            _find_initialize_params(b'{"jsonrpc":"2.0","method":"tools/call"}')
        )
        self.assertIsNone(_find_initialize_params(b"not json"))


class FindRequestMetaTests(unittest.TestCase):
    def test_extracts_meta(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "appwrite_get_context",
                    "_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientInfo": {"name": "cursor"},
                    },
                },
            }
        ).encode()
        meta = _find_request_meta(body)
        assert meta is not None
        self.assertEqual(meta["io.modelcontextprotocol/protocolVersion"], "2026-07-28")

    def test_missing_or_invalid(self):
        self.assertIsNone(
            _find_request_meta(b'{"jsonrpc":"2.0","method":"tools/call"}')
        )
        self.assertIsNone(
            _find_request_meta(b'{"jsonrpc":"2.0","method":"tools/call","params":[]}')
        )
        self.assertIsNone(_find_request_meta(b"[{}]"))
        self.assertIsNone(_find_request_meta(b"not json"))


class IsModernRequestTests(unittest.TestCase):
    def test_modern_version(self):
        self.assertTrue(
            _is_modern_request(
                {
                    "type": "http",
                    "headers": [(b"mcp-protocol-version", b"2026-07-28")],
                }
            )
        )

    def test_handshake_and_missing(self):
        self.assertFalse(
            _is_modern_request(
                {
                    "type": "http",
                    "headers": [(b"mcp-protocol-version", b"2025-06-18")],
                }
            )
        )
        self.assertFalse(_is_modern_request({"type": "http", "headers": []}))


class MCPIdentityMiddlewareTests(unittest.TestCase):
    def setUp(self):
        self.reader = InMemoryMetricReader()
        provider = MeterProvider(metric_readers=[self.reader])
        telemetry._instruments.clear()
        telemetry._build_instruments(provider.get_meter("test"), "http", "test")
        telemetry._enabled = True
        self.seen_client: list[str] = []

    def tearDown(self):
        telemetry._enabled = False
        telemetry._instruments.clear()
        with telemetry._active_lock:
            telemetry._active_users.clear()
            telemetry._active_sessions.clear()
            telemetry._active_versions.clear()
            telemetry._seen_sessions.clear()

    def _run(
        self,
        body: bytes,
        headers: list[tuple[bytes, bytes]],
        *,
        subject: str | None = None,
    ):
        downstream_bodies: list[bytes] = []

        async def app(scope, receive, send):
            self.seen_client.append(telemetry.current_client_id())
            message = await receive()
            downstream_bodies.append(message.get("body", b""))

        scope: dict = {
            "type": "http",
            "method": "POST",
            "path": "/mcp",
            "headers": headers,
        }
        if subject is not None:
            token = mock.Mock()
            token.subject = subject
            token.claims = {"sub": subject}
            user = mock.Mock()
            user.access_token = token
            scope["user"] = user
        received = [{"type": "http.request", "body": body, "more_body": False}]

        async def receive():
            return received.pop(0)

        async def send(message):
            pass

        asyncio.run(MCPIdentityMiddleware(app)(scope, receive, send))
        return downstream_bodies

    def _points(self, metric_name: str) -> list:
        data = self.reader.get_metrics_data()
        for rm in data.resource_metrics:
            for sm in rm.scope_metrics:
                for metric in sm.metrics:
                    if metric.name == metric_name:
                        return list(metric.data.data_points)
        return []

    def test_initialize_records_handshake_and_replays_body(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "clientInfo": {"name": "claude-code", "version": "2.0"},
                },
            }
        ).encode()
        replayed = self._run(body, [(b"user-agent", b"claude-code/2.0")])
        self.assertEqual(replayed, [body])
        handshakes = self._points("mcp.handshake")
        self.assertEqual(len(handshakes), 1)
        self.assertEqual(handshakes[0].attributes.get("client_id"), "claude-code")
        self.assertEqual(handshakes[0].attributes.get("status"), "success")

    def test_unknown_client_info_falls_back_to_user_agent(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {
                    "protocolVersion": "2025-06-18",
                    "clientInfo": {"name": "acme-agent", "version": "1"},
                },
            }
        ).encode()
        self._run(body, [(b"user-agent", b"Devin-CLI/3000.15.14 (windsurf)")])
        handshakes = self._points("mcp.handshake")
        self.assertEqual(handshakes[0].attributes.get("client_id"), "devin")

    def test_tool_call_binds_identity_from_headers(self):
        body = b'{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{}}'
        self._run(
            body,
            [
                (b"user-agent", b"cursor/1.5 (linux)"),
                (b"mcp-protocol-version", b"2025-06-18"),
            ],
        )
        self.assertEqual(self.seen_client, ["cursor"])
        # No handshake counted for non-initialize requests.
        self.assertEqual(self._points("mcp.handshake"), [])

    def test_modern_request_records_handshake_from_meta(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "appwrite_get_context",
                    "arguments": {},
                    "_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientCapabilities": {},
                        "io.modelcontextprotocol/clientInfo": {
                            "name": "claude-code",
                            "version": "2.0",
                        },
                    },
                },
            }
        ).encode()
        headers = [
            (b"user-agent", b"other-agent/1.0"),
            (b"mcp-protocol-version", b"2026-07-28"),
            (b"mcp-method", b"tools/call"),
        ]
        self._run(body, headers, subject="user-a")
        handshakes = self._points("mcp.handshake")
        self.assertEqual(len(handshakes), 1)
        self.assertEqual(handshakes[0].attributes.get("client_id"), "claude-code")
        self.assertEqual(handshakes[0].attributes.get("status"), "success")
        self.assertEqual(self.seen_client, ["claude-code"])

        # Same activity window — no second handshake.
        self._run(body, headers, subject="user-a")
        handshakes = self._points("mcp.handshake")
        self.assertEqual(sum(p.value for p in handshakes), 1)

    def test_modern_request_falls_back_to_user_agent(self):
        body = json.dumps(
            {
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/list",
                "params": {
                    "_meta": {
                        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                        "io.modelcontextprotocol/clientCapabilities": {},
                    },
                },
            }
        ).encode()
        self._run(
            body,
            [
                (b"user-agent", b"cursor/1.5 (linux)"),
                (b"mcp-protocol-version", b"2026-07-28"),
                (b"mcp-method", b"tools/list"),
            ],
            subject="user-b",
        )
        handshakes = self._points("mcp.handshake")
        self.assertEqual(len(handshakes), 1)
        self.assertEqual(handshakes[0].attributes.get("client_id"), "cursor")
        self.assertEqual(self.seen_client, ["cursor"])


if __name__ == "__main__":
    unittest.main()
