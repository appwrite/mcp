# Rust runtime for Appwrite MCP

This is the first opt-in migration stage. With `MCP_RUST=1`, [rmcp 3.13](https://github.com/modelcontextprotocol/rust-sdk) and Tokio run stdio, including initialization, version negotiation, concurrent dispatch, cancellation and tool discovery. The two tool lists come from the configured operator at startup. Rust selects the appropriate list for each client's MCP Apps capabilities.

On both transports, Rust builds the search index from the actual SDK catalog and ranks matching tools outside the GIL. The index receives required argument names. Ranking receives argument keys only. Python still normalizes the query, formats matches and records search metrics. HTTP continues through the existing Starlette, OAuth and MCP middleware.

The stdio bridge dispatches calls and resources to the existing SDK handlers on their original asyncio loop. This keeps approvals, redaction, API calls, Zero state and resources together. It also retains CPython startup and memory costs, and adds a JSON conversion for handler calls. The session adapter supports reading handshake identity only. A new handler requiring outbound session methods or Python transport middleware must get explicit bridge support. Cancellation cannot undo an Appwrite write already in progress.

## Build and run

From the repository root with Rust stable and Python 3.12 or later installed, run the following.

```sh
uv sync --frozen --group e2e
uv pip install maturin==1.16.0 psutil==7.2.2
source .venv/bin/activate
maturin build --locked --release --manifest-path rust/Cargo.toml -i .venv/bin/python
uv pip install --reinstall rust/target/wheels/appwrite_mcp_core*.whl
MCP_RUST=1 python -m mcp_server_appwrite --transport stdio
```

For HTTP, supply the usual hosted configuration and run `MCP_RUST=1 python -m mcp_server_appwrite --transport http`. Remove the flag and restart to roll back. A fresh exact uv sync may remove the separately installed wheel. Reinstall it before enabling Rust. The default wheel and Docker image remain Python-only.

## Validation

```sh
cargo test --locked --manifest-path rust/Cargo.toml
cargo clippy --locked --manifest-path rust/Cargo.toml --all-features --all-targets -- -D warnings
bash rust/check.sh
MCP_RUST=1 python -m unittest discover -s tests/unit -v
MCP_RUST=1 python -m unittest discover -s tests/e2e -v
bash rust/bench.sh > /tmp/native.jsonl
python rust/report.py < /tmp/native.jsonl
```

The check compares 3,988 rendered searches over 795 API-key and 1,193 OAuth entries at the current lock, eight modern stdio messages in Zero mode, and 15 replay results on each transport. It exercises concurrent cancellation in a synthetic handler and runs the API-key stdio flows against a local test service. The [existing benchmark](../benchmarks/README.md) uses `--native` for this implementation. Its `--rust` option still runs the earlier restricted measurement slice.

## Loopback results

[Raw trials](../benchmarks/results/native.jsonl) were collected on a shared Linux host, Ubuntu 24.04.5, Xeon 6975P-C, eight visible logical CPUs, Python 3.12.3, Rust 1.100.0 and the committed dependency locks. The shared machine had no dedicated CPU reservation. Each process warmed each operation once. All trials used deterministic local Appwrite and embedding fixtures, docs enabled, no injected delay and the benchmark's fixed mix. Stdio ran 250 operations sequentially. HTTP ran 200 searches sequentially or 300 mixed operations with four workers. These are closed-loop comparisons at fixed concurrency. They measure neither production latency nor maximum sustainable arrival rate.

Each cell shows the mean of three optimized Python trials followed by the mean of three integrated Rust trials. All 7,500 measured operations completed without an unexpected error. The last column gives the paired change in p95 with an approximate two-sided 95% Student t interval (two degrees of freedom). With three pairs, treat these intervals as exploratory.

| Workload | Operations/s | CPU ms/op | p95 ms | Peak sampled RSS MiB | Δ p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| stdio discovery | 1,696 → 7,966 | 0.653 → 0.107 | 0.784 → 0.156 | 189 → 194 | −0.628 ± 0.159 |
| stdio search | 1,042 → 2,515 | 0.987 → 0.413 | 1.270 → 0.548 | 191 → 194 | −0.722 ± 0.182 |
| stdio mixed | 446 → 538 | 2.160 → 1.747 | 5.229 → 4.839 | 200 → 206 | −0.389 ± 0.172 |
| HTTP search | 416 → 655 | 1.950 → 1.083 | 2.666 → 1.834 | 197 → 202 | −0.832 ± 0.262 |
| HTTP mixed | 368 → 364 | 3.055 → 3.078 | 25.519 → 25.155 | 200 → 204 | −0.364 ± 0.995 |

Stdio mixed throughput rose 20.5% and CPU per operation fell 19.1%. HTTP search p95 fell 31.2%. Mixed HTTP throughput changed by −3.3 ± 31.6 operations/s and p99 rose from 71.8 to 81.5 ms (Δ +9.7 ± 34.7 ms). Neither establishes a reliable change. Mixed HTTP startup through initialization took 1.883 versus 1.849 seconds. The extra runtime increased sampled peak memory on both mixed workloads. No hosted infrastructure savings are established.

Keep the runtime opt-in. Before considering a hosted rollout, measure native HTTP dispatch with OAuth and telemetry enabled, repeat the [staging runs](../benchmarks/rmcp/README.md) with the integrated implementation, and test sustained open-loop saturation. The earlier Rust slice timings cannot substitute for these checks.
