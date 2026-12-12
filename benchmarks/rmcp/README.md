# Rust rewrite potential and staging evidence

**Keep Python with connection reuse for now.** Rust won the server-side experiment on throughput, CPU, RSS and startup. On a real staging read, most of the latency improvement was also available to Python by keeping the TCP/TLS connection open. There is substantial opportunity if server capacity or memory becomes the constraint. Neither was saturated in [production](../README.md).

## Real Appwrite API over stdio

The Appwrite CLI created a disposable Zero project in Frankfurt at the staging endpoint. All calls came from the M2 Pro machine using a short-lived project key. The server process included real API-key authentication and startup validation. No traffic was directed to the production MCP service. The test project was removed after testing and the CLI login restored.

[Read data](../results/staging-reads.jsonl) cover four balanced trial blocks. Each build ran in each position once. Each fresh process issued one untimed-for-distribution read, followed by 10 measured `appwrite_call_tool → storage_list_buckets` calls spaced at least 650 ms apart. Each call had to return exactly one fixture bucket with the same canonical JSON digest across implementations. Startup includes process launch, validation and MCP initialization. CPU includes the first read, excludes startup, and uses the server process only. RSS is sampled at trial end. No docs embedder was configured.

| Build | Warm p50 / p90 / p95 / p99 ms | Mean ms | CPU ms/read | Startup ms | RSS MiB |
|---|---|---:|---:|---:|---:|
| Original Python 2714fec | 187 / 218 / 232 / 341 | 174.2 | 19.51 | 1,622 | 237 |
| Python 8301fb8 | 173 / 213 / 228 / 233 | 167.5 | 21.91 | 1,261 | 131 |
| Final Python with pooled GET | 96 / 160 / 164 / 172 | 108.5 | 5.11 | 1,228 | 130 |
| Rust rmcp 3.13 slice | 97 / 134 / 136 / 155 | 95.9 | 1.05 | 319 | 18 |

Final Python cut median latency **48.8%** and p95 **29.4%** vs original. Relative to final Python, Rust's mean was **11.6% lower**, p95 **17.2% lower** and median **1.3% higher**. Forty warm observations per build yield a noisy p95 and a p99 equal to the maximum. The approximate paired 95% t intervals on block mean differences were 65.8 ±50.6 ms saved by final vs original, 59.0 ±35.5 ms saved vs 8301fb8, and **12.5 ±19.8 ms** saved by Rust vs final. The last interval includes zero. This does not establish a Rust latency win or statistical equivalence. CPU measurements also varied with machine load. See [stats.py](stats.py).

[Context data](../results/staging-context.jsonl) compare original and final Python in ABBA order. Two fresh processes each issued three `appwrite_get_context` calls at least 3 s apart. All eight probes succeeded and the complete payload matched on all 12 calls. Median after dropping each first call fell **1,584 → 495 ms (68.8%)**. Only four warm measurements per build. This is the API-key path. OAuth adds account and organization discovery. The Rust slice does not implement context.

### What changed after measuring Rust

The Console SDK opens and closes a Requests session on every call. A diagnostic pooled Python run indicated much of the WAN gap could be removed without a port. The final implementation in [read_client.py](../../src/mcp_server_appwrite/read_client.py) keeps a bounded per-worker HTTP adapter and creates a fresh session per ordinary GET. Request credentials, cookies and project headers stay local to each request. The transport preserves TLS verification, no redirects, SDK query flattening, warning behavior, status errors and typed parsing. It delegates writes, uploads, specialized response types, self-signed configuration and explicit content types to the original client. No response cache or retries were added. Zero's dynamically reconfigured client is unchanged.

This is a maintenance cost. Console SDK 0.22 lacks transport injection. Recheck the override when upgrading, and prefer an upstream transport hook when available. [Wire tests](../../tests/unit/test_read_client.py) compare SDK results, errors and query encoding, verify reuse across two identities without cookie or header transfer and test reconnect after server close. A long-lived worker keeps up to four origin pools with one idle connection each in the normal direct path. Short-lived probe threads benefit from reuse within a batch. Production idle expiry and proxy behavior may yield smaller gains. Monitor open descriptors, connection errors and 429s along with the [existing rollout criteria](../README.md#proposed-rollout-and-rollback).

## Same-workload HTTP comparison

[Original, indexed Python and Rust](../results/rmcp-http.jsonl) ran on a shared Linux host in rotating order. [Final Python](../results/final-http.jsonl) ran in a separate follow-up batch on the same host. Shared machine, same fixture generator and versions as the initial study, rustc 1.100.0 release build with Cargo.lock, two Tokio workers. Three process trials each, 800 requests per trial, four closed-loop clients. Intervals are approximate 95% trial-mean t intervals. End RSS includes warmup. Startup includes initialize and excludes Rust build-time generation.

| Build | Requests/s | CPU ms/request | p50 / p90 / p95 / p99 ms | Startup ms | RSS MiB |
|---|---:|---:|---|---:|---:|
| Original Python | 289 ±7 | 3.550 ±0.081 | 9.84 / 39.41 / 47.24 / 58.90 | 1,791 | 152 |
| Python 8301fb8 | 511 ±100 | 2.004 ±0.181 | 4.98 / 16.84 / 18.63 / 22.31 | 1,461 | 136 |
| Final Python | 519 ±38 | 2.012 ±0.124 | 4.77 / 16.68 / 18.55 / 21.51 | 1,409 | 136 |
| Rust | 1,174 ±30 | 0.316 ±0.019 | 2.64 / 6.48 / 7.35 / 9.03 | 15 | 14 |

**Rust vs final Python on the selected operations** — 2.26× throughput, 84.3% less server CPU, 60.4% lower p95, 89.4% less RSS. At 350 scheduled arrivals/s with eight workers, original Python accumulated a backlog (984 ms p95), indexed Python reached 9.38 ms, final Python 8.34 ms and Rust 1.86 ms. At eight closed-loop clients final Python and Rust reached 538 and 1,125/s. Across the single-case 250-request controls, final Python → Rust p95 was 2.50 → 0.83 ms search, 5.11 → 1.84 ms large reads and 1.46 → 0.87 ms listing. The same-host Python driver and fixture also consume CPU. There is no direct measure of maximum Rust capacity independent of that generator.

**Scope of the slice.** The [Rust code](src/main.rs) actually serves rmcp Streamable HTTP and stdio, executes indexed ranking with intent, exact/inflection and required-argument weights, formats results, validates typed bucket responses with Serde, and issues HTTP requests via reqwest. The [exporter](export.py) introspects the Python Console SDK at build time for 1,193 hosted and 795 stdio entries, tokens, parameter text, service information and schemas. It does not export query answers. The test replays 13 JSON-RPC results including both listings, initialization, six query phrases, a ~75 KB read, a confirmed fixture write and a refused mutation. [Comparison](check.py) requires identical parsed results except the implementation version. Rust's HTTP write path only accepts the fixed loopback fixture. The stdio path only reads staging.

The mix draws from weights 40 tools/list, 14 resources/list, 24 reads, 10 writes and 8 search, normalized over 96. This leaves out docs and context from the initial mix. Both sides use synthetic bearer verification and warm/default regional routing. The fixture closes connections (HTTP/1.0), so this experiment does not reward pooling. Rust skips the real OAuth middleware, OTLP, dynamic client rebinding, arbitrary schema execution, general redaction and full error handling. It implements neither the complete resource store nor Apps, Events, Zero, feedback, charts or all argument variants. Listing the same schemas is for measuring the wire format only. **Never ship or deploy this benchmark binary.**

For the broader Python mix with docs, context and routing misses, the [final repeat](../results/final-suite.jsonl) delivered **420 ±10 requests/s**, 2.67 CPU ms/request and 22.81 ms p95, vs original 269, 4.01 and 49.28. At 100 scheduled arrivals/s for 60 s the final build returned all 6,000 requests without errors, p95 6.55 ms and p99 17.86 ms. RSS went 197.56 → 199.88 MiB. The [initial study](../README.md) contains the original controls, peak traffic, profiles and rollout queries.

## How much could a full rewrite save?

The 6.37× ratio of CPU costs is an optimistic input for local computation. Assume a port preserves the same downstream behavior, and let f be the fraction of total latency spent on work accelerated by that ratio. The model gives `new / old = 1 − f + f / 6.37`. For **1%, 5%, 10% or 25%** accelerated shares, end-to-end reductions are **0.84%, 4.22%, 8.43% or 21.1%**. To reach a 20% end-to-end reduction, at least 23.7% of current wall time would have to accelerate that much. A complete port would need to add the features excluded above. Real f is unknown. These scenarios are sensitivity estimates, not a forecast or a bound on all possible implementations.

## Reproduction

From the repository root in Bash, using the same interpreter for all revisions. For a comparison with the first optimization, point the driver at the archived `src`. For the initial study's full suite, put a copy of benchmarks next to each archived src and link its mcp_server_appwrite directory as in the original instructions.

```bash
set -euo pipefail
out=$(mktemp -d)
mkdir "$out/base" "$out/opt"
git archive 2714fec src | tar -xf - -C "$out/base"
git archive 8301fb8 src | tar -xf - -C "$out/opt"
uv sync --locked --group e2e
source .venv/bin/activate
uv pip install psutil==7.2.2
python benchmarks/rmcp/export.py
cargo build --manifest-path benchmarks/rmcp/Cargo.toml --release --locked -j 3
bash benchmarks/rmcp/suite.sh "$out/base/src" "$out/opt/src" > "$out/http.jsonl"
bash benchmarks/suite.sh --quick > "$out/final.jsonl"
python benchmarks/run.py --workers 8 --count 6000 --rate 100 >> "$out/final.jsonl"
python benchmarks/summary.py benchmarks/results/before.jsonl "$out/final.jsonl"
python benchmarks/rmcp/stats.py  # summarize committed measurements
```

Only for an authorized disposable staging project. The CLI (28.17.0 here) changes its active account on Zero creation. Use a separate CLI home. These commands create exactly one test bucket, with a temporary key limited to reads for the benchmark subprocesses. No keys belong in the repository or benchmark output.

```bash
umask 077
mkdir "$out/live" "$out/cli-home"
(
  export HOME="$out/cli-home"
  cd "$out/live"
  appwrite zero --endpoint https://cloud.staging.appwrite.io/v1 --json > "$out/manifest"
  appwrite storage create-bucket --bucket-id perf --name 'MCP performance' --json >/dev/null
  appwrite project create-ephemeral-key --duration 1800 --scopes project.read \
    --scopes buckets.read --scopes databases.read --scopes users.read \
    --scopes functions.read --scopes sites.read --scopes analytics.read \
    --scopes messages.read --scopes teams.read --json --show-secrets > "$out/key"
)
(
  export APPWRITE_PROJECT_ID=$(jq -r .projectId "$out/manifest")
  export APPWRITE_API_KEY=$(jq -r .secret "$out/key")
  python benchmarks/rmcp/live.py "$out/base/src" "$out/opt/src"
  python benchmarks/rmcp/live.py "$out/base/src" "$out/opt/src" --context
)
(
  cd "$out/live"
  test "$(jq -r .projectId appwrite.config.json)" = "$(jq -r .projectId "$out/manifest")"
  HOME="$out/cli-home" appwrite zero delete --force
)
rm "$out/key" "$out/manifest"
```

Validation included 328 unit and 69 e2e passes, 30 full Python replay matches, 13 four-way subset matches, lint, formatting, Pyright, Cargo release build and Clippy, and Docker build. The standard integration run passed 10 and skipped 14. Separately, staging operator, TablesDB and locale smoke tests passed. The storage smoke test initially hit the one-bucket quota. After removing the fixture, it reached the preview step and returned 403 because Zero disallows image transformations. No plan upgrade was performed. Production rollout remains pending.
