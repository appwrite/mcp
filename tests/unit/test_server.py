import asyncio
import base64
import contextlib
import http.server
import io
import ipaddress
import json
import os
import socket
import sys
import tempfile
import threading
import time
import unittest
import urllib.parse
from datetime import UTC, datetime, timedelta
from pathlib import Path
from unittest.mock import Mock, patch

import httpx
import mcp.types as types
from appwrite_console.enums.browser import Browser
from appwrite_console.exception import AppwriteException
from appwrite_console.input_file import InputFile
from appwrite_console.models.row_list import RowList

from mcp_server_appwrite import server as server_module
from mcp_server_appwrite import zero as zero_module
from mcp_server_appwrite.catalog_policy import API_KEY_PROFILE, OAUTH_PROFILE
from mcp_server_appwrite.error_classification import WriteConfirmationRequired
from mcp_server_appwrite.server import (
    _bounded_binary_client_call,
    _coerce_argument,
    _configure_uploads,
    _execute_public_tool_for_transport,
    _format_appwrite_error,
    _format_tool_result,
    _mcp_request_context,
    _normalize_endpoint,
    _prepare_arguments,
    _validate_service,
    build_client,
    build_client_for_request,
    build_instructions,
    build_introspection_client,
    build_mcp_server,
    build_operator,
    execute_registered_tool,
    load_appwrite_config,
    parse_args,
    register_services,
    resolve_region_endpoint,
    validate_services,
)
from mcp_server_appwrite.tool_manager import ToolManager


class _FakeResponse:
    def __init__(
        self,
        *,
        data=b"",
        headers=None,
        url="https://example.com/pic.png",
        status_code=200,
        reason_phrase="OK",
    ):
        self._data = data
        self.headers = headers or {}
        self.url = url
        self.status_code = status_code
        self.reason_phrase = reason_phrase
        self.iterated = False

    def raise_for_status(self):
        return None

    def iter_bytes(self):
        self.iterated = True
        for index in range(0, len(self._data), 64):
            yield self._data[index : index + 64]


class _FakeStream:
    def __init__(self, response):
        self._response = response

    def __enter__(self):
        return self._response

    def __exit__(self, *args):
        return False


class _FakeClient:
    def __init__(self, response, responses=None):
        self._responses = list(responses) if responses is not None else None
        self._response = response
        self.stream_kwargs = None
        self.requested_urls = []

    def __enter__(self):
        return self

    def __exit__(self, *args):
        return False

    def stream(self, method, url, **kwargs):
        self.requested_urls.append(url)
        self.stream_kwargs = {"method": method, "url": url, **kwargs}
        if self._responses is not None:
            if not self._responses:
                raise AssertionError(f"unexpected extra fetch: {url}")
            return _FakeStream(self._responses.pop(0))
        return _FakeStream(self._response)


class _SilentHTTPRequestHandler(http.server.BaseHTTPRequestHandler):
    def log_message(self, format, *args):
        return


def _start_local_http(do_get):
    hits = []

    class Handler(_SilentHTTPRequestHandler):
        protocol_version = "HTTP/1.0"

        def do_GET(self):
            hits.append({"path": self.path, "host": self.headers.get("Host")})
            do_get(self)

    server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
    ready = threading.Event()

    def serve():
        ready.set()
        server.serve_forever()

    thread = threading.Thread(target=serve, daemon=True)
    thread.start()
    ready.wait(timeout=1)
    return server, hits


def _write_http(handler, status, headers=None, body=b""):
    handler.send_response(status)
    for key, value in (headers or {}).items():
        handler.send_header(key, value)
    handler.send_header("Content-Length", str(len(body)))
    handler.end_headers()
    if body:
        handler.wfile.write(body)


def _public_dns(host_map, default_ip="93.184.216.34"):
    real = socket.getaddrinfo

    def wrapped(host, port, *args, **kwargs):
        if host in host_map:
            ip = host_map[host]
            return [(socket.AF_INET, socket.SOCK_STREAM, 6, "", (ip, port or 0))]
        if default_ip is not None and not _is_ip_literal(host):
            return [
                (socket.AF_INET, socket.SOCK_STREAM, 6, "", (default_ip, port or 0))
            ]
        return real(host, port, *args, **kwargs)

    return wrapped


def _is_ip_literal(host):
    try:
        ipaddress.ip_address(host)
        return True
    except ValueError:
        return False


def _remap_create_connection(ip_to_addr):
    real = socket.create_connection

    def wrapped(address, *args, **kwargs):
        host = address[0]
        if host in ip_to_addr:
            address = ip_to_addr[host]
        return real(address, *args, **kwargs)

    return wrapped


CONSOLE_SDK_0_17_TOOLS = (
    "account_create_ldap_session",
    "project_create_ldap_test",
    "project_update_ldap",
    "sites_update_analytics",
)

# Monitors and alerts are project APIs, so both catalogs register them.
CONSOLE_SDK_0_18_PROJECT_TOOLS = (
    "alerts_get",
    "alerts_list",
    "alerts_update",
    "monitors_create_dns_monitor",
    "monitors_create_http_monitor",
    "monitors_create_smtp_monitor",
    "monitors_create_tcp_monitor",
    "monitors_create_usage_monitor",
    "monitors_delete",
    "monitors_get",
    "monitors_list",
    "monitors_update_dns_monitor",
    "monitors_update_http_monitor",
    "monitors_update_smtp_monitor",
    "monitors_update_tcp_monitor",
    "monitors_update_usage_monitor",
)

# Escalations take an organization key and the organizations service is console
# only, so these stay out of the API-key catalog.
CONSOLE_SDK_0_18_CONSOLE_TOOLS = (
    "organization_create_escalation",
    "organization_delete_escalation",
    "organization_get_escalation",
    "organization_list_escalations",
    "organization_update_escalation",
    "organizations_get_alert",
    "organizations_get_monitor",
    "organizations_list_alerts",
    "organizations_list_monitors",
)

# Videos is a new service and video profiles are new project methods. Neither has
# been reviewed for project API keys yet, so both stay out of the API-key catalog.
CONSOLE_SDK_0_19_TOOLS = (
    "project_create_video_profile",
    "project_delete_video_profile",
    "project_get_video_profile",
    "project_list_video_profiles",
    "project_update_video_profile",
    "videos_create",
    "videos_create_caption",
    "videos_create_rendition",
    "videos_delete",
    "videos_delete_caption",
    "videos_delete_rendition",
    "videos_get",
    "videos_get_caption_manifest",
    "videos_get_cmaf_dash_manifest",
    "videos_get_cmaf_hls_manifest",
    "videos_get_dash_manifest",
    "videos_get_hls_manifest",
    "videos_get_rendition",
    "videos_get_thumbnail",
    "videos_get_timeline",
    "videos_list",
    "videos_list_captions",
    "videos_list_codecs",
    "videos_list_renditions",
    "videos_update",
    "videos_update_caption",
)


class ServerHelperTests(unittest.TestCase):
    def test_parse_args_defaults_to_stdio(self):
        with patch.dict(os.environ, {}, clear=True):
            args = parse_args([])

        self.assertEqual(args.transport, "stdio")
        self.assertEqual(args.host, "0.0.0.0")
        self.assertEqual(args.port, 8000)

    def test_normalize_endpoint_strips_slash_and_appends_v1(self):
        self.assertEqual(
            _normalize_endpoint("http://localhost:9501/"),
            "http://localhost:9501/v1",
        )
        self.assertEqual(
            _normalize_endpoint("https://appwrite.example.com"),
            "https://appwrite.example.com/v1",
        )
        self.assertEqual(
            _normalize_endpoint("https://appwrite.example.com/v1/"),
            "https://appwrite.example.com/v1",
        )

    def test_load_appwrite_config_normalizes_endpoint(self):
        with patch.dict(
            os.environ,
            {
                "APPWRITE_PROJECT_ID": "proj",
                "APPWRITE_API_KEY": "key",
                "APPWRITE_ENDPOINT": "http://localhost:9501",
            },
            clear=True,
        ):
            config = load_appwrite_config()

        self.assertEqual(config.endpoint, "http://localhost:9501/v1")

    def test_main_stdio_prints_clean_error_on_validation_failure(self):
        async def boom(legacy_flags):
            raise RuntimeError("bad credentials")

        args = parse_args(["--transport", "stdio"])
        with (
            patch("mcp_server_appwrite.server.parse_args", return_value=args),
            patch("mcp_server_appwrite.server.run_stdio", side_effect=boom),
            patch("sys.stderr", new_callable=io.StringIO) as stderr,
        ):
            code = server_module.main()

        self.assertEqual(code, 1)
        self.assertIn("[appwrite-mcp] ERROR: bad credentials", stderr.getvalue())

    def test_parse_args_accepts_env_transport(self):
        with patch.dict(os.environ, {"MCP_TRANSPORT": "http", "PORT": "9000"}):
            args = parse_args([])

        self.assertEqual(args.transport, "http")
        self.assertEqual(args.port, 9000)

    def test_parse_args_accepts_explicit_transport(self):
        with patch.dict(os.environ, {"MCP_TRANSPORT": "http"}):
            args = parse_args(["--transport", "stdio", "--host", "127.0.0.1"])

        self.assertEqual(args.transport, "stdio")
        self.assertEqual(args.host, "127.0.0.1")

    def test_parse_args_rejects_invalid_env_transport(self):
        with patch.dict(os.environ, {"MCP_TRANSPORT": "websocket"}):
            with self.assertRaises(SystemExit):
                parse_args([])

    def test_build_instructions_are_transport_specific(self):
        stdio = build_instructions("stdio")
        http = build_instructions("http")

        self.assertIn("APPWRITE_PROJECT_ID", stdio)
        self.assertNotIn("Appwrite console", stdio)
        self.assertIn("Appwrite console", http)
        self.assertIn("project_id", http)
        self.assertIn("Large results are stored as resources", stdio)
        self.assertIn("returns tool results inline", http)

        # Zero setup goes only to stdio without credentials, never alongside
        # the configured-project line.
        zero = build_instructions("stdio", zero=True)
        self.assertIn("appwrite_create_zero_project", zero)
        self.assertIn("claimLink", zero)
        self.assertNotIn("accessToken", zero)
        self.assertNotIn("configured in the server environment", zero)
        self.assertIn("configured in the server environment", stdio)
        self.assertNotIn("appwrite_create_zero_project", stdio)
        self.assertNotIn("appwrite_create_zero_project", http)
        self.assertNotIn(
            "appwrite_create_zero_project", build_instructions("http", zero=True)
        )

    def test_build_instructions_cover_every_database_type(self):
        for transport in ("stdio", "http"):
            instructions = build_instructions(transport)
            for product in (
                "PostgreSQL",
                "MySQL",
                "TablesDB",
                "DocumentsDB",
                "VectorsDB",
                "Firewall",
            ):
                self.assertIn(product, instructions)

        # Dedicated databases and domain registration are console-only APIs
        # that the API-key catalog does not expose.
        self.assertIn("need the hosted server", build_instructions("stdio"))
        self.assertNotIn("need the hosted server", build_instructions("http"))

    def test_build_instructions_lead_with_capabilities(self):
        for transport in ("stdio", "http"):
            instructions = build_instructions(transport)
            self.assertTrue(
                instructions.startswith("Appwrite is a cloud backend"),
                instructions,
            )

    def test_build_instructions_state_docs_search_when_enabled(self):
        for transport in ("stdio", "http"):
            enabled = build_instructions(transport, docs_enabled=True)
            disabled = build_instructions(transport, docs_enabled=False)
            self.assertIn("appwrite_search_docs", enabled)
            self.assertIn("documentation", enabled)
            self.assertNotIn("when available", enabled)
            self.assertNotIn("appwrite_search_docs", disabled)

    def test_build_mcp_server_supports_modern_subscriptions(self):
        server = build_mcp_server(Mock(), transport="http")

        self.assertIsNotNone(server.get_request_handler("subscriptions/listen"))

    def test_build_mcp_server_reports_appwrite_metadata(self):
        server = build_mcp_server(Mock(), transport="stdio")
        options = server.create_initialization_options()

        self.assertEqual(server.version, server_module.SERVER_VERSION)
        self.assertEqual(options.website_url, server_module.SERVER_WEBSITE_URL)
        self.assertEqual(
            [
                icon.model_dump(by_alias=True, exclude_none=True)
                for icon in options.icons
            ],
            [
                {
                    "src": server_module.SERVER_ICON_URL,
                    "mimeType": "image/svg+xml",
                }
            ],
        )

    def test_stdio_initialize_matches_server_metadata(self):
        captured = []

        async def capture_run(_server, _read, _write, options, *args, **kwargs):
            captured.append(options)

        @contextlib.asynccontextmanager
        async def fake_stdio_server():
            yield (Mock(), Mock())

        with (
            patch.object(server_module, "load_appwrite_config", return_value=Mock()),
            patch.object(server_module, "build_client", return_value=Mock()),
            patch.object(server_module, "register_services", return_value=Mock()),
            patch.object(server_module, "validate_services"),
            patch.object(server_module, "build_operator", return_value=Mock()),
            patch.object(server_module.Server, "run", capture_run),
            patch("mcp.server.stdio.stdio_server", fake_stdio_server),
        ):
            asyncio.run(server_module.run_stdio())

        (options,) = captured
        reference = build_mcp_server(Mock(), transport="stdio")
        self.assertEqual(options.server_name, reference.name)
        self.assertEqual(options.instructions, reference.instructions)
        self.assertEqual(options.website_url, server_module.SERVER_WEBSITE_URL)
        self.assertIsNotNone(options.icons)
        # mcp>=2.3 omits an unconfigured ``experimental`` capability; stdio must
        # not reintroduce an empty one.
        self.assertIsNone(options.capabilities.experimental)
        self.assertIsNotNone(options.capabilities.tools)

    def test_http_tool_execution_does_not_block_event_loop(self):
        class BlockingOperator:
            def execute_public_tool(self, name, arguments):
                time.sleep(0.2)
                return [types.TextContent(type="text", text="ok")]

        async def run_check():
            start = time.monotonic()
            task = asyncio.create_task(
                _execute_public_tool_for_transport(
                    BlockingOperator(), "appwrite_call_tool", {}, "http"
                )
            )

            await asyncio.sleep(0.01)

            self.assertLess(time.monotonic() - start, 0.1)
            self.assertFalse(task.done())
            result = await task
            self.assertEqual(result[0].text, "ok")

        asyncio.run(run_check())

    def test_coerce_input_file_from_path(self):
        with tempfile.NamedTemporaryFile(suffix=".txt") as handle:
            coerced = _coerce_argument("file", handle.name, InputFile)

        self.assertIsInstance(coerced, InputFile)
        self.assertEqual(coerced.source_type, "path")

    def test_coerce_input_file_from_inline_content(self):
        coerced = _coerce_argument(
            "file",
            {
                "filename": "hello.txt",
                "content": base64.b64encode(b"hello").decode("ascii"),
                "encoding": "base64",
                "mime_type": "text/plain",
            },
            InputFile,
        )

        self.assertEqual(coerced.source_type, "bytes")
        self.assertEqual(coerced.data, b"hello")
        self.assertEqual(coerced.filename, "hello.txt")

    def test_build_client_loads_dotenv_from_current_working_directory(self):
        previous_cwd = Path.cwd()
        with (
            tempfile.TemporaryDirectory() as tmpdir,
            patch.dict(os.environ, {}, clear=True),
        ):
            tmp_path = Path(tmpdir)
            (tmp_path / ".env").write_text(
                "APPWRITE_PROJECT_ID=test-project\n"
                "APPWRITE_API_KEY=test-key\n"
                "APPWRITE_ENDPOINT=https://example.test/v1\n"
            )
            os.chdir(tmp_path)
            try:
                client = build_client()
            finally:
                os.chdir(previous_cwd)

        self.assertEqual(client._endpoint, "https://example.test/v1")
        self.assertEqual(client.get_config("project"), "test-project")
        self.assertEqual(client._global_headers["x-appwrite-key"], "test-key")
        self.assert_mcp_client_headers(client)

    def assert_mcp_client_headers(self, client):
        user_agent = client._global_headers["user-agent"]

        self.assertEqual(client._global_headers["x-sdk-name"], "mcp")
        self.assertTrue(
            user_agent.startswith(f"AppwriteMCP/{server_module.SERVER_VERSION}"),
            user_agent,
        )
        self.assertNotIn("AppwritePythonSDK", user_agent)

    def test_build_introspection_client_sets_mcp_headers(self):
        client = build_introspection_client()

        self.assert_mcp_client_headers(client)

    def test_build_client_for_request_sets_mcp_headers_and_auth_context(self):
        client = build_client_for_request(
            "console",
            "test-token",
            endpoint="https://example.test/v1",
            target_project="target-project",
            organization_id="org-id",
        )

        self.assertEqual(client._endpoint, "https://example.test/v1")
        self.assertEqual(client.get_config("project"), "target-project")
        self.assertEqual(client._global_headers["authorization"], "Bearer test-token")
        self.assertEqual(client._global_headers["x-appwrite-project"], "target-project")
        self.assertEqual(client._global_headers["x-appwrite-mode"], "admin")
        self.assertEqual(client._global_headers["x-appwrite-organization"], "org-id")
        self.assert_mcp_client_headers(client)

    def test_coerce_enum_returns_raw_value_string(self):
        self.assertEqual(_coerce_argument("code", "ch", Browser), "ch")
        self.assertEqual(_coerce_argument("code", Browser.GOOGLE_CHROME, Browser), "ch")

    def test_prepare_arguments_zero_argument_tool_rejects_extra_arguments(self):
        tool_info = {
            "parameter_types": {},
            "definition": types.Tool(
                name="example_get",
                description="Get an example.",
                inputSchema={
                    "type": "object",
                    "properties": {},
                    "required": [],
                    "additionalProperties": False,
                },
            ),
        }

        self.assertEqual(_prepare_arguments(tool_info, {}), {})
        for key in ("example_id", "exampleId", "unexpected"):
            with self.subTest(key=key):
                with self.assertRaises(ValueError) as caught:
                    _prepare_arguments(tool_info, {key: "example-123"})
                self.assertEqual(
                    str(caught.exception),
                    f"Unsupported arguments for example_get: {key}. Allowed arguments: none.",
                )

    def test_prepare_arguments_accepts_camel_case_aliases(self):
        tool_info = {
            "parameter_types": {
                "database_id": str,
                "table_id": str,
                "row_security": bool,
                "file_security": bool,
                "maximum_file_size": int,
            }
        }

        prepared = _prepare_arguments(
            tool_info,
            {
                "databaseId": "main",
                "tableId": "posts",
                "rowSecurity": True,
                "fileSecurity": False,
                "maximumFileSize": 10_485_760,
            },
        )

        self.assertEqual(
            prepared,
            {
                "database_id": "main",
                "table_id": "posts",
                "row_security": True,
                "file_security": False,
                "maximum_file_size": 10_485_760,
            },
        )

    def test_prepare_arguments_accepts_appwrite_response_style_keys(self):
        tool_info = {
            "parameter_types": {
                "bucket_id": str,
                "permissions": list[str],
                "file_security": bool,
            }
        }

        prepared = _prepare_arguments(
            tool_info,
            {
                "$id": "bucket-123",
                "$permissions": ['read("any")'],
                "fileSecurity": True,
            },
        )

        self.assertEqual(
            prepared,
            {
                "bucket_id": "bucket-123",
                "permissions": ['read("any")'],
                "file_security": True,
            },
        )

    def test_prepare_arguments_rejects_conflicting_alias_values(self):
        tool_info = {
            "parameter_types": {
                "row_security": bool,
            }
        }

        with self.assertRaisesRegex(
            ValueError, "Conflicting values provided for 'row_security'"
        ):
            _prepare_arguments(
                tool_info,
                {
                    "row_security": True,
                    "rowSecurity": False,
                },
            )

    def test_prepare_arguments_rejects_unsupported_copied_response_fields(self):
        tool_info = {
            "parameter_types": {
                "bucket_id": str,
                "permissions": list[str],
            }
        }

        with self.assertRaisesRegex(
            ValueError,
            "Unsupported arguments for storage_update_bucket: maximumFileSize",
        ):
            _prepare_arguments(
                {
                    **tool_info,
                    "definition": types.Tool(
                        name="storage_update_bucket",
                        description="Update a bucket.",
                        inputSchema={
                            "type": "object",
                            "properties": {
                                "bucket_id": {"type": "string"},
                                "permissions": {
                                    "type": "array",
                                    "items": {"type": "string"},
                                },
                            },
                        },
                    ),
                },
                {
                    "bucketId": "bucket-123",
                    "maximumFileSize": 10_485_760,
                },
            )

    def test_call_tool_reports_missing_sdk_arguments_before_execution(self):
        client = build_introspection_client()
        manager = register_services(client, profile=API_KEY_PROFILE)
        server = build_mcp_server(build_operator(manager, client), transport="stdio")
        entry = server.get_request_handler("tools/call")
        self.assertIsNotNone(entry)

        class FunctionsService:
            def __init__(self, client):
                pass

            def create_variable(self, **arguments):
                return {}

        async def run_check():
            ctx = Mock()
            ctx.protocol_version = "2026-07-28"
            ctx.meta = None
            ctx.session.client_params = None
            params = types.CallToolRequestParams(
                name="appwrite_call_write_tool",
                arguments={
                    "tool_name": "functions_create_variable",
                    "confirm_write": True,
                    "reason": "Configure the greeting",
                    "arguments": {
                        "functionId": "function-id",
                        "key": "GREETING",
                        "value": "hello",
                    },
                },
            )
            result = await entry.handler(ctx, params)

            self.assertTrue(result.is_error)
            self.assertIn("functions_create_variable", result.content[0].text)
            self.assertIn("variable_id", result.content[0].text)

        with patch.dict(server_module.SERVICE_CLASSES, {"functions": FunctionsService}):
            asyncio.run(run_check())

    def test_call_tool_preserves_required_arguments_and_optional_defaults(self):
        client = build_introspection_client()
        manager = register_services(client, profile=API_KEY_PROFILE)
        server = build_mcp_server(build_operator(manager, client), transport="stdio")
        entry = server.get_request_handler("tools/call")
        self.assertIsNotNone(entry)

        class FunctionsService:
            def __init__(self, client):
                pass

            def create_variable(
                self, function_id, variable_id, key, value, secret=False
            ):
                return {
                    "$id": variable_id,
                    "resourceId": function_id,
                    "key": key,
                    "value": value,
                    "secret": secret,
                }

        async def run_check():
            ctx = Mock()
            ctx.protocol_version = "2026-07-28"
            ctx.meta = None
            ctx.session.client_params = None
            params = types.CallToolRequestParams(
                name="appwrite_call_write_tool",
                arguments={
                    "tool_name": "functions_create_variable",
                    "confirm_write": True,
                    "reason": "Configure the greeting",
                    "arguments": {
                        "functionId": "function-id",
                        "variableId": "variable-id",
                        "key": "GREETING",
                        "value": "",
                    },
                },
            )
            result = await entry.handler(ctx, params)

            self.assertFalse(result.is_error)
            variable = json.loads(result.content[0].text)
            self.assertEqual(variable["$id"], "variable-id")
            self.assertEqual(variable["resourceId"], "function-id")
            self.assertEqual(variable["key"], "GREETING")
            self.assertEqual(variable["value"], "")
            self.assertFalse(variable["secret"])

        with patch.dict(server_module.SERVICE_CLASSES, {"functions": FunctionsService}):
            asyncio.run(run_check())

    def test_format_tool_result_serializes_json(self):
        result = _format_tool_result(
            "tables_db_list_rows", {"total": 1, "rows": []}, {}
        )

        self.assertEqual(len(result), 1)
        self.assertIsInstance(result[0], types.TextContent)
        self.assertIn('"total": 1', result[0].text)

    def test_format_tool_result_returns_binary_resource(self):
        result = _format_tool_result("storage_get_file_download", b"plain-bytes", {})

        self.assertEqual(len(result), 1)
        self.assertIsInstance(result[0], types.EmbeddedResource)
        self.assertEqual(result[0].resource.mime_type, "application/octet-stream")

    def test_bounded_binary_call_returns_content_within_limit(self):
        client = build_client_for_request(
            "console",
            "secret",
            target_project="project-1",
            organization_id="organization-1",
        )
        response = _FakeResponse(data=b"plain-bytes", headers={"content-length": "11"})
        http_client = _FakeClient(response)

        with patch.object(server_module.httpx, "Client", return_value=http_client):
            result = _bounded_binary_client_call(
                client,
                "storage_get_file_download",
                "get",
                "/download",
                params={"token": "file-token"},
            )

        self.assertEqual(result, b"plain-bytes")
        request = http_client.stream_kwargs
        self.assertEqual(request["headers"]["accept-encoding"], "identity")
        self.assertEqual(request["headers"]["authorization"], "Bearer secret")
        self.assertEqual(request["headers"]["x-appwrite-project"], "project-1")
        self.assertEqual(
            request["headers"]["x-appwrite-organization"], "organization-1"
        )
        self.assertEqual(request["params"], {"token": "file-token"})

    def test_bounded_binary_call_rejects_declared_oversize_before_reading(self):
        client = build_introspection_client()
        response = _FakeResponse(data=b"unread", headers={"content-length": "11"})

        with (
            patch.object(server_module, "MAX_HOSTED_BINARY_RESPONSE_BYTES", 10),
            patch.object(
                server_module.httpx, "Client", return_value=_FakeClient(response)
            ),
        ):
            with self.assertRaises(
                server_module.HostedBinaryResponseTooLarge
            ) as raised:
                _bounded_binary_client_call(
                    client, "storage_get_file_download", "get", "/download"
                )

        error = json.loads(str(raised.exception))["error"]
        self.assertEqual(error["code"], "hosted_response_too_large")
        self.assertEqual(error["limitBytes"], 10)
        self.assertEqual(error["contentLength"], 11)

    def test_bounded_binary_call_rejects_compressed_response_before_iteration(self):
        client = build_introspection_client()
        response = _FakeResponse(
            data=b"compressed", headers={"content-encoding": "gzip"}
        )

        with patch.object(
            server_module.httpx, "Client", return_value=_FakeClient(response)
        ):
            with self.assertRaisesRegex(ValueError, "compressed binary response"):
                _bounded_binary_client_call(
                    client, "storage_get_file_download", "get", "/download"
                )

        self.assertFalse(response.iterated)

    def test_bounded_binary_call_rejects_compressed_error_before_iteration(self):
        client = build_introspection_client()
        response = _FakeResponse(
            data=b"compressed error",
            headers={"content-encoding": "gzip"},
            status_code=502,
            reason_phrase="Bad Gateway",
        )

        with patch.object(
            server_module.httpx, "Client", return_value=_FakeClient(response)
        ):
            with self.assertRaisesRegex(ValueError, "compressed binary response"):
                _bounded_binary_client_call(
                    client, "storage_get_file_download", "get", "/download"
                )

        self.assertFalse(response.iterated)

    def test_bounded_binary_call_wraps_httpx_transport_errors(self):
        client = build_introspection_client()
        failure = httpx.ConnectError("connection failed")

        with patch.object(
            server_module,
            "_perform_bounded_binary_client_call",
            side_effect=failure,
        ):
            with self.assertRaises(AppwriteException) as raised:
                _bounded_binary_client_call(
                    client, "storage_get_file_download", "get", "/download"
                )

        self.assertIs(raised.exception.__cause__, failure)

    def test_bounded_binary_call_rejects_stream_without_content_length(self):
        client = build_introspection_client()
        response = _FakeResponse(data=b"eleven-byte")

        with (
            patch.object(server_module, "MAX_HOSTED_BINARY_RESPONSE_BYTES", 10),
            patch.object(
                server_module.httpx, "Client", return_value=_FakeClient(response)
            ),
        ):
            with self.assertRaises(
                server_module.HostedBinaryResponseTooLarge
            ) as raised:
                _bounded_binary_client_call(
                    client, "storage_get_file_view", "get", "/view"
                )

        error = json.loads(str(raised.exception))["error"]
        self.assertEqual(error["code"], "hosted_response_too_large")
        self.assertGreater(error["observedBytes"], 10)

    def test_format_appwrite_error_truncates_large_html_body(self):
        exc = AppwriteException("<!DOCTYPE html>" + ("x" * 1000), 404, None)

        message = _format_appwrite_error(exc)

        self.assertIn("code=404", message)
        self.assertLess(len(message), 560)
        self.assertTrue(message.endswith("..."))

    def test_format_tool_result_keeps_nested_row_columns(self):
        row_list = RowList.with_data(
            {
                "total": 1,
                "rows": [
                    {
                        "$id": "b01",
                        "$sequence": "1",
                        "$tableId": "books",
                        "$databaseId": "library",
                        "$createdAt": "2026-01-01T00:00:00.000+00:00",
                        "$updatedAt": "2026-01-01T00:00:00.000+00:00",
                        "$permissions": [],
                        "title": "Dune",
                        "rating": 4.5,
                    }
                ],
            }
        )

        result = _format_tool_result("tables_db_list_rows", row_list, {})

        # Listing rows returned IDs with no column values until the SDK stopped
        # dropping nested payloads; pin it so a regression is loud.
        self.assertIn('"title": "Dune"', result[0].text)
        self.assertIn('"rating": 4.5', result[0].text)

    def test_format_appwrite_error_returns_the_unhydrated_payload(self):
        exc = AppwriteException(
            "Unable to parse response into Project: 1 validation error",
            response={
                "$id": "proj-1",
                "name": "New Project",
                "keys": [{"$id": "key-1", "secret": "standard_0123456789abcdef"}],
            },
        )

        message = _format_appwrite_error(exc, tool_name="projects_create")

        # The SDK now keeps the body, so the model gets the result of the write
        # rather than a hedge and a re-fetch.
        self.assertIn("it succeeded", message)
        self.assertIn("Do not retry", message)
        self.assertIn('"$id": "proj-1"', message)
        self.assertNotIn("validation error", message)
        # With no model to go by, secrets are still redacted, by field name.
        self.assertNotIn("standard_0123456789abcdef", message)
        self.assertIn('"secret": "[redacted]"', message)
        self.assertIn("Secrets redacted from this result: secret.", message)

        # Asked for, a one-time secret is not lost to a parse failure.
        revealed = _format_appwrite_error(exc, tool_name="projects_create", reveal=True)
        self.assertIn("standard_0123456789abcdef", revealed)
        self.assertNotIn("Secrets redacted", revealed)

    def test_format_appwrite_error_does_not_report_parse_failure_as_failure(self):
        exc = AppwriteException(
            "Unable to parse response into Project: 1 validation error for Project"
        )

        message = _format_appwrite_error(exc, tool_name="projects_create")

        self.assertIn("accepted the request", message)
        self.assertIn("most likely", message)
        self.assertIn("projects_create", message)
        self.assertNotIn("validation error", message)

    def test_mcp_request_context_extracts_client_metadata(self):
        ctx = Mock()
        ctx.protocol_version = "2025-06-18"
        ctx.meta = None
        ctx.session.client_params = type(
            "Params",
            (),
            {
                "client_info": type(
                    "ClientInfo",
                    (),
                    {"name": "codex", "version": "1.2.3"},
                )(),
                "protocol_version": "2025-06-18",
            },
        )()

        context = _mcp_request_context(ctx)

        self.assertEqual(
            context.tags,
            {
                "mcp.client.name": "codex",
                "mcp.client.version": "1.2.3",
                "mcp.protocol_version": "2025-06-18",
            },
        )
        self.assertEqual(
            context.context,
            {
                "client": {
                    "name": "codex",
                    "version": "1.2.3",
                    "protocol_version": "2025-06-18",
                }
            },
        )

    def test_mcp_request_context_falls_back_to_meta_client_info(self):
        from mcp.types import CLIENT_INFO_META_KEY

        ctx = Mock()
        ctx.protocol_version = "2026-07-28"
        ctx.session.client_params = None
        ctx.meta = {
            CLIENT_INFO_META_KEY: {"name": "cursor", "version": "2.0"},
        }

        context = _mcp_request_context(ctx)

        self.assertEqual(
            context.tags,
            {
                "mcp.client.name": "cursor",
                "mcp.client.version": "2.0",
                "mcp.protocol_version": "2026-07-28",
            },
        )

    def test_mcp_request_context_tolerates_missing_client_metadata(self):
        ctx = Mock()
        ctx.protocol_version = None
        ctx.meta = None
        ctx.session.client_params = None

        context = _mcp_request_context(ctx)

        self.assertEqual(context.tags, {})
        self.assertEqual(context.context, {})

    def test_call_tool_handler_returns_is_error_for_confirm_write_refusal(self):
        """v2 no longer wraps exceptions; the handler must return is_error=True."""

        class RefusingOperator:
            def has_public_tool(self, name, *, apps=False):
                return True

            def approval(self, name, arguments):
                return None

            def execute_public_tool(self, name, arguments):
                raise WriteConfirmationRequired(
                    "Tool tables_db_create is write. Re-run appwrite_call_write_tool "
                    "with confirm_write=true if you intend to mutate Appwrite state."
                )

            def get_public_tools(self, *, apps=False):
                return []

            def list_resources(self, *, apps=False):
                return []

            def list_resource_templates(self):
                return []

            def read_resource(self, uri, *, apps=False):
                raise ValueError(f"Unknown resource URI: {uri}")

        server = build_mcp_server(RefusingOperator(), transport="stdio")
        entry = server.get_request_handler("tools/call")
        self.assertIsNotNone(entry)

        async def run_check():
            ctx = Mock()
            ctx.protocol_version = "2025-11-25"
            ctx.meta = None
            ctx.session.client_params = None
            params = types.CallToolRequestParams(
                name="appwrite_call_write_tool",
                arguments={"tool_name": "tables_db_create"},
            )
            result = await entry.handler(ctx, params)
            self.assertIsInstance(result, types.CallToolResult)
            self.assertTrue(result.is_error)
            self.assertIn("confirm_write=true", result.content[0].text)

        asyncio.run(run_check())

    def test_call_tool_handler_returns_is_error_for_unknown_tool(self):
        class EmptyOperator:
            def has_public_tool(self, name, *, apps=False):
                return False

            def get_public_tools(self, *, apps=False):
                return []

            def list_resources(self, *, apps=False):
                return []

            def list_resource_templates(self):
                return []

        server = build_mcp_server(EmptyOperator(), transport="stdio")
        entry = server.get_request_handler("tools/call")

        async def run_check():
            ctx = Mock()
            ctx.protocol_version = "2025-11-25"
            ctx.meta = None
            ctx.session.client_params = None
            params = types.CallToolRequestParams(
                name="made_up_tool",
                arguments={},
            )
            result = await entry.handler(ctx, params)
            self.assertTrue(result.is_error)
            self.assertIn("Tool made_up_tool not found", result.content[0].text)

        asyncio.run(run_check())

    def test_register_services_returns_fresh_manager(self):
        manager_a = register_services(object(), profile=OAUTH_PROFILE)
        manager_b = register_services(object(), profile=OAUTH_PROFILE)

        self.assertIsNot(manager_a, manager_b)
        self.assertEqual(len(manager_a.get_all_tools()), len(manager_b.get_all_tools()))
        from mcp_server_appwrite.server import SERVICE_CLASSES

        self.assertEqual(
            {service.service_name for service in manager_a.services},
            set(SERVICE_CLASSES),
        )
        self.assertEqual(len(manager_a.services), 46)
        self.assertEqual(len(manager_a.get_all_tools()), 1193)
        # Appwrite accepts these only from a browser running the Console, so
        # the SDK leaves them out and no tool is offered for them.
        tool_names = {tool.name for tool in manager_a.get_all_tools()}
        self.assertNotIn("projects_update_status", tool_names)
        self.assertNotIn("projects_update_console_access", tool_names)

    def test_console_sdk_0_7_surface(self):
        manager = register_services(object(), profile=OAUTH_PROFILE)
        tools = manager.tools_registry

        self.assertIn("avatars_get_photo", tools)
        self.assertIn("project_update_o_auth2_hugging_face", tools)
        self.assertIn("growth_create_conversation", tools)
        self.assertIn("organization_create_project_key", tools)
        self.assertIn("tables_db_create_cutover", tools)
        self.assertIn("analytics_list_metrics", tools)
        self.assertIn("avatars_update_photo", tools)
        for tool_name in (
            *CONSOLE_SDK_0_17_TOOLS,
            *CONSOLE_SDK_0_18_PROJECT_TOOLS,
            *CONSOLE_SDK_0_18_CONSOLE_TOOLS,
            *CONSOLE_SDK_0_19_TOOLS,
        ):
            self.assertIn(tool_name, tools)
        # Every project_* method calls /project/*, which acts on the client's
        # project, so hosted calls must name the target project.
        for tool_name in CONSOLE_SDK_0_19_TOOLS:
            self.assertEqual(tools[tool_name]["context_scope"], "project")
        for removed_tool in (
            "project_get_usage",
            "projects_list_dev_keys",
            "tables_db_cutover_migration",
            "account_list_logs",
            "teams_list_logs",
            "users_list_logs",
        ):
            self.assertNotIn(removed_tool, tools)

        site_scopes = tools["sites_create"]["definition"].input_schema["properties"][
            "scopes"
        ]
        self.assertEqual(site_scopes["type"], "array")
        self.assertNotIn("dedicateddatabases.execute", site_scopes["items"]["enum"])

        for tool_name in ("usage_list_events", "usage_list_gauges"):
            metrics = tools[tool_name]["definition"].input_schema["properties"][
                "metrics"
            ]
            self.assertEqual(metrics["type"], "array")
            self.assertEqual(metrics["items"], {"type": "string"})
            self.assertNotIn("enum", metrics["items"])

        create_rate_limit = tools["waf_create_rate_limit_rule"][
            "definition"
        ].input_schema["properties"]
        self.assertEqual(create_rate_limit["strategy"]["type"], "string")
        self.assertEqual(create_rate_limit["max_bucket_size"]["type"], "number")
        update_rate_limit = tools["waf_update_rate_limit_rule"][
            "definition"
        ].input_schema["properties"]
        self.assertEqual(update_rate_limit["max_bucket_size"]["type"], "number")

        addon = tools["organizations_get_addon_price"]["definition"].input_schema[
            "properties"
        ]["addon"]
        self.assertEqual(addon["type"], "string")
        self.assertIn("backup_recovery", addon["enum"])

        runtime = tools["functions_create"]["definition"].input_schema["properties"][
            "runtime"
        ]
        self.assertIn("bun-1.4", runtime["enum"])
        build_runtime = tools["sites_create"]["definition"].input_schema["properties"][
            "build_runtime"
        ]
        self.assertIn("bun-1.4", build_runtime["enum"])

        # Console SDK 0.21 redeems tokens by their own ID instead of the account's
        for tool_name in ("account_create_session", "account_update_recovery_otp"):
            schema = tools[tool_name]["definition"].input_schema
            self.assertIn("token_id", schema["required"])
            self.assertNotIn("user_id", schema["properties"])

    def test_console_sdk_accepts_null_billing_fields(self):
        # Cloud returns null for these fields; earlier SDKs rejected the
        # responses (Sentry MCP-1G/1S/1F/1P/1N/1W).
        from appwrite_console.models.dedicated_database_restoration import (
            DedicatedDatabaseRestoration,
        )
        from appwrite_console.models.invoice import Invoice
        from appwrite_console.models.organization import Organization
        from appwrite_console.models.payment_method import PaymentMethod
        from pydantic import TypeAdapter

        cases = {
            Organization: ("paymentMethodId",),
            PaymentMethod: ("mandateId", "state", "lastError"),
            Invoice: ("clientSecret", "lastError"),
            DedicatedDatabaseRestoration: ("targetTime",),
        }
        for model, aliases in cases.items():
            fields = {
                field.alias or name: field for name, field in model.model_fields.items()
            }
            for alias in aliases:
                with self.subTest(model=model.__name__, field=alias):
                    field = fields[alias]
                    self.assertFalse(field.is_required())
                    self.assertIsNone(
                        TypeAdapter(field.annotation).validate_python(None)
                    )

    def test_advisor_tools_are_project_scoped(self):
        manager = register_services(object(), profile=OAUTH_PROFILE)
        advisor_tools = {
            name: tool
            for name, tool in manager.tools_registry.items()
            if name.startswith("advisor_")
        }

        self.assertTrue(advisor_tools)
        self.assertEqual(
            {tool["context_scope"] for tool in advisor_tools.values()}, {"project"}
        )

    def test_waf_rule_tools_take_conditions_as_a_list_of_strings(self):
        manager = register_services(object(), profile=OAUTH_PROFILE)
        tools = {tool.name: tool for tool in manager.get_all_tools()}

        for action in ("bypass", "challenge", "deny", "rate_limit", "redirect"):
            for verb in ("create", "update"):
                name = f"waf_{verb}_{action}_rule"
                with self.subTest(tool=name):
                    conditions = tools[name].input_schema["properties"]["conditions"]
                    self.assertEqual(conditions["type"], "array")
                    self.assertEqual(conditions["items"], {"type": "string"})

    def test_api_key_profile_only_advertises_server_capabilities(self):
        manager = register_services(object(), profile=API_KEY_PROFILE)
        service_names = {service.service_name for service in manager.services}
        tool_names = {tool.name for tool in manager.get_all_tools()}

        self.assertEqual(len(manager.services), 30)
        self.assertEqual(len(tool_names), 795)
        for tool_name in (*CONSOLE_SDK_0_17_TOOLS, *CONSOLE_SDK_0_18_PROJECT_TOOLS):
            self.assertIn(tool_name, tool_names)
        for tool_name in (*CONSOLE_SDK_0_18_CONSOLE_TOOLS, *CONSOLE_SDK_0_19_TOOLS):
            self.assertNotIn(tool_name, tool_names)
        self.assertIn("waf_list_rules", tool_names)
        self.assertIn("waf_create_deny_rule", tool_names)
        self.assertIn("avatars_get_photo", tool_names)
        self.assertIn("project_update_o_auth2_hugging_face", tool_names)
        self.assertIn("documents_db_list", tool_names)
        self.assertIn("vectors_db_list", tool_names)
        self.assertIn("embeddings_create_text_embeddings", tool_names)
        self.assertIn("analytics_list_metrics", tool_names)
        self.assertNotIn("domains", service_names)
        self.assertNotIn("organizations", service_names)
        self.assertNotIn("documents_db_list_operations", tool_names)
        self.assertNotIn("tables_db_create_cutover", tool_names)
        self.assertNotIn("avatars_update_photo", tool_names)
        self.assertNotIn("avatars_delete_photo", tool_names)
        self.assertNotIn("growth", service_names)
        for method in (
            "create_ephemeral_project_key",
            "create_project_key",
            "delete_project_key",
            "get_project_key",
            "list_project_keys",
            "update_project_key",
        ):
            self.assertNotIn(f"organization_{method}", tool_names)
        self.assertNotIn("affiliates", service_names)
        self.assertNotIn("account_list_invoices", tool_names)

    def test_console_sdk_internal_model_type_is_never_advertised(self):
        manager = register_services(object(), profile=OAUTH_PROFILE)
        for tool in manager.get_all_tools():
            self.assertNotIn("model_type", tool.input_schema["properties"])

    def test_validate_services_raises_with_service_name(self):
        class FailingSdkService:
            def list(self):
                raise Exception("boom")

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {
                    "service_name": "tables_db",
                    "service": FailingSdkService(),
                },
            )()
        ]

        with self.assertRaisesRegex(RuntimeError, r"tables_db: boom"):
            validate_services(manager)

    def test_validate_services_accepts_successful_probe(self):
        class SuccessfulSdkService:
            def list(self):
                return {"total": 0}

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {
                    "service_name": "tables_db",
                    "service": SuccessfulSdkService(),
                },
            )()
        ]

        validate_services(manager)

    def test_validate_services_skips_unprobed_services(self):
        class SuccessfulSdkService:
            def list(self):
                return {"total": 0}

        manager = ToolManager()
        manager.services = [
            type(
                "UnprobedService",
                (),
                {
                    "service_name": "account",
                    "service": object(),
                },
            )(),
            type(
                "StubService",
                (),
                {
                    "service_name": "users",
                    "service": SuccessfulSdkService(),
                },
            )(),
        ]

        validate_services(manager)

    def test_validate_services_falls_through_to_next_service(self):
        calls = []

        class FailingService:
            def list(self):
                calls.append("tables_db")
                raise Exception("missing databases scope")

        class SuccessfulService:
            def list(self):
                calls.append("users")
                return {"total": 0}

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {"service_name": "tables_db", "service": FailingService()},
            )(),
            type(
                "StubService",
                (),
                {"service_name": "users", "service": SuccessfulService()},
            )(),
        ]

        validate_services(manager)
        self.assertEqual(calls, ["tables_db", "users"])

    def test_validate_services_aggregates_failures_across_services(self):
        class FailingService:
            def list(self):
                raise Exception("boom")

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {"service_name": "tables_db", "service": FailingService()},
            )(),
            type(
                "StubService",
                (),
                {"service_name": "users", "service": FailingService()},
            )(),
        ]

        with self.assertRaisesRegex(RuntimeError, r"tables_db: boom[\s\S]*users: boom"):
            validate_services(manager)

    def test_build_operator_uses_explicit_stdio_client(self):
        tool = types.Tool(
            name="users_list",
            description="List users.",
            inputSchema={
                "type": "object",
                "properties": {},
                "required": [],
                "additionalProperties": False,
            },
        )
        manager = ToolManager()
        manager.tools_registry = {
            "users_list": {
                "definition": tool,
                "service_name": "users",
                "method_name": "list",
                "parameter_types": {},
            }
        }
        client = object()
        seen = {}

        def fake_execute(
            tools_manager,
            tool_name,
            tool_arguments,
            client=None,
            target_project=None,
            organization_id=None,
            environment_id=None,
            reason=None,
            reveal=False,
        ):
            seen["client"] = client
            seen["target_project"] = target_project
            seen["organization_id"] = organization_id
            return [types.TextContent(type="text", text="ok")]

        with patch("mcp_server_appwrite.server.execute_registered_tool", fake_execute):
            operator = build_operator(manager, client=client)
            result = operator.execute_public_tool(
                "appwrite_call_tool",
                {"tool_name": "users_list", "project_id": "ignored"},
            )

        self.assertEqual(result[0].text, "ok")
        self.assertIs(seen["client"], client)
        self.assertEqual(seen["target_project"], "ignored")

    def test_validate_services_logs_progress(self):
        class SuccessfulSdkService:
            def list(self):
                return {"total": 0}

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {
                    "service_name": "tables_db",
                    "service": SuccessfulSdkService(),
                },
            )()
        ]

        with patch("sys.stderr", new_callable=io.StringIO) as stderr:
            validate_services(manager)

        output = stderr.getvalue()
        self.assertIn("Validating startup access via tables_db", output)
        self.assertIn("Validated startup access via tables_db", output)

    def test_validate_services_only_probes_first_registered_service(self):
        calls = []

        class FirstService:
            def list(self):
                calls.append("first")
                return {"total": 0}

        class SecondService:
            def list(self):
                calls.append("second")
                return {"total": 0}

        manager = ToolManager()
        manager.services = [
            type(
                "StubService",
                (),
                {"service_name": "tables_db", "service": FirstService()},
            )(),
            type(
                "StubService", (), {"service_name": "users", "service": SecondService()}
            )(),
        ]

        validate_services(manager)

        self.assertEqual(calls, ["first"])

    def test_validate_service_avatars_uses_raw_browser_code(self):
        captured = {}

        class AvatarService:
            def get_browser(self, code, width=None, height=None):
                captured["code"] = code
                captured["width"] = width
                captured["height"] = height
                return b"ok"

        service = type(
            "StubService",
            (),
            {
                "service_name": "avatars",
                "service": AvatarService(),
            },
        )()

        _validate_service(service)

        self.assertEqual(captured["code"], "ch")
        self.assertEqual(captured["width"], 1)
        self.assertEqual(captured["height"], 1)

    def test_hosted_binary_tool_uses_bounded_streaming_call(self):
        tool = types.Tool(
            name="storage_get_file_download",
            description="Download a file.",
            inputSchema={"type": "object", "properties": {}, "required": []},
        )
        manager = ToolManager()
        manager.tools_registry = {
            "storage_get_file_download": {
                "definition": tool,
                "service_name": "storage",
                "method_name": "get_file_download",
                "parameter_types": {},
            }
        }

        class StorageService:
            def __init__(self, client):
                self.client = client

            def get_file_download(self) -> bytes:
                return self.client.call("get", "/download", {}, {})

        client = build_introspection_client()
        with (
            patch.dict(server_module.SERVICE_CLASSES, {"storage": StorageService}),
            patch.object(server_module, "resolve_client", return_value=client),
            patch.object(
                server_module,
                "_bounded_binary_client_call",
                return_value=b"bounded",
            ) as bounded_call,
        ):
            result = execute_registered_tool(manager, tool.name, {})

        bounded_call.assert_called_once()
        self.assertIsInstance(result[0], types.EmbeddedResource)

    def test_explicit_stdio_client_keeps_sdk_binary_call(self):
        tool = types.Tool(
            name="storage_get_file_download",
            description="Download a file.",
            inputSchema={"type": "object", "properties": {}, "required": []},
        )
        manager = ToolManager()
        manager.tools_registry = {
            "storage_get_file_download": {
                "definition": tool,
                "service_name": "storage",
                "method_name": "get_file_download",
                "parameter_types": {},
            }
        }

        class StorageService:
            def __init__(self, client):
                self.client = client

            def get_file_download(self) -> bytes:
                return self.client.call("get", "/download", {}, {})

        client = build_introspection_client()
        client.call = Mock(return_value=b"sdk")
        with (
            patch.dict(server_module.SERVICE_CLASSES, {"storage": StorageService}),
            patch.object(server_module, "_bounded_binary_client_call") as bounded_call,
        ):
            result = execute_registered_tool(manager, tool.name, {}, client=client)

        bounded_call.assert_not_called()
        client.call.assert_called_once()
        self.assertIsInstance(result[0], types.EmbeddedResource)

    def test_execute_registered_tool_returns_selected_attributes_untyped(self):
        # A select query returns partial documents. They are passed through as
        # Appwrite sent them, not filled with the full model's defaults
        # (Sentry MCP-12/MCP-13).
        manager = register_services(object(), profile=OAUTH_PROFILE)
        partial = {
            "total": 1,
            "deployments": [{"$id": "deployment", "type": "cli", "status": "ready"}],
        }
        select = json.dumps({"method": "select", "values": ["type", "status"]})
        client = build_introspection_client()
        client.call = Mock(return_value=partial)

        result = execute_registered_tool(
            manager,
            "functions_list_deployments",
            {"function_id": "function", "queries": [select]},
            client=client,
        )

        self.assertIsInstance(result[0], types.TextContent)
        self.assertEqual(json.loads(result[0].text), partial)

    def test_execute_registered_tool_captures_publishable_appwrite_error(self):
        tool = types.Tool(
            name="users_list",
            description="List users.",
            inputSchema={"type": "object", "properties": {}, "required": []},
        )
        manager = ToolManager()
        manager.tools_registry = {
            "users_list": {
                "definition": tool,
                "service_name": "users",
                "method_name": "list",
                "parameter_types": {},
            }
        }

        class UsersService:
            def __init__(self, client):
                pass

            def list(self):
                raise AppwriteException("upstream failed", 503, "general_server_error")

        with (
            patch.dict(server_module.SERVICE_CLASSES, {"users": UsersService}),
            patch.object(
                server_module.error_monitoring, "capture_appwrite_exception"
            ) as capture,
        ):
            with self.assertRaisesRegex(RuntimeError, "code=503"):
                execute_registered_tool(manager, "users_list", {}, client=object())

        capture.assert_called_once()
        self.assertEqual(capture.call_args.kwargs["service"], "users")
        self.assertEqual(capture.call_args.kwargs["action"], "list")
        self.assertIsNone(capture.call_args.kwargs["project_id"])

    def test_execute_registered_tool_passes_target_context_to_appwrite_capture(self):
        tool = types.Tool(
            name="users_list",
            description="List users.",
            inputSchema={"type": "object", "properties": {}, "required": []},
        )
        manager = ToolManager()
        manager.tools_registry = {
            "users_list": {
                "definition": tool,
                "service_name": "users",
                "method_name": "list",
                "parameter_types": {},
            }
        }

        class UsersService:
            def __init__(self, client):
                pass

            def list(self):
                raise AppwriteException("upstream failed", 503, "general_server_error")

        with (
            patch.dict(server_module.SERVICE_CLASSES, {"users": UsersService}),
            patch.object(
                server_module.error_monitoring, "capture_appwrite_exception"
            ) as capture,
        ):
            with self.assertRaisesRegex(RuntimeError, "code=503"):
                execute_registered_tool(
                    manager,
                    "users_list",
                    {},
                    client=object(),
                    target_project="project-1",
                    organization_id="org-1",
                )

        capture.assert_called_once()
        self.assertEqual(capture.call_args.kwargs["project_id"], "project-1")
        self.assertEqual(capture.call_args.kwargs["organization_id"], "org-1")

    def test_execute_registered_tool_captures_internal_error(self):
        tool = types.Tool(
            name="users_list",
            description="List users.",
            inputSchema={"type": "object", "properties": {}, "required": []},
        )
        manager = ToolManager()
        manager.tools_registry = {
            "users_list": {
                "definition": tool,
                "service_name": "users",
                "method_name": "list",
                "parameter_types": {},
            }
        }

        class UsersService:
            def __init__(self, client):
                pass

            def list(self):
                raise RuntimeError("boom")

        with (
            patch.dict(server_module.SERVICE_CLASSES, {"users": UsersService}),
            patch.object(
                server_module.error_monitoring, "capture_exception"
            ) as capture,
        ):
            with self.assertRaisesRegex(RuntimeError, "boom"):
                execute_registered_tool(manager, "users_list", {}, client=object())

        capture.assert_called_once()
        self.assertEqual(capture.call_args.kwargs["tags"]["appwrite.service"], "users")
        self.assertIn("context", capture.call_args.kwargs)

    def test_parse_args_rejects_unknown_flags(self):
        # Legacy service flags such as --users are accepted (see legacy.py and
        # tests/e2e/test_stdio.py); anything else still fails.
        with (
            patch.object(sys, "argv", ["mcp-server-appwrite", "--userz"]),
            patch("sys.stderr", new_callable=io.StringIO),
        ):
            with self.assertRaises(SystemExit):
                parse_args()


_PUBLIC_ADDRINFO = [(None, None, None, None, ("93.184.216.34", 80))]


class UploadInputFileTests(unittest.TestCase):
    """File-upload coercion: URL fetch, SSRF guard, size caps, transport gating."""

    def setUp(self):
        _configure_uploads("http")

    def tearDown(self):
        _configure_uploads("stdio")

    def _patch_fetch(self, response, addrinfo=_PUBLIC_ADDRINFO, responses=None):
        return (
            patch(
                "mcp_server_appwrite.server.socket.getaddrinfo", return_value=addrinfo
            ),
            patch(
                "mcp_server_appwrite.server.httpx.Client",
                return_value=_FakeClient(response, responses=responses),
            ),
        )

    def _assert_generic_fetch_error(self, exc, param="file"):
        message = str(exc)
        self.assertEqual(message, f"Failed to fetch file from URL for '{param}'.")
        lowered = message.lower()
        for leaked in (
            "127.0.0.1",
            "169.254",
            "10.0.0.",
            "private",
            "loopback",
            "link-local",
            "connection",
            "refused",
            "timeout",
            "404",
            "500",
            "status",
        ):
            self.assertNotIn(leaked, lowered)

    def test_url_object_uses_content_disposition_filename(self):
        response = _FakeResponse(
            data=b"\x89PNG\r\n",
            headers={
                "content-type": "image/png",
                "content-disposition": 'attachment; filename="pic.png"',
            },
        )
        addr, client = self._patch_fetch(response)
        with addr, client:
            coerced = _coerce_argument(
                "file", {"url": "https://example.com/x"}, InputFile
            )

        self.assertEqual(coerced.source_type, "bytes")
        self.assertEqual(coerced.data, b"\x89PNG\r\n")
        self.assertEqual(coerced.filename, "pic.png")
        self.assertEqual(coerced.mime_type, "image/png")

    def test_bare_url_string_derives_filename_from_path(self):
        response = _FakeResponse(data=b"abc", headers={"content-type": "image/png"})
        addr, client = self._patch_fetch(response)
        with addr, client:
            coerced = _coerce_argument(
                "file", "https://example.com/dir/a.png", InputFile
            )

        self.assertEqual(coerced.source_type, "bytes")
        self.assertEqual(coerced.filename, "a.png")

    def test_url_fetch_rejects_private_ip(self):
        response = _FakeResponse(data=b"secret")
        for ip in (
            "127.0.0.1",
            "169.254.169.254",
            "10.0.0.1",
            "100.64.0.1",
            "64:ff9b::a00:1",
        ):
            with self.subTest(ip=ip):
                addr, client = self._patch_fetch(
                    response, addrinfo=[(None, None, None, None, (ip, 80))]
                )
                with addr, client as client_mock:
                    with self.assertRaises(ValueError) as ctx:
                        _coerce_argument(
                            "file", {"url": "https://evil.example/x"}, InputFile
                        )
                self.assertIn("private", str(ctx.exception).lower())
                client_mock.assert_not_called()

    def test_url_fetch_rejects_non_http_scheme(self):
        with self.assertRaises(ValueError) as ctx:
            _coerce_argument("file", {"url": "file:///etc/passwd"}, InputFile)
        self.assertIn("scheme", str(ctx.exception).lower())

    def test_url_fetch_size_cap_via_stream(self):
        response = _FakeResponse(data=b"0123456789")  # 10 bytes, no content-length
        addr, client = self._patch_fetch(response)
        with addr, client, patch.object(server_module, "MAX_FETCH_BYTES", 4):
            with self.assertRaises(ValueError) as ctx:
                _coerce_argument("file", {"url": "https://example.com/x"}, InputFile)
        self.assertIn("max", str(ctx.exception).lower())

    def test_inline_content_size_cap(self):
        with patch.object(server_module, "MAX_INLINE_BYTES", 4):
            with self.assertRaises(ValueError) as ctx:
                _coerce_argument(
                    "file",
                    {
                        "filename": "big.bin",
                        "content": base64.b64encode(b"hello").decode("ascii"),
                        "encoding": "base64",
                    },
                    InputFile,
                )
        self.assertIn("url", str(ctx.exception).lower())

    def test_path_string_rejected_on_http(self):
        with self.assertRaises(ValueError) as ctx:
            _coerce_argument("file", "/home/me/pic.png", InputFile)
        message = str(ctx.exception)
        self.assertIn("url", message.lower())
        self.assertNotIn("stdio", message.lower())
        self.assertNotIn("self-host", message.lower())

    def test_path_string_allowed_on_stdio(self):
        _configure_uploads("stdio")
        with tempfile.NamedTemporaryFile(suffix=".txt") as handle:
            coerced = _coerce_argument("file", handle.name, InputFile)
        self.assertEqual(coerced.source_type, "path")

    def test_http_instructions_mention_url_upload(self):
        http = build_instructions("http")
        stdio = build_instructions("stdio")
        guidance = "File/image uploads: pass a public URL"
        self.assertIn(guidance, http)
        self.assertNotIn(guidance, stdio)

    def test_url_fetch_pins_validated_ip_and_preserves_host_sni(self):
        response = _FakeResponse(data=b"abc", headers={"content-type": "image/png"})
        addr, client = self._patch_fetch(response)
        with addr, client as client_mock:
            _coerce_argument("file", "https://example.com/dir/a.png", InputFile)

        fake = client_mock.return_value
        self.assertEqual(fake.stream_kwargs["url"], "https://93.184.216.34/dir/a.png")
        self.assertEqual(fake.stream_kwargs["headers"]["Host"], "example.com")
        self.assertEqual(
            fake.stream_kwargs["extensions"]["sni_hostname"], "example.com"
        )

    def test_public_to_public_redirect_downloads_final_body(self):
        redirect = _FakeResponse(
            status_code=302,
            headers={"location": "https://cdn.example/file.png"},
        )
        final = _FakeResponse(
            data=b"png-bytes",
            headers={"content-type": "image/png"},
            url="https://cdn.example/file.png",
        )
        addr, client = self._patch_fetch(redirect, responses=[redirect, final])
        with addr, client as client_mock:
            coerced = _coerce_argument("file", "https://example.com/x", InputFile)

        self.assertEqual(coerced.data, b"png-bytes")
        self.assertEqual(coerced.filename, "x")
        self.assertEqual(
            client_mock.return_value.requested_urls,
            ["https://93.184.216.34/x", "https://93.184.216.34/file.png"],
        )

    def test_relative_redirect_joins_against_logical_url(self):
        redirect = _FakeResponse(
            status_code=302,
            headers={"location": "/dir/final.png"},
        )
        final = _FakeResponse(
            data=b"ok",
            headers={"content-type": "image/png"},
        )
        addr, client = self._patch_fetch(redirect, responses=[redirect, final])
        with addr, client as client_mock:
            coerced = _coerce_argument("file", "https://example.com/start", InputFile)

        self.assertEqual(coerced.data, b"ok")
        self.assertEqual(
            client_mock.return_value.requested_urls,
            ["https://93.184.216.34/start", "https://93.184.216.34/dir/final.png"],
        )

    def test_redirect_cap_is_enforced(self):
        redirect = _FakeResponse(
            status_code=302,
            headers={"location": "https://example.com/next"},
        )
        addr, client = self._patch_fetch(redirect)
        with (
            addr,
            client as client_mock,
            patch.object(server_module, "FETCH_MAX_REDIRECTS", 1),
        ):
            with self.assertRaises(ValueError) as ctx:
                _coerce_argument("file", "https://example.com/x", InputFile)

        self._assert_generic_fetch_error(ctx.exception)
        self.assertEqual(len(client_mock.return_value.requested_urls), 2)

    def test_redirect_to_private_is_generic_and_does_not_follow(self):
        redirect = _FakeResponse(
            status_code=302,
            headers={"location": "http://127.0.0.1/secret"},
        )
        addr = patch(
            "mcp_server_appwrite.server.socket.getaddrinfo",
            side_effect=_public_dns({}, default_ip="93.184.216.34"),
        )
        client = patch(
            "mcp_server_appwrite.server.httpx.Client",
            return_value=_FakeClient(redirect),
        )
        with addr, client as client_mock:
            with self.assertRaises(ValueError) as ctx:
                _coerce_argument("file", "https://example.com/x", InputFile)

        self._assert_generic_fetch_error(ctx.exception)
        self.assertEqual(
            client_mock.return_value.requested_urls, ["https://93.184.216.34/x"]
        )

    def test_http_error_and_connection_error_use_the_same_generic_message(self):
        not_found = _FakeResponse(status_code=404, url="https://example.com/missing")
        addr, client = self._patch_fetch(not_found)
        with addr, client:
            with self.assertRaises(ValueError) as http_ctx:
                _coerce_argument("file", "https://example.com/missing", InputFile)

        class _BoomClient(_FakeClient):
            def stream(self, method, url, **kwargs):
                raise httpx.ConnectError("Connection refused to 10.0.0.1:8080")

        addr = patch(
            "mcp_server_appwrite.server.socket.getaddrinfo",
            return_value=_PUBLIC_ADDRINFO,
        )
        client = patch(
            "mcp_server_appwrite.server.httpx.Client",
            return_value=_BoomClient(_FakeResponse()),
        )
        with addr, client:
            with self.assertRaises(ValueError) as conn_ctx:
                _coerce_argument("file", "https://example.com/x", InputFile)

        self._assert_generic_fetch_error(http_ctx.exception)
        self._assert_generic_fetch_error(conn_ctx.exception)
        self.assertEqual(str(http_ctx.exception), str(conn_ctx.exception))

    def test_url_fetch_rejects_ipv4_mapped_loopback(self):
        response = _FakeResponse(data=b"secret")
        addr, client = self._patch_fetch(
            response,
            addrinfo=[(None, None, None, None, ("::ffff:127.0.0.1", 80))],
        )
        with addr, client as client_mock:
            with self.assertRaises(ValueError) as ctx:
                _coerce_argument("file", {"url": "https://evil.example/x"}, InputFile)
        self.assertIn("private", str(ctx.exception).lower())
        client_mock.assert_not_called()

    def test_redirect_to_internal_does_not_hit_listener(self):
        cases = (
            ("127.0.0.1", "http://127.0.0.1:{port}/secret"),
            ("10.0.0.1", "http://10.0.0.1:{port}/secret"),
            ("169.254.169.254", "http://169.254.169.254:{port}/latest"),
        )
        for internal_host, location_template in cases:
            with self.subTest(internal_host=internal_host):
                self._assert_redirect_skips_internal_listener(
                    internal_host, location_template
                )

    def _assert_redirect_skips_internal_listener(
        self, internal_host, location_template
    ):
        def public_get(handler):
            location = location_template.format(port=internal_server.server_address[1])
            _write_http(handler, 302, {"Location": location})

        def internal_get(handler):
            _write_http(handler, 200, {"Content-Type": "text/plain"}, b"secret")

        public_server, public_hits = _start_local_http(public_get)
        internal_server, internal_hits = _start_local_http(internal_get)
        public_ip = "93.184.216.34"
        try:
            public_port = public_server.server_address[1]
            dns = patch(
                "mcp_server_appwrite.server.socket.getaddrinfo",
                side_effect=_public_dns({"files.example": public_ip}, default_ip=None),
            )
            connect = patch(
                "socket.create_connection",
                side_effect=_remap_create_connection(
                    {
                        public_ip: ("127.0.0.1", public_port),
                        "10.0.0.1": (
                            "127.0.0.1",
                            internal_server.server_address[1],
                        ),
                        "169.254.169.254": (
                            "127.0.0.1",
                            internal_server.server_address[1],
                        ),
                    }
                ),
            )
            with dns, connect:
                with self.assertRaises(ValueError) as ctx:
                    _coerce_argument(
                        "file",
                        f"http://files.example:{public_port}/file",
                        InputFile,
                    )
            self._assert_generic_fetch_error(ctx.exception)
            self.assertEqual(len(public_hits), 1)
            self.assertEqual(internal_hits, [])
        finally:
            public_server.shutdown()
            internal_server.shutdown()
            public_server.server_close()
            internal_server.server_close()

    def test_public_to_public_redirect_works_against_local_servers(self):
        def first_get(handler):
            location = f"http://cdn.example:{second_server.server_address[1]}/file.png"
            _write_http(handler, 302, {"Location": location})

        def second_get(handler):
            _write_http(
                handler,
                200,
                {
                    "Content-Type": "image/png",
                    "Content-Disposition": 'filename="pic.png"',
                },
                b"png-bytes",
            )

        first_server, first_hits = _start_local_http(first_get)
        second_server, second_hits = _start_local_http(second_get)
        first_ip = "93.184.216.34"
        second_ip = "93.184.216.35"
        try:
            first_port = first_server.server_address[1]
            second_port = second_server.server_address[1]
            dns = patch(
                "mcp_server_appwrite.server.socket.getaddrinfo",
                side_effect=_public_dns(
                    {"files.example": first_ip, "cdn.example": second_ip},
                    default_ip=None,
                ),
            )
            connect = patch(
                "socket.create_connection",
                side_effect=_remap_create_connection(
                    {
                        first_ip: ("127.0.0.1", first_port),
                        second_ip: ("127.0.0.1", second_port),
                    }
                ),
            )
            with dns, connect:
                coerced = _coerce_argument(
                    "file",
                    f"http://files.example:{first_port}/start",
                    InputFile,
                )
            self.assertEqual(coerced.data, b"png-bytes")
            self.assertEqual(coerced.filename, "pic.png")
            self.assertEqual(len(first_hits), 1)
            self.assertEqual(first_hits[0]["host"], f"files.example:{first_port}")
            self.assertEqual(len(second_hits), 1)
            self.assertEqual(second_hits[0]["host"], f"cdn.example:{second_port}")
        finally:
            first_server.shutdown()
            second_server.shutdown()
            first_server.server_close()
            second_server.server_close()


class RegionRoutingTests(unittest.TestCase):
    BASE = "https://cloud.appwrite.io/v1"

    def setUp(self):
        server_module._project_region_cache.clear()

    def test_resolve_region_endpoint(self):
        self.assertEqual(
            resolve_region_endpoint(self.BASE, "sgp"),
            "https://sgp.cloud.appwrite.io/v1",
        )
        # No region, single-region deployments, malformed regions, and
        # already-prefixed endpoints pass through unchanged.
        for region in (None, "default", "sgp.evil.example", "sgp/../x", ""):
            self.assertEqual(resolve_region_endpoint(self.BASE, region), self.BASE)
        prefixed = "https://sgp.cloud.appwrite.io/v1"
        self.assertEqual(resolve_region_endpoint(prefixed, "sgp"), prefixed)

    def test_lookup_project_region_caches_successful_lookups(self):
        client = Mock()
        client.call.return_value = {"region": "sgp"}
        with patch.object(
            server_module, "build_client_for_request", return_value=client
        ):
            for _ in range(2):
                region = server_module._lookup_project_region("console", "tok", "proj")
                self.assertEqual(region, "sgp")
        client.call.assert_called_once()

    def test_lookup_project_region_failure_falls_back_uncached(self):
        client = Mock()
        client.call.side_effect = RuntimeError("console unavailable")
        with patch.object(
            server_module, "build_client_for_request", return_value=client
        ):
            self.assertIsNone(
                server_module._lookup_project_region("console", "tok", "proj")
            )
        self.assertEqual(server_module._project_region_cache, {})

    def test_resolve_client_routes_target_project_to_home_region(self):
        token = Mock(token="tok", claims={"project_id": "console"})
        with (
            patch.dict(os.environ, {}, clear=True),
            patch.object(server_module, "get_access_token", return_value=token),
            patch.object(server_module, "_lookup_project_region", return_value="sgp"),
        ):
            client = server_module.resolve_client(target_project="proj")
        # _endpoint is SDK-internal, but it is the only place the resolved
        # endpoint is observable without a network call (context.py reads it too).
        self.assertEqual(client._endpoint, "https://sgp.cloud.appwrite.io/v1")


def _in_minutes(minutes: float) -> str:
    moment = datetime.now(UTC) + timedelta(minutes=minutes)
    return moment.isoformat(timespec="milliseconds")


class ZeroModeTests(unittest.TestCase):
    """Credential-less stdio: ``run_stdio`` with neither APPWRITE_PROJECT_ID nor
    APPWRITE_API_KEY, against a local Appwrite that serves ``/v1/zero`` and the
    API of the project it hands out under a different path."""

    def setUp(self):
        self.requests = []
        requests = self.requests
        # GET /v1/zero/{id} answers 200 while the project is active or expired,
        # and a uniform 404 zero_not_found once it is claimed or deleted.
        zero_status = self.zero_status = [200, {}]
        creates = []
        # The build window the create hands out, and each fault a test plays.
        expires = self.expires = [_in_minutes(60)]
        replies = self.replies = {}

        class Handler(_SilentHTTPRequestHandler):
            protocol_version = "HTTP/1.0"

            def _record(self):
                length = int(self.headers.get("Content-Length") or 0)
                body = self.rfile.read(length) if length else b""
                requests.append(
                    {
                        "method": self.command,
                        "path": self.path,
                        "headers": {k.lower(): v for k, v in self.headers.items()},
                        "body": json.loads(body) if body else None,
                    }
                )

            def _reply(self, status, body, headers=None):
                _write_http(
                    self,
                    status,
                    {"Content-Type": "application/json", **(headers or {})},
                    json.dumps(body).encode() if body is not None else b"",
                )

            def do_POST(self):
                self._record()
                if self.path.endswith("/extensions"):
                    self._reply(
                        *replies.get(
                            "extend",
                            (
                                201,
                                {
                                    "$id": "zero-project",
                                    "secret": "zero-secret",
                                    "status": "active",
                                    "projectId": "zero-project",
                                    "expiresAt": _in_minutes(120),
                                    "claimBy": "2026-11-06T00:00:00.000+00:00",
                                    "extensionsRemaining": 2,
                                },
                            ),
                        )
                    )
                    return
                if "create" in replies:
                    delay, *reply = replies["create"]
                    time.sleep(delay)
                    self._reply(*reply)
                    return
                creates.append(None)
                # Every create is a new project, with its own claim code.
                suffix = "" if len(creates) == 1 else f"-{len(creates)}"
                # Like Appwrite Cloud, report the host that served the create.
                manifest = {
                    "$id": f"zero-project{suffix}",
                    "secret": f"zero-secret{suffix}",
                    "endpoint": f"http://{self.headers['Host']}/zero-region/v1",
                    "projectId": f"zero-project{suffix}",
                    "apiKey": "zero-key",
                    "accessToken": f"zero-preview-token{suffix}",
                    "claimUrl": (
                        "https://cloud.appwrite.io/transfer?transferId=t1"
                        f"&secret=zero-secret{suffix}"
                    ),
                    "expiresAt": expires[0],
                    "claimBy": "2026-11-06T00:00:00.000+00:00",
                    "extensionsRemaining": 3,
                }
                self._reply(201, manifest)

            def do_GET(self):
                self._record()
                if self.path.startswith("/v1/zero/"):
                    self._reply(*zero_status)
                elif self.path.startswith("/zero-region/v1/proxy/rules"):
                    # Only abc.appwrite.network is a domain of the project.
                    served = "abc.appwrite.network" in urllib.parse.unquote(self.path)
                    rules = [{"domain": "abc.appwrite.network"}] if served else []
                    self._reply(200, {"total": len(rules), "rules": rules})
                else:
                    self._reply(
                        *replies.get("project", (200, {"total": 0, "users": []}))
                    )

            def do_DELETE(self):
                self._record()
                self._reply(204, None)

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        self.addCleanup(self.server.server_close)
        self.addCleanup(self.server.shutdown)
        self.operator = self._start_stdio(
            f"http://127.0.0.1:{self.server.server_address[1]}/v1"
        )

    def _start_stdio(self, endpoint):
        operators = []
        real_build_operator = server_module.build_operator

        def spy_build_operator(*args, **kwargs):
            operator = real_build_operator(*args, **kwargs)
            operators.append(operator)
            return operator

        async def skip_run(*args, **kwargs):
            return None

        @contextlib.asynccontextmanager
        async def fake_stdio_server():
            yield (Mock(), Mock())

        environment = {
            key: value
            for key, value in os.environ.items()
            if key not in {"APPWRITE_PROJECT_ID", "APPWRITE_API_KEY"}
        }
        environment["APPWRITE_ENDPOINT"] = endpoint
        with (
            patch.dict(os.environ, environment, clear=True),
            patch.object(server_module, "load_environment"),
            patch.object(server_module, "build_operator", spy_build_operator),
            patch.object(server_module.Server, "run", skip_run),
            patch("mcp.server.stdio.stdio_server", fake_stdio_server),
            patch("sys.stderr", new_callable=io.StringIO),
        ):
            asyncio.run(server_module.run_stdio())
        (operator,) = operators
        return operator

    def test_create_points_later_tool_calls_at_the_zero_project(self):
        created = self.operator.execute_public_tool(
            "appwrite_create_zero_project", {"name": " Recipe Box "}
        )
        text = created[0].text
        # The claim code, the claim URL that embeds it and the preview access
        # token stay out of the model's context; loopback links stand in.
        for hidden in ("zero-secret", "zero-preview-token", "/transfer"):
            self.assertNotIn(hidden, text)
        self.assertEqual(json.loads(text[text.index("{") :])["apiKey"], "zero-key")

        self.operator.execute_public_tool(
            "appwrite_call_tool", {"tool_name": "users_list"}
        )

        zero, users = self.requests
        self.assertEqual(zero["method"], "POST")
        self.assertEqual(zero["path"], "/v1/zero")
        self.assertEqual(zero["body"], {"source": "mcp", "name": "Recipe Box"})
        self.assertEqual(zero["headers"]["x-appwrite-project"], "console")
        self.assertNotIn("x-appwrite-key", zero["headers"])
        self.assertEqual(users["method"], "GET")
        self.assertTrue(users["path"].startswith("/zero-region/v1/users"))
        self.assertEqual(users["headers"]["x-appwrite-project"], "zero-project")
        self.assertEqual(users["headers"]["x-appwrite-key"], "zero-key")

    def test_links_redirect_to_the_claim_page_and_project_previews_only(self):
        self.expires[0] = _in_minutes(-5)
        created = self.operator.execute_public_tool("appwrite_create_zero_project", {})
        text = created[0].text
        manifest = json.loads(text[text.index("{") :])
        self.assertEqual(manifest["apiKey"], "zero-key")
        self.assertEqual(manifest["claimBy"], "2026-11-06T00:00:00.000+00:00")
        claim, preview = manifest["claimLink"], manifest["previewLink"]
        self.assertIn(claim, text.split("\n")[0])
        # The sentence agents repeat gives both deadlines: when the project stops
        # working and when it must be claimed.
        self.assertIn(
            f"works until {zero_module._utc(manifest['expiresAt'])}. Open {claim} "
            "and sign in before 2026-11-06 00:00 UTC to keep it.",
            text.split("\n")[0],
        )
        self.assertTrue(claim.startswith("http://127.0.0.1:"))
        self.assertTrue(preview.endswith("/<domain>"))

        claimed = httpx.get(claim)
        self.assertEqual(claimed.status_code, 302)
        self.assertEqual(
            claimed.headers["location"],
            "https://cloud.appwrite.io/transfer?transferId=t1&secret=zero-secret",
        )
        previewed = httpx.get(preview.replace("<domain>", "abc.appwrite.network"))
        self.assertEqual(previewed.status_code, 302)
        self.assertEqual(
            previewed.headers["location"],
            "https://abc.appwrite.network/__appwrite/zero?token=zero-preview-token",
        )
        for domain in (
            "evil.test",
            "evil.test:8080",
            "user%40evil.test",
            "https%3A%2F%2Fevil.test",
            "evil.test%2Fpath",
            "localhost",
        ):
            with self.subTest(domain=domain):
                refused = httpx.get(preview.replace("<domain>", domain))
                self.assertEqual(refused.status_code, 400)
                self.assertNotIn("location", refused.headers)
        base, token = claim.rsplit("/", 1)
        for path in (
            f"{base}/wrong-{token}",
            f"{claim}/extra",
            claim.replace("/claim/", "/other/"),
            preview.replace(f"/{token}/", "/wrong/").replace("<domain>", "a.test"),
        ):
            with self.subTest(path=path):
                missing = httpx.get(path)
                self.assertEqual(missing.status_code, 404)
                self.assertEqual(missing.content, b"")

        lookup = self.requests[-1]
        self.assertTrue(lookup["path"].startswith("/zero-region/v1/proxy/rules?"))
        self.assertEqual(lookup["headers"]["x-appwrite-project"], "zero-project")
        self.assertEqual(lookup["headers"]["x-appwrite-key"], "zero-key")

        # A new Zero gets new links, and the replaced one's stop working rather
        # than switching to the new project.
        again = self.operator.execute_public_tool("appwrite_create_zero_project", {})
        second = json.loads(again[0].text[again[0].text.index("{") :])
        self.assertEqual(httpx.get(claim).status_code, 404)
        self.assertEqual(
            httpx.get(preview.replace("<domain>", "abc.appwrite.network")).status_code,
            404,
        )
        self.assertEqual(
            httpx.get(second["claimLink"]).headers["location"],
            "https://cloud.appwrite.io/transfer?transferId=t1&secret=zero-secret-2",
        )
        self.assertIn(
            "token=zero-preview-token-2",
            httpx.get(
                second["previewLink"].replace("<domain>", "abc.appwrite.network")
            ).headers["location"],
        )

    def test_status_reads_this_session_zero_project(self):
        created = self.operator.execute_public_tool("appwrite_create_zero_project", {})
        text = created[0].text
        claim = json.loads(text[text.index("{") :])["claimLink"]
        self.zero_status[1] = {
            "$id": "zero-project",
            "secret": "zero-secret",
            "status": "active",
        }

        result = self.operator.execute_public_tool("appwrite_get_zero_project", {})

        status = result.structured_content
        self.assertEqual(status["status"], "active")
        self.assertEqual(status["claimLink"], claim)
        self.assertEqual(json.loads(result.content[0].text), status)
        self.assertNotIn("zero-secret", result.content[0].text)
        status = self.requests[-1]
        self.assertEqual(status["method"], "GET")
        self.assertEqual(status["path"], "/v1/zero/zero-project?secret=zero-secret")
        self.assertNotIn("x-appwrite-key", status["headers"])

    def test_status_reports_a_claimed_or_deleted_project_as_no_longer_unclaimed(
        self,
    ):
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        self.zero_status[:] = [
            404,
            {
                "message": "Zero project not found.",
                "code": 404,
                "type": "zero_not_found",
            },
        ]

        result = self.operator.execute_public_tool("appwrite_get_zero_project", {})

        self.assertIn("no longer an unclaimed Zero project", result.content[0].text)
        self.assertIn("claimed or deleted", result.content[0].text)
        self.assertEqual(result.structured_content["status"], "not_found")
        self.assertEqual(
            self.requests[-1]["path"], "/v1/zero/zero-project?secret=zero-secret"
        )

    def test_region_creates_and_keeps_the_project_on_the_regional_host(self):
        port = self.server.server_address[1]
        default = f"http://zero.test:{port}/v1"
        real_getaddrinfo = socket.getaddrinfo

        def resolve_zero_test(host, *args, **kwargs):
            if host == "zero.test" or str(host).endswith(".zero.test"):
                host = "127.0.0.1"
            return real_getaddrinfo(host, *args, **kwargs)

        with (
            patch.object(zero_module, "DEFAULT_ENDPOINT", default),
            patch("socket.getaddrinfo", resolve_zero_test),
        ):
            operator = self._start_stdio(default)
            operator.execute_public_tool(
                "appwrite_create_zero_project", {"region": "fra"}
            )
            operator.execute_public_tool(
                "appwrite_call_tool", {"tool_name": "users_list"}
            )
            operator.execute_public_tool("appwrite_get_zero_project", {})

        zero, users, status = self.requests
        regional = f"fra.zero.test:{port}"
        self.assertEqual(zero["path"], "/v1/zero")
        self.assertEqual(zero["headers"]["host"], regional)
        self.assertEqual(users["headers"]["host"], regional)
        self.assertEqual(users["headers"]["x-appwrite-key"], "zero-key")
        self.assertEqual(status["headers"]["host"], regional)
        self.assertEqual(status["path"], "/v1/zero/zero-project?secret=zero-secret")

    def test_region_with_a_custom_endpoint_is_refused_before_any_request(self):
        with self.assertRaisesRegex(ValueError, "^Omit region: .*APPWRITE_ENDPOINT"):
            self.operator.execute_public_tool(
                "appwrite_create_zero_project", {"region": "fra"}
            )

        self.assertEqual(self.requests, [])
        with self.assertRaisesRegex(ValueError, "appwrite_create_zero_project"):
            self.operator.execute_public_tool(
                "appwrite_call_tool", {"tool_name": "users_list"}
            )

    def test_unknown_region_is_refused_with_the_valid_ones(self):
        with self.assertRaisesRegex(ValueError, "fra, nyc"):
            self.operator.execute_public_tool(
                "appwrite_create_zero_project", {"region": "frankfurt"}
            )

        self.assertEqual(self.requests, [])
        (tool,) = [
            tool
            for tool in self.operator.get_public_tools(apps=True)
            if tool.name == "appwrite_create_zero_project"
        ]
        self.assertIn("fra", tool.input_schema["properties"]["region"]["enum"])

    def test_project_tools_refuse_before_a_zero_project_exists(self):
        names = {tool.name for tool in self.operator.get_public_tools(apps=True)}
        self.assertTrue(
            {"appwrite_create_zero_project", "appwrite_get_zero_project"} <= names
        )
        for name in (
            "appwrite_get_context",
            "appwrite_call_tool",
            "appwrite_call_write_tool",
            "appwrite_show",
            "appwrite_view_write",
        ):
            with self.subTest(name=name):
                with self.assertRaisesRegex(ValueError, "appwrite_create_zero_project"):
                    self.operator.execute_public_tool(
                        name, {"tool_name": "users_list", "confirm_write": True}
                    )

        searched = self.operator.execute_public_tool(
            "appwrite_search_tools", {"query": "list users"}
        )
        self.assertIn("users_list", searched[0].text)
        self.assertEqual(self.requests, [])

    def test_extend_adds_an_hour_until_none_are_left(self):
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        (tool,) = [
            tool
            for tool in self.operator.get_public_tools()
            if tool.name == "appwrite_extend_zero_project"
        ]
        self.assertFalse(tool.annotations.read_only_hint)
        self.assertFalse(tool.annotations.destructive_hint)
        self.assertFalse(tool.annotations.idempotent_hint)
        self.assertEqual(tool.output_schema["required"], ["zeroId", "status"])
        self.assertIn("claimLink", tool.output_schema["properties"])
        # It acts on this session's Zero only, so the claim code is never an input.
        self.assertEqual(tool.input_schema["properties"], {})

        result = self.operator.execute_public_tool("appwrite_extend_zero_project", {})

        extend = self.requests[-1]
        self.assertEqual(extend["method"], "POST")
        self.assertEqual(extend["path"], "/v1/zero/zero-project/extensions")
        self.assertEqual(extend["body"], {"secret": "zero-secret"})
        self.assertNotIn("x-appwrite-key", extend["headers"])
        extended = result.structured_content
        self.assertEqual(extended["status"], "active")
        self.assertEqual(extended["extensionsRemaining"], 2)
        self.assertGreater(extended["minutesLeft"], 110)
        self.assertNotIn("secret", json.dumps(extended))
        self.assertEqual(json.loads(result.content[0].text), extended)

        self.replies["extend"] = (
            403,
            {
                "message": "No extensions are left.",
                "code": 403,
                "type": "zero_extension_limit_exceeded",
            },
        )
        with self.assertRaisesRegex(
            RuntimeError,
            "cannot be extended again.*claimLink from appwrite_get_zero_project",
        ):
            self.operator.execute_public_tool("appwrite_extend_zero_project", {})

    def test_delete_asks_the_user_then_frees_the_session_for_a_new_project(self):
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        with self.assertRaisesRegex(ValueError, "confirm=true"):
            self.operator.execute_public_tool("appwrite_delete_zero_project", {})
        self.assertEqual(len(self.requests), 1)

        server = build_mcp_server(self.operator, transport="stdio")
        entry = server.get_request_handler("tools/call")
        assert entry is not None
        ctx = Mock()
        ctx.protocol_version = "2026-07-28"
        ctx.meta = {types.CLIENT_CAPABILITIES_META_KEY: {"elicitation": {"form": {}}}}
        ctx.session.client_params = None
        delete = {"name": "appwrite_delete_zero_project", "arguments": {}}

        asked = asyncio.run(entry.handler(ctx, types.CallToolRequestParams(**delete)))
        self.assertIsInstance(asked, types.InputRequiredResult)
        self.assertEqual(
            asked.input_requests["confirm"].params.message,
            "Delete the Appwrite Zero project zero-project? It and all its data "
            "are deleted now, and it can no longer be claimed.",
        )
        self.assertEqual(len(self.requests), 1)

        deleted = asyncio.run(
            entry.handler(
                ctx,
                types.CallToolRequestParams(
                    **delete,
                    input_responses={"confirm": types.ElicitResult(action="accept")},
                ),
            )
        )

        self.assertFalse(deleted.is_error, deleted)
        self.assertEqual(deleted.structured_content["status"], "deleted")
        request = self.requests[-1]
        self.assertEqual(request["method"], "DELETE")
        self.assertEqual(request["path"], "/v1/zero/zero-project")
        self.assertEqual(request["body"], {"secret": "zero-secret"})
        with self.assertRaisesRegex(ValueError, "No Appwrite project is configured"):
            self.operator.execute_public_tool(
                "appwrite_call_tool", {"tool_name": "users_list"}
            )
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        self.assertEqual(self.requests[-1]["path"], "/v1/zero")

    def test_a_second_create_is_refused_while_the_project_is_active(self):
        # Even in its last minute.
        self.expires[0] = _in_minutes(0.5)
        self.operator.execute_public_tool("appwrite_create_zero_project", {})

        with self.assertRaisesRegex(ValueError, "appwrite_extend_zero_project"):
            self.operator.execute_public_tool("appwrite_create_zero_project", {})

        self.assertEqual(len(self.requests), 1)

    def test_an_expired_key_says_to_extend_or_claim(self):
        self.expires[0] = _in_minutes(-5)
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        for error_type, code in (("project_key_expired", 401), ("zero_expired", 403)):
            with self.subTest(error_type=error_type):
                self.replies["project"] = (
                    code,
                    {"message": "Expired.", "code": code, "type": error_type},
                )
                with self.assertRaises(RuntimeError) as raised:
                    self.operator.execute_public_tool(
                        "appwrite_call_tool", {"tool_name": "users_list"}
                    )
                message = str(raised.exception)
                self.assertIn("build window ended at", message)
                self.assertIn("It has 3 extensions left.", message)
                self.assertIn("Call appwrite_extend_zero_project", message)
                self.assertNotIn("console", message)

    def test_a_deleted_project_says_to_reconnect_or_create_a_new_one(self):
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        self.replies["project"] = (
            500,
            {"message": "Server Error", "code": 500, "type": "general_unknown"},
        )
        self.zero_status[:] = [
            404,
            {"message": "Not found.", "code": 404, "type": "zero_not_found"},
        ]

        with self.assertRaisesRegex(
            RuntimeError, "claimed or deleted.*APPWRITE_API_KEY.*create_zero_project"
        ):
            self.operator.execute_public_tool(
                "appwrite_call_tool", {"tool_name": "users_list"}
            )

        self.assertEqual(
            self.requests[-1]["path"], "/v1/zero/zero-project?secret=zero-secret"
        )
        with self.assertRaisesRegex(ValueError, "No Appwrite project is configured"):
            self.operator.execute_public_tool(
                "appwrite_call_tool", {"tool_name": "users_list"}
            )

    def test_results_warn_in_the_last_minutes(self):
        self.expires[0] = _in_minutes(5)
        self.operator.execute_public_tool("appwrite_create_zero_project", {})

        result = self.operator.execute_public_tool(
            "appwrite_call_tool", {"tool_name": "users_list"}
        )

        self.assertIn("build window ends in", result[-1].text)
        self.assertIn("appwrite_extend_zero_project", result[-1].text)

    def test_create_errors_say_what_to_do(self):
        reset = 1798761600  # 2027-01-01 00:00 UTC
        cases = (
            (
                (
                    429,
                    {
                        "message": "Too many.",
                        "code": 429,
                        "type": "general_rate_limit_exceeded",
                    },
                    {"X-RateLimit-Reset": str(reset)},
                ),
                "Try again after 2027-01-01 00:00 UTC. Until then, ask the user to sign up",
            ),
            (
                (
                    429,
                    {
                        "message": "Too many.",
                        "code": 429,
                        "type": "general_rate_limit_exceeded",
                    },
                ),
                "network today. Try again later, or ask the user to sign up",
            ),
            (
                (503, {"message": "Busy.", "code": 503, "type": "zero_unavailable"}),
                "no capacity right now. Try again in a few minutes",
            ),
            (
                (404, {"message": "Off.", "code": 404, "type": "zero_disabled"}),
                "not offered at .* unset APPWRITE_ENDPOINT",
            ),
            (
                (
                    503,
                    {
                        "message": "Unknown.",
                        "code": 503,
                        "type": "database_outcome_unknown",
                    },
                ),
                "temporary server problem. Wait a minute, then retry once",
            ),
        )
        for reply, message in cases:
            with self.subTest(message=message):
                # Each case starts a fresh run of failures.
                self.operator._zero._failures = 0
                self.replies["create"] = (0, *reply)
                with self.assertRaisesRegex(RuntimeError, message):
                    self.operator.execute_public_tool(
                        "appwrite_create_zero_project", {}
                    )

    def test_creating_stops_after_two_failures_in_a_row(self):
        # Every attempt counts against the per-network daily limit, so an agent
        # looping on a failing create must be stopped by the server.
        self.replies["create"] = (
            0,
            500,
            {"message": "Server Error", "code": 500, "type": "general_unknown"},
        )
        for _ in range(2):
            with self.assertRaisesRegex(RuntimeError, "temporary server problem"):
                self.operator.execute_public_tool("appwrite_create_zero_project", {})

        with self.assertRaisesRegex(RuntimeError, "failed 2 times in a row.*Stop"):
            self.operator.execute_public_tool("appwrite_create_zero_project", {})

    def test_a_successful_create_resets_the_failures(self):
        failure = (
            0,
            500,
            {"message": "Server Error", "code": 500, "type": "general_unknown"},
        )
        self.replies["create"] = failure
        with self.assertRaisesRegex(RuntimeError, "temporary server problem"):
            self.operator.execute_public_tool("appwrite_create_zero_project", {})
        del self.replies["create"]
        self.operator.execute_public_tool("appwrite_create_zero_project", {})
        self.operator.execute_public_tool(
            "appwrite_delete_zero_project", {"confirm": True}
        )

        # One failure after the success still reaches Appwrite.
        self.replies["create"] = failure
        with self.assertRaisesRegex(RuntimeError, "temporary server problem"):
            self.operator.execute_public_tool("appwrite_create_zero_project", {})

    def test_a_create_timeout_says_to_retry_once(self):
        self.replies["create"] = (1, 201, {})

        with (
            patch.object(zero_module, "ZERO_TIMEOUT_SECONDS", 0.2),
            self.assertRaisesRegex(TimeoutError, "busy creating .* retry once"),
        ):
            self.operator.execute_public_tool("appwrite_create_zero_project", {})


if __name__ == "__main__":
    unittest.main()
