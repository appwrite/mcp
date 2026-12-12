# Local development

Install Rust 1.100 with rustfmt and Clippy. The catalog check also uses
Node.js 22. Install Redis for the push test with `brew install redis` on macOS
or `sudo apt-get install redis-server` on Ubuntu.

## Transports at a glance

| Transport | Auth | Use case |
| --- | --- | --- |
| `http` (hosted) | OAuth 2.1 bearer token | Cloud / production parity |
| `stdio` (self-hosted) | Project API key | Local self-hosted dev |

## Run the server

**Docker Compose** — hosted HTTP/OAuth transport, endpoint at
`http://localhost:8000/` (default `MCP_PUBLIC_URL=http://localhost:8000`;
`/mcp` is also supported):

```bash
docker compose up --build
```

> To enable docs search locally, set `OPENAI_API_KEY` in your shell or `.env`
> before running Compose.

> To enable hosted HTTP error monitoring locally, set `SENTRY_DSN`. You can also
> set `SENTRY_ENVIRONMENT`; Compose defaults it to `development`.

> MCP Events seals each subscription into its Appwrite webhook as a
> [`mcp-subscription+jwe`](https://github.com/ChiragAgg5k/mcp-event-subscriptions/blob/main/profiles/encrypted-envelope.md)
> envelope, with the keys in `MCP_EVENTS_SEALING_KEYS` (`<id>:<base64 of 32
> random bytes>`, comma separated, first one active). Generate a key with
> `openssl rand -base64 32`. To rotate, add the new key last and roll that out,
> then move it first, then remove the old one 25 hours after that reached every
> replica (see "Key rotation" in [events.md](events.md)).

> MCP Events push delivery (`--events-push`) routes events between replicas
> through a Redis-protocol server (Dragonfly in the cluster) at
> `MCP_EVENTS_REDIS_URL`. Compose runs Dragonfly and points the server at it; see [flags.md](flags.md#--events-push--push-delivery).

**Hosted HTTP with Cargo**

```bash
MCP_PUBLIC_URL=http://localhost:8000 APPWRITE_ENDPOINT=https://cloud.appwrite.io/v1 \
  cargo run --locked --release -- --transport http
```

**Self-hosted stdio with Cargo**

```bash
APPWRITE_ENDPOINT=http://localhost:9501/v1 \
APPWRITE_PROJECT_ID=<YOUR_PROJECT_ID> \
APPWRITE_API_KEY=<YOUR_API_KEY> \
  cargo run --locked --release
```

## Testing

Run the same checks as CI from the repository root.

```bash
node scripts/catalog.mjs --check
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --release --locked
docker build -t appwrite-mcp:ci .
```

Cargo builds the real server executable for the [end-to-end tests](../tests/e2e).
They start isolated child processes and use loopback fixtures for Appwrite,
OAuth discovery, signing keys and OTLP. No cloud credentials are required.
The push test starts and stops its own local Redis process.

To run just one group, use `cargo test --locked --test e2e stdio::` for API-key
and Zero sessions or `cargo test --locked --test e2e hosted::` for HTTP.

## Debugging

Run the MCP Inspector against a server:

```bash
npx @modelcontextprotocol/inspector
```

To debug the hosted transport, point it at `https://mcp.appwrite.io/` and
complete the OAuth flow when prompted. For self-hosted, start the Inspector in
stdio mode with `cargo run --locked --release` as the command and the `APPWRITE_*`
env vars above.
