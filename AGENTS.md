# AGENTS.md

Guidance for AI agents and human contributors working in this repository.

## What this repo is

`mcp-server-appwrite` is a [Model Context Protocol](https://modelcontextprotocol.io)
server for Appwrite. It exposes Appwrite's API to MCP clients as a small set of
operator-style tools, supporting two deployments from one executable:

- **Cloud (hosted HTTP):** an axum app that acts as an OAuth 2.1 Resource
  Server. It validates the client's bearer token and forwards it to the
  Appwrite REST API. Served primarily at `mcp.appwrite.io/`, with `/mcp` also
  available as a conventional alias.
- **Self-hosted (`stdio`):** runs locally and authenticates with a project API
  key (`APPWRITE_PROJECT_ID`, `APPWRITE_API_KEY`, `APPWRITE_ENDPOINT`, and
  optionally `APPWRITE_ENVIRONMENT_ID` for a project environment). Without
  credentials it offers Appwrite Zero.

Rust 1.100 (edition 2024) on `rmcp` and Tokio. PyPI wheels carry the standalone
executable, built with `maturin`.

## Architecture

Source lives in `src/`:

| File | Responsibility |
| --- | --- |
| `main.rs` | Entry point, CLI args, transport selection (`--transport stdio\|http`), the MCP `ServerHandler` and tool dispatch. |
| `auth.rs` | Hosted Streamable-HTTP transport: `/` plus the `/mcp` alias, the public `/docs/mcp`, bearer-token validation against the project's Appwrite authorization server, RFC 9728 protected-resource metadata, CORS, `/healthz`, graceful shutdown. |
| `catalog.rs` / `ranking.rs` | The internal tool catalog loaded from `generated/catalog.json`, and the `appwrite_search_tools` ranking over it. |
| `api.rs` | `appwrite_call_tool` / `appwrite_call_write_tool`: argument binding, write confirmation, the `reason` sent as `X-Appwrite-Reason`, approval by elicitation, per-call identity and region routing, calls through the Console SDK. |
| `result.rs` | Result shaping: secret redaction with fingerprints, usage series as a Prometheus matrix in `structuredContent`, stored results (stdio), binary reads, upload inputs. |
| `context.rs` | `appwrite_get_context` (workspace summary) and `appwrite_send_feedback` (HTTP only). |
| `zero.rs` | Appwrite Zero (stdio without credentials): create, inspect, extend and delete a temporary project, with loopback claim and preview links. |
| `docs.rs` | In-process semantic docs search (`appwrite_search_docs`) over the prebuilt index. |
| `views.rs` / `views/analytics.rs` | MCP Apps: `appwrite_show` and the view-only `appwrite_view_write`, served with `ui://appwrite/view` from `mcp_server_appwrite/assets/view.html` (plain JavaScript, no build step). See [docs/apps.md](docs/apps.md). |
| `events/` | MCP Events (behind `--events`, HTTP only): protocol methods, subscriptions as managed Appwrite webhooks, the sealed `mcp-subscription+jwe` envelope, webhook ingress at `/appwrite/webhooks/{id}`, signed delivery and push streams over Redis pub/sub. See [docs/events.md](docs/events.md). |
| `outbound.rs` | DNS-pinned client for callbacks and file imports, restricted to public addresses. |
| `telemetry.rs` | OpenTelemetry metrics (OTLP/HTTP) and Sentry. No-op unless configured and the transport is `http`. |
| `mcp_server_appwrite/data/` | Committed docs index artifact (`docs_index.npz`), embedded in the executable. |

`generated/` holds the reviewed operator contract (`catalog.json`), response
models (`models.rs`) and the event catalog. `scripts/catalog.mjs` rebuilds the
SDK-derived fields from the pinned `appwrite-console-unofficial` crate; see
[docs/catalog.md](docs/catalog.md). `scripts/index.rs` (`build-docs-index`)
rebuilds the docs index and requires `OPENAI_API_KEY`.

### Telemetry (metrics)

`telemetry.rs` emits OpenTelemetry metrics (prefixed `mcp.`) over OTLP/HTTP. It is a
no-op unless the transport is `http` and `OTEL_EXPORTER_OTLP_ENDPOINT` is set, so
`stdio` and unconfigured servers stay silent. In the cluster that endpoint is the
Alloy collector, which adds the `deployment.*` labels and forwards upstream. The
MCP dashboard lives in `appwrite-labs/monitoring` at `dashboards/Cloud/mcp.json`.
Labels are registered names or bounded stand-ins, never raw user input.

### Tool surface (key design point)

The server boots in a compact workflow: the client sees up to 6 tools
(`appwrite_get_context`, `appwrite_search_tools`, `appwrite_call_tool` for
reads, `appwrite_call_write_tool` for everything else, optionally
`appwrite_search_docs`, and on the hosted server `appwrite_send_feedback`), while
the full catalog (1,193 hosted routes, 795 over stdio) stays internal and is
searched at runtime. Mutating hidden tools run only through
`appwrite_call_write_tool` and require `confirm_write=true` and a one-line
`reason` (sent as `X-Appwrite-Reason`, recorded on the audit log), so each
exposed tool's annotations match every call it accepts. Deletes and paid writes
also wait for the user's approval when the client can show an elicitation form.
Over stdio, large outputs are stored as MCP resources and returned as a preview
plus a resource URI.

Hosts that render MCP Apps also see `appwrite_show`, whose result the host
renders as an interactive view (`ui://appwrite/view`), and the view can call
`appwrite_view_write`, which the model never sees. See [docs/apps.md](docs/apps.md).

## Local development

See [docs/development.md](docs/development.md) for running either transport
with Cargo or Docker Compose.

## Pre-PR checklist

Run these from the repository root. They mirror the `CI` workflow
(`.github/workflows/ci.yml`), which runs on every pull request and on pushes to
`main`.

```bash
node scripts/catalog.mjs --check
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo machete
cargo test --release --locked
docker build -t appwrite-mcp:ci .
```

The end-to-end tests under `tests/e2e/` start the real executable as a child
process and drive it over stdio and HTTP against loopback fixtures for Appwrite,
OAuth and OTLP. No credentials are needed. The push flow starts a local
`redis-server`, which must be on `PATH`. Prefer adding assertions to an existing
flow over adding unit tests; add a unit test only for what no e2e flow can reach.

The live storage smoke test creates and deletes **real** Appwrite resources. CI
runs it only for pushes and same-repository pull requests when the integration
credentials are set.

### If you change the docs index

```bash
OPENAI_API_KEY=sk-... cargo run --release --locked --bin build-docs-index
```

Commit the refreshed `src/mcp_server_appwrite/data/docs_index.npz`.

## Other workflows

- `publish.yml`: builds a wheel per platform and publishes to PyPI and the MCP Registry.
- `staging.yml` / `production.yml`: deployment (publishes images to Docker Hub).
- `update-docs-index.yml`: nightly docs index refresh, which cuts a patch release
  and deploys production when the index changed.
- `rust-quality.yml`: weekly binary size and mutation testing reports.

### Release metadata

Release versions come from Git tags in the form `vMAJOR.MINOR.PATCH` (for
example, `v0.8.8`). The publish and deployment workflows pass the tag to the
build as `PACKAGE_VERSION`, and `server.json` is rendered from
`server.template.json` before it is sent to the MCP Registry. Do not hand-edit a
version in `Cargo.toml` or `server.json`.

## Conventions

- Keep the exposed tool surface small. New Appwrite capabilities should flow
  through the operator catalog, not become top-level tools.
- New SDK methods enter the catalog through `scripts/catalog.mjs`; you generally
  don't hand-write tool definitions.
- Match existing style: `cargo fmt`, Clippy-clean, module docs explaining intent.
- Cover behavior with end-to-end flows under `tests/e2e/`.
