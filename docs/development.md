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
> set `SENTRY_ENVIRONMENT`. Compose defaults it to `development`.
> Hosted operator calls report connection failures, upstream 5xx responses and
> SDK model mismatches. Events use fixed messages and omit request arguments
> and upstream error bodies. Stdio does not initialize Sentry.

> MCP Events seals each subscription into its Appwrite webhook as a
> [`mcp-subscription+jwe`](https://github.com/ChiragAgg5k/mcp-event-subscriptions/blob/main/profiles/encrypted-envelope.md)
> envelope, with the keys in `MCP_EVENTS_SEALING_KEYS` (`<id>:<base64 of 32
> random bytes>`, comma separated, first one active). Generate a key with
> `openssl rand -base64 32`. To rotate, add the new key last and roll that out,
> then move it first, then remove the old one 25 hours after that reached every
> replica (see "Key rotation" in [events.md](events.md)).

> MCP Events push delivery routes events between replicas
> through a Redis-protocol server (Dragonfly in the cluster) at
> `MCP_EVENTS_REDIS_URL`. Compose runs Dragonfly and points the server at it; see [events.md](events.md#push-delivery).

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

## Hosted skill metrics

With an OTLP endpoint configured, the HTTP server exports `mcp.skills.served`
(`mcp_skills_served_total` in Prometheus). Each successful response counts once.
The `client_id` label uses the same client allowlist as tool calls. A recognized
MCP client name takes priority. If it is missing or unrecognized, skill metrics
use a recognized HTTP User-Agent. Raw names and headers stay out of the labels.

| `operation` | What counts | `skill_name` |
| --- | --- | --- |
| `list` | One `skills/list` response, regardless of how many skills it contains | Omitted |
| `get` | One manifest returned by `skills/get` | Bundled skill name |
| `read` | One `SKILL.md` file returned by `resources/read` | Bundled skill name |

Clients can read a skill directly from the list, prefetch files or reuse a cached
copy. Only the client can tell whether it activated a skill. For requests that
failed, check `mcp.messages.received` by `msg_type` and `outcome`. The
`resources/read` message count includes other resources too. Stdio emits no metrics.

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

### Live storage smoke test

CI runs this test on same-repository pull requests and pushes to main when
`APPWRITE_ENDPOINT`, `APPWRITE_PROJECT_ID` and `APPWRITE_API_KEY` are all set.
Use a dedicated integration project with bucket and file permissions. The test
creates a uniquely named bucket, uploads and reads a small file, then removes
the file and bucket. The default suite exercises the same flow on loopback.

```bash
cargo test --release --locked --test e2e stdio::storage::live_storage -- --ignored --exact
```

### Rust quality checks

CI requires Cargo Machete alongside formatting, Clippy, tests and Docker.
Additional Clippy diagnostics and LLVM line coverage appear in the job
summaries. Coverage excludes generated sources and test fixtures.
The hosted tests signal the server to exit on Unix so LLVM can write its profile.

```bash
cargo install --locked cargo-machete@0.10.1 cargo-llvm-cov@0.9.4
rustup component add llvm-tools-preview
cargo machete
cargo tree --locked -d --depth 0
cargo llvm-cov --locked --ignore-filename-regex '(^|/)(generated|tests)/'
```

The **Rust quality reports** workflow runs weekly and on manual dispatch.
Cargo Bloat reports release binary size by crate. Cargo Mutants runs one of
12 rotating groups across the operator, results, context and Zero modules.
Review surviving mutations in the job summary to identify missing assertions.
These scheduled jobs run separately from pull request checks.

```bash
cargo install --locked cargo-bloat@0.12.1 cargo-mutants@27.1.0
cargo bloat --release --locked --bin mcp-server-appwrite --crates
cargo mutants --file src/api.rs --file src/result.rs --file src/context.rs --file src/zero.rs --shard 0/12 --jobs 2 -- --locked
```

## Debugging

Run the MCP Inspector against a server:

```bash
npx @modelcontextprotocol/inspector
```

To debug the hosted transport, point it at `https://mcp.appwrite.io/` and
complete the OAuth flow when prompted. For self-hosted, start the Inspector in
stdio mode with `cargo run --locked --release` as the command and the `APPWRITE_*`
env vars above.
