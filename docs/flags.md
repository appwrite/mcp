# Testing flags

Testing flags are opt-in behavior overrides for testers — they are off by
default and are not part of the supported configuration surface. All flags are
declared in one place, [`src/mcp_server_appwrite/flags.py`](../src/mcp_server_appwrite/flags.py),
and every flag can be enabled two equivalent ways:

```bash
# CLI argument …
uv run mcp-server-appwrite --transport http --<name> <value>

# … or environment variable (also works with Docker/Compose and .env)
<ENV_VAR>=<value> uv run mcp-server-appwrite --transport http
```

The CLI argument simply writes through to the environment variable, which is
the single runtime source of truth.

## Adding a flag

1. Declare a `Flag(name=..., env=..., help=...)` in `flags.py` and add it to
   `FLAGS`. That's all it takes to get the `--<name>` CLI argument and
   `$<ENV>` variable.
2. Read it where needed with `flags.value(flags.MY_FLAG)` — read at request
   time (not import time) so tests can toggle it via `os.environ`.
3. Add unit tests for the behavior the flag changes.
4. Document it below: what it does, how to enable it, and how to verify it.

Flags are for testing overrides only — permanent configuration belongs in
`constants.py` or a plain environment variable.

## Available flags

| CLI | Env | What it does |
| --- | --- | --- |
| `--console-url` | `MCP_CONSOLE_URL` | Send OAuth login/consent to an alternative Appwrite Console (HTTP transport only). |
| `--events` | `MCP_EVENTS` | Advertise MCP Events, serve `events/list` and mount the Appwrite webhook ingress (HTTP transport only; needs `MCP_EVENTS_SEALING_KEYS`). See [events.md](events.md). |
| `--events-push` | `MCP_EVENTS_PUSH` | Also offer push delivery (`events/stream`) for MCP Events (needs `--events` and `MCP_EVENTS_REDIS_URL`). See [events.md](events.md#push-delivery). |
| `--feedback` | `MCP_FEEDBACK` | Expose `appwrite_send_feedback`, which files an agent's report about this server as an `mcp` growth conversation with the caller's token (HTTP transport only). |

### `--console-url` — test OAuth against a pre-release console

By default the Appwrite authorization server redirects users to the production
console (`cloud.appwrite.io/console`) for login and consent. This flag lets
testers run the whole OAuth flow through a different console deployment, for
example the new console at `new.appwrite.io`.

How it works: the MCP server advertises itself as the OAuth authorization
server and mirrors the real server's discovery document with one change — the
`authorization_endpoint` points at a local `/oauth2/authorize` proxy. The proxy
forwards each authorize request to the real Appwrite authorize endpoint
(keeping all upstream validation) and rewrites its consent redirect from the
default console to `<console-url>/oauth2/consent`. Token, registration, and
JWKS endpoints stay on the real authorization server, so token validation is
unchanged.

**Enable it:**

```bash
MCP_PUBLIC_URL=http://localhost:8000 \
  uv run mcp-server-appwrite --transport http --console-url https://new.appwrite.io
```

**Quick checks (no browser):**

```bash
# Protected resource metadata names this MCP server as the authorization server
curl -s http://localhost:8000/.well-known/oauth-protected-resource | jq .authorization_servers

# Mirrored discovery points the authorize step at the local proxy
curl -s http://localhost:8000/.well-known/oauth-authorization-server | jq .authorization_endpoint

# The authorize proxy rewrites the consent redirect to the override console
curl -sI "http://localhost:8000/oauth2/authorize?client_id=<id>&response_type=code&redirect_uri=<uri>&scope=openid" | grep -i location
```

**Full flow with an MCP client:**

```bash
claude mcp add --transport http appwrite-test http://localhost:8000/
```

Then run `/mcp` in Claude Code and authenticate — the browser should open the
override console's sign-in page, and after consent the client completes the
token exchange against the real authorization server.

### `--events` — MCP Events

Turns on [MCP Events](events.md): `server/discover` (and legacy `initialize`)
advertise the events capability, the server answers `events/list`,
`events/subscribe` and `events/unsubscribe`, and the Appwrite webhook ingress
is mounted at `/appwrite/webhooks/{id}`
([#127](https://github.com/appwrite/mcp/issues/127)). Off by default; on at
`mcp.appwrite.io`. Any of `1`, `true`, `yes` or `on` enables it. With the flag on,
`MCP_EVENTS_SEALING_KEYS` is required and the server refuses to start without
it.

**Enable it:**

```bash
MCP_PUBLIC_URL=http://localhost:8000 \
MCP_EVENTS_SEALING_KEYS="k1:$(openssl rand -base64 32)" \
  uv run mcp-server-appwrite --transport http --events 1
```

**Quick checks** (any valid Appwrite OAuth access token works as `$TOKEN`):

```bash
mcp() {
  curl -s http://localhost:8000/ \
    -H "Authorization: Bearer $TOKEN" \
    -H 'Content-Type: application/json' \
    -H 'Accept: application/json, text/event-stream' \
    -H 'MCP-Protocol-Version: 2026-07-28' \
    -H "Mcp-Method: $1" \
    -d '{"jsonrpc":"2.0","id":1,"method":"'"$1"'","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}'
}

# Both shapes: capabilities.events and capabilities.extensions["io.modelcontextprotocol/events"]
mcp server/discover | jq .result.capabilities

# The catalog
mcp events/list | jq '.result.events[].name'
```

The ingress answers an unsigned request with `401`:

```bash
curl -s -X POST http://localhost:8000/appwrite/webhooks/sub_0123456789abcdef0123456789abcdef
# {"status":"rejected","reason":"credentials"}
```

With the flag off, neither capability appears, `events/list`,
`events/subscribe` and `events/unsubscribe` return `-32601` (method not found)
and the ingress route returns `404`.

### `--events-push` — push delivery

Adds [push delivery](events.md#push-delivery) to MCP Events: `events/list`
advertises `"delivery": ["webhook", "push"]` and the server serves
`events/stream`, a long-lived request that streams the subscription's events
back ([#137](https://github.com/appwrite/mcp/issues/137)). It needs `--events`
and a Redis-protocol server (Dragonfly in the cluster, or Redis) at
`MCP_EVENTS_REDIS_URL`, which carries events from the replica Appwrite delivers
to the one holding the stream. With the flag on but no URL, the server logs it and serves webhook delivery only. Off by default; on at
`mcp.appwrite.io`.

**Enable it:**

```bash
redis-server --port 6379 &
MCP_PUBLIC_URL=http://localhost:8000 \
MCP_EVENTS_SEALING_KEYS="k1:$(openssl rand -base64 32)" \
MCP_EVENTS_REDIS_URL=redis://localhost:6379/0 \
  uv run mcp-server-appwrite --transport http --events 1 --events-push 1
```

Or `docker compose up --build`, whose Dragonfly is wired in; set `MCP_EVENTS=1`,
`MCP_EVENTS_PUSH=1` and `MCP_EVENTS_SEALING_KEYS` in `.env`.

**Quick checks**, with the `mcp` helper above:

```bash
# "push" is advertised
mcp events/list | jq '.result.events[0].delivery'

# A stream: active first, then events and a heartbeat every 25 s (Ctrl-C to close)
curl -sN http://localhost:8000/ \
  -H "Authorization: Bearer $TOKEN" \
  -H 'Content-Type: application/json' \
  -H 'Accept: application/json, text/event-stream' \
  -H 'MCP-Protocol-Version: 2026-07-28' \
  -H 'Mcp-Method: events/stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"events/stream","params":{"name":"users.user.created","arguments":{"project_id":"<project>"},"cursor":null,"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28","io.modelcontextprotocol/clientCapabilities":{}}}}'
```

With the flag off, `events/list` advertises webhook only and `events/stream`
returns `-32601` (method not found).

### `--feedback` — agent feedback

Adds `appwrite_send_feedback` to the hosted server's public tools. An agent calls it when a tool fails, misleads it or is missing, and the report is filed as an `mcp` conversation on Appwrite's `POST /v1/growth/conversations` with the caller's own OAuth token. It lands in the Help Scout feedback mailbox and the Discord feedback forum as `MCP: <kind> — <tool>`, sent as the signed-in user and limited per user by Appwrite. The stdio server never exposes it.

```bash
MCP_FEEDBACK=1 MCP_PUBLIC_URL=http://localhost:8000 \
  APPWRITE_ENDPOINT=https://cloud.appwrite.io/v1 \
  uv run mcp-server-appwrite --transport http
```

Verify: `tools/list` includes `appwrite_send_feedback`. Call it with a `kind`, `impact`, `task` and `description`, then look for the post in the feedback forum. Locally, `_APP_WEBHOOK_FEEDBACK` is empty, so the request succeeds but nothing is posted.
