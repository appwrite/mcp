# AGENTS.md

What the code does not tell you. For running and testing, see
[docs/development.md](docs/development.md) and `.github/workflows/ci.yml`.

## Design intent

- Keep the exposed tool surface small. A new Appwrite capability belongs in the
  operator catalog, reached through `appwrite_search_tools` and the two call
  tools, not in a new top-level tool.
- The exposed tool names, their argument names and aliases, and the legacy CLI
  flags are a public contract with clients already in use. Do not rename or
  remove them.
- `generated/catalog.json` is a reviewed contract, not build output. Exposure,
  the read or write classification and which writes need approval are decided
  there by a person. Regenerate the SDK-derived fields with
  `node scripts/catalog.mjs` and review the diff; never hand-edit those fields.
- Rust assets still live under `src/mcp_server_appwrite/` because the docs
  workflow and published paths predate the port from Python. Leave them there
  unless you also move every reference.

## What merging does

- A merge to `main` deploys staging.
- The nightly docs workflow commits a refreshed index to `main`, cuts a patch
  release and deploys production from it, with no person involved. Anything on
  `main` can therefore reach production overnight.
- Versions come from Git tags (`vMAJOR.MINOR.PATCH`). Do not hand-edit a version
  in `Cargo.toml` or `server.json`.
- A published wheel cannot be withdrawn; a bad one needs a new release.

## Metrics are a contract

- The dashboard is in `appwrite-labs/monitoring` at `dashboards/Cloud/mcp.json`.
  It queries metrics by name and label, so renaming or dropping either breaks a
  panel without failing any test here. Check that file before changing
  `telemetry.rs`.
- In the cluster, metrics go to the Alloy collector, which adds the
  `deployment.*` labels. The server needs no credentials for it.
- A label is a registered name or a fixed stand-in. Never use caller input, even
  truncated, as a label value.

## Testing

- Cover a change by adding assertions to an existing flow under `tests/e2e/`.
  Add a unit test only for what no end-to-end flow can reach.
- The push flow starts a local `redis-server`, which must be on `PATH`.
- The live storage smoke test creates and deletes real Appwrite resources. CI
  runs it only on pushes and same-repository pull requests.
- Rebuilding the docs index needs `OPENAI_API_KEY`.
