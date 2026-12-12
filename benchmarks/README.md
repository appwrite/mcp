# Appwrite MCP performance

The standalone Rust candidate uses rmcp for both transports and the generated
Console Rust SDK. Its baseline is the optimized server at commit
`85b11af67544dbe2609ab739f7d341e6cdffcf94`, with the optional native module
disabled. The earlier optimization study and Python reproduction instructions
are preserved below. Run the historical commands in the pinned checkout.

## Hosted HTTP and stdio on Linux

Five alternating pairs on shared Linux x86-64, CPU affinity limited to four logical CPUs for client, fixtures and server together. Same optimized Python reference and standalone Rust candidate with region caching. Each value is the median across five runs. Signed OAuth requests, loopback Appwrite and embedding fixtures, metrics enabled for HTTP. The hosted mix was 40% tools/list, 14% resources/list, 33% storage reads, 11% tool search and 2% docs search.

At **200 scheduled requests/s**, with 16 clients and 15 ms added per fixture call, both implementations sustained about 199 requests/s. Each trial scheduled 800 requests. Latency includes waiting from the scheduled arrival.

| Metric | Python | Rust | Reduction |
|---|---:|---:|---:|
| p50 (ms) | 2.321 | 0.924 | 60.2% |
| p90 (ms) | 18.901 | 16.378 | 13.3% |
| p95 (ms) | 19.602 | 16.877 | 13.9% |
| p99 (ms) | 23.871 | 21.061 | 11.8% |
| Process CPU (ms/request) | 1.988 | 0.450 | 77.4% |
| Sampled peak RSS (MiB) | 228.05 | 157.11 | 31.1% |
| End RSS (MiB) | 228.05 | 157.07 | 31.1% |
| Launch to health (ms) | 1935 | 317 | 83.6% |

An earlier Rust build repeated the region lookup and had **32.09 ms p95** in the paced test. Restoring five-minute region caching reduced this to **16.88 ms**. Repeated reads of one project favor a warm cache. Verify the hit rate and latency for distinct projects during canary.

Closed-loop tests used 1,200 operations per concurrency level with no added delay. They measure short-run capacity and can understate queueing at overload.

| Transport / workers | Python ops/s | Rust ops/s | p95 ms (Python → Rust) | CPU ms/op (Python → Rust) | Peak MiB (Python → Rust) |
|---|---:|---:|---:|---:|---:|
| HTTP / 1 | 420 | 1148 | 3.29 → 1.16 | 1.792 → 0.383 | 227 → 157 |
| HTTP / 4 | 510 | 2635 | 15.03 → 3.43 | 2.092 → 0.333 | 228 → 157 |
| HTTP / 16 | 576 | 3695 | 50.36 → 8.79 | 1.842 → 0.292 | 231 → 158 |
| HTTP / 32 | 594 | 4225 | 82.03 → 14.22 | 1.792 → 0.275 | 235 → 161 |
| stdio / 1 | 437 | 1196 | 4.76 → 2.03 | 2.233 → 0.675 | 200 → 169 |

The rerun recorded zero harness errors across 68,000 operations. These figures describe a development build with incomplete feature parity. Repeat on the final commit. Production savings depend on downstream latency, project mix, pod limits and autoscaling.

A [two-minute follow-up](results/standalone-sustained.jsonl) used the build
with event support compiled in and the feature off. At 500 scheduled requests/s
with 32 workers and 15 ms per downstream call, it completed 60,000 operations
with no errors. p50/p90/p95/p99 measured 0.37/16.05/16.39/20.68 ms. CPU averaged
0.411 ms/request. Warm, peak and ending RSS were 157.25/158.69/122.04 MiB.
One short run cannot establish long-term memory stability.

### Uncertainty

The [Linux trial records](results/standalone-linux.jsonl) cover five paired
trials per setting. The [first run](results/standalone-linux-pre-cache.jsonl)
records the region lookup regression. For the paced case the mean within-pair
p95 reduction was 2.719 ms, sample SD 0.269 ms, approximate 95% confidence
interval 2.385–3.053 ms. CPU fell by 1.547 ms/request (1.522–1.573), and peak
sampled RSS fell by 70.97 MiB (70.70–71.25). These intervals assume independent
paired differences with approximately normal errors. Five pairs on one shared
machine cannot quantify variation across hosts or production traffic.

### Reproduce hosted HTTP

The test host ran Ubuntu 24.04.5 x86-64, Xeon 6975P, Rust 1.100.0,
Node 22.23.5 and CPython 3.12.3. Run in a clean checkout on Linux, with
logical CPUs 2–5 available. The process under test receives a fixture-only
environment. The client starts a fresh local issuer and ephemeral HTTP
listeners. The reference checkout is needed only for comparisons.

```sh
cargo build --locked --release
ref="$(mktemp -d)"
git archive 85b11af67544dbe2609ab739f7d341e6cdffcf94 | tar -xf - -C "$ref"
(cd "$ref" && uv sync --frozen --python 3.12.3)
taskset -c 2-5 benchmarks/paired.sh "$ref/.venv/bin/mcp-server-appwrite" > paired.jsonl
node benchmarks/report.mjs paired.jsonl
node benchmarks/report.mjs benchmarks/results/standalone-linux.jsonl
node benchmarks/replay.mjs
TEST_EVENTS=1 node tests/hosted.mjs
BUILD=rust TRIAL=1 BENCH_COUNT=60000 RATE=500 WORKERS=32 FIXTURE_MS=15 \
  taskset -c 2-5 node tests/hosted.mjs target/release/mcp-server-appwrite
```

The events flow needs redis-server on PATH. The hosted runner warms 100
operations before the measured interval. Closed-loop levels share a process
and the paced test gets a new one. RSS is sampled every 50 ms plus interval
endpoints, so true peaks may be higher. CPU uses process user and system ticks
from Linux procfs. Launch time covers process creation through the first health
poll, with 100 ms polling resolution. The client measures latency from the
scheduled time at fixed rates, retaining queued arrivals. For saturation tests
raise RATE and watch tail latency and failures alongside achieved throughput.
Run each setting in a fresh process. Stop before the load generator saturates.

## Earlier Python optimization study

The [hybrid runtime](https://github.com/appwrite/mcp/tree/85b11af67544dbe2609ab739f7d341e6cdffcf94/rust)
and [Rust slice](https://github.com/appwrite/mcp/tree/85b11af67544dbe2609ab739f7d341e6cdffcf94/benchmarks/rmcp)
were intermediate experiments. The original measurements below predate the
standalone migration.

The initial study below compares the original commit to the **first Python optimization** (`8301fb8`). Its speedups are loopback measurements. No production changes or production load tests were made.

## Measurements

The remote baseline was commit `2714fecebb21667e8b9e0f3f67d94712de7b6453`. Both versions used the same locked environment and harness. Three fresh trials per main case, means of nearest-rank trial percentiles in milliseconds. Intervals are approximate 95% Student t intervals across trials (df 2). Small samples, fixed order and shared hardware limit inference. See [original](results/before.jsonl), [candidate](results/after.jsonl) in suite order and `summary.py` for standard deviations.

| Case | p50 / p90 / p95 / p99 before | After | Requests/s before → after | CPU ms/request before → after |
|---|---|---|---|---|
| HTTP search | 11.29 / 34.10 / 34.51 / 35.94 | 1.97 / 2.41 / 2.62 / 3.24 | 55.63 ±0.68 → 489.17 ±44.40 | 17.36 ±0.24 → 1.58 ±0.21 |
| Context, 25 ms per API request | 345.81 / 346.65 / 347.03 / 347.03 | 191.16 / 192.25 / 192.80 / 192.80 | 2.89 → 5.22 | 14.52 ±1.02 → 16.43 ±1.78 |
| Mixed, 4 workers | 8.17 / 34.49 / 49.28 / 105.34 | 4.46 / 21.19 / 23.77 / 58.09 | 269.06 ±9.79 → 406.53 ±30.15 | 4.01 ±0.14 → 2.75 ±0.13 |
| Listing, docs disabled | 1.15 / 1.45 / 1.58 / 1.92 | 1.09 / 1.42 / 1.50 / 1.66 | 818 ±162 → 843 ±109 | 0.80 → 0.77 |

Search p95 fell **92.4%**, context p50 **44.7%**. Mixed throughput rose **51.1%**, p95 fell **51.8%**, CPU fell **31.4%** (~249 → 364 requests per server CPU-second). Context used ~13% more CPU. With zero injected delay context median went from 15.72 to 16.07 ms. The benefit depends on independent API latency. No change to the number of probes or authorization checks.

* Startup through first initialize without docs fell from 1,682 ±38 to 1,419 ±71 ms (15.7%). End RSS fell 148.34 → 133.35 MiB. With docs, mixed startup was 1,681 → 1,729 ms and end RSS rose 198.36 → 199.92 MiB. The catalog index trades memory and construction cost for repeated work. Tracemalloc peak above warm state rose from 272 to 283 kB on search, 485 to 486 kB on reads. This is live traced Python memory, excluding native allocations.
* Stdio search p95 fell 22.08 → 1.60 ms. A large read plus resources/read took 4.95 → 4.80 ms p95. The retained-result store increased RSS ~8 MiB over 100 reads. Stdio tests serialize requests. HTTP returns full bodies directly.
* Mixed capacity at 1/4/8/16 clients went 230/269/272/279 → 319/407/412/419 requests/s. At 16, p99 was 351 → 172 ms. Closed-loop numbers describe capacity. Fixed arrivals at 350/s with 8 workers yielded 281 → 350/s, scheduled p95 1,017 → 42.9 ms. Those latencies include backlog.
* **Counterevidence.** One remote pass saw initialize/list/read/write p95 rise 1.73/1.34/6.27/4.32 → 2.30/1.94/7.85/4.52 ms as host load rose. Docs p95 was 4.47 → 4.27 ms. Two alternating Mac trials per version (original, final, final, original), warm region, showed initialize/list/read p95 1.41/1.10/4.90 → 1.41/1.06/5.11 ms. Read p99 increased 5.59 → 6.17 ms with identical 2.82 CPU ms. Treat individual read tails as unresolved. A separate 40/s warm-region mixed run with 25 ms delay gave p95 64.9 → 52.9 and p99 429 → 193 ms. This simulates network wait. It does not measure Appwrite Cloud.

## Attribution and language decision

The HTTP app binds identity, validates OAuth in an AnyIO worker, and routes via MCP 2.3.0's StreamableHTTPSessionManager. Modern per-message requests use handle_modern_request. Legacy stateless POSTs create a transport and dispatcher. Handler timers start inside the MCP callback. The catalog and public schemas are built once. Hosted operator calls run in AnyIO workers, stdio dispatches synchronously. Project routing can add a console lookup. Console SDK 0.22.0 uses requests.request, which constructs and closes a Session per call, then validates typed results. No attempt was made to share authenticated headers, cookies or sessions across callers. The SDK has no explicit timeout on this path. Client cancellation does not guarantee termination of a blocking read.

[Search](results/search.svg) · [large read](results/read.svg) · [context including idle](results/context.svg) · [mixed](results/mixed.svg). These are cropped py-spy dispatch stacks, hiding frames below 1.5%. Samples include callees. 434 of 451 search dispatch samples included scoring. The index groups distinct catalog words by the minimum shared prefix and still checks the exact inflection rule. Each term scores once, exact ahead of inflected. Full-name substring matches, service hints, mutation policy and stable tie ordering remain. No user text is retained.

[Original](results/original-phases.jsonl) and [final](results/final-phases.jsonl) Mac diagnostics give count, mean and maximum inclusive milliseconds. Startup registration cost ~164 ms, index load ~175 ms. Search ranking fell from 13.59 to 0.40 ms. Warm synthetic RS256 verification including dispatch averaged 0.245 ms over 1,000 calls. In a serial warm read the SDK HTTP call averaged 1.12 ms, Pydantic response parsing 0.15, redaction 0.64, JSON formatting 0.21, hosted preview check <0.001 and three telemetry hooks ~0.10 combined. Total public execution averaged 2.44 ms. The rest of the 3.62 ms client median includes scheduling, MCP, transport and client costs. Means and medians are not additive. GC saw 29 collections averaging 0.26 ms including setup. At 12 workers mean worker dispatch wait fell 7.49 → 4.65 ms, maximum 42.2 → 15.0. This includes scheduling and contention, with no evidence to isolate GIL or pool saturation. Ranking docs uses the existing NumPy matrix and sort. Remote embedding delay is unknown.

One focused warm context does four prerequisite reads and eight independent service reads. The candidate runs at most one four-worker batch per process with per-task context copies. Contending calls retain the serial path. Results and partial errors follow declaration order. With equal waits the warm critical path drops from 12 to 6 waits (2× ceiling). Uncached routing adds one each (13/7). This is an overlap gain that either language can achieve.

For a removable fraction f, the Amdahl limit is 1/(1−f). For the 2.44 ms isolated public read, removing **all** SDK HTTP time, response parsing, redaction or JSON individually caps improvement at ~1.84/1.07/1.35/1.10× respectively. Roughly 0.10 ms of hooks on a ~3.6 ms path caps that gain near 1.03×. Eliminating 0.40 ms of remaining ranking from a 1.43 ms local search is at most ~1.39×. If 90% of a production request is remote, even zero local cost caps it at 1.11×. At 50% the limit is 2×. Production lacks the split to pick either scenario.

| Option | Evidence and consequence |
|---|---|
| Optimized Python | Measured above. Preserves generated schemas, transports, Python SDK updates, docs artifact and deployment pipeline. |
| Native ranking extension | At most the residual ranking gain above. Adds native wheel/ABI builds and parity maintenance for a small slice. No residual compute hotspot justified that cost. |
| Full rmcp/Tokio port | Reviewed [rmcp 3.13.0 source](https://github.com/modelcontextprotocol/rust-sdk/tree/0bc8613/crates/rmcp/src), including model.rs, handler/server.rs, service.rs and transport/streamable_http_server/tower.rs. Supports 2026-07-28, InputRequiredResult, stateless HTTP, stdio, cancellation tokens and custom request hooks with dedicated protocol tests. These are credible building blocks. Console SDK introspection, auth and region policy, redaction, NumPy index parity, Apps, signed Events delivery and OTLP compatibility still need implementations and release validation. No evidence a language change fixes downstream waits. The follow-up measures startup, RSS, tails and throughput for the implemented slice. |

Infrastructure savings depend on deployment size and request mix.

## Saturation, correctness and reproduction

At 100 scheduled arrivals/s for 60 s both versions completed 6,000 requests without errors. p95 went 24.26 → 8.01 ms, p99 41.13 → 18.72 ms. RSS start/peak/end went 196.29/200.15/200.15 → 197.44/200.21/200.19 MiB. This short soak cannot rule out slow growth. At [550/s](results/overload.jsonl) the candidate completed 384/s with 1.81 s p95 including queue delay. The generator drained the backlog. No measured run returned unexpected errors. A local load generator sharing the host can itself saturate.

Remote environment was Ubuntu 24.04.5, Xeon 6975P-C, 8 visible CPUs, shared host, no benchmark CPU quota or affinity, Python 3.13.18, uv 0.13.8. The image targets 3.12. Secondary diagnostics used Apple M2 Pro, arm64 macOS, Python 3.13.12, uv 0.12.19. Use the same interpreter for both checkouts. Parent driver and threaded HTTP fixture run outside the server process. CPU is child user+system time, RSS sampled every 50 ms plus endpoints. Peak excludes startup. Startup includes imports, registration, startup checks, the HTTP client setup and initial handshake. The OS page cache is not flushed. Each trial starts a fresh process, warms each selected case once, and reuses a single HTTPX connection pool. SDK requests have separate sessions. OpenBLAS is limited to one thread. The e2e verifier accepts synthetic identities, OTLP exports to the e2e sink, docs use the real index with a fixed 1536-dimensional query vector. Stdio uses a fixture key.

Seed 42 samples 40% tools/list, 14% resources/list, 24% large reads (80 buckets), 10% fixture-only creates, 8% six rotating search phrases, 2% focused context and 2% docs. Weights approximate the measured message split with context and docs oversampled. Apps, events, failures, public docs traffic and the discovery-heavy peak mix are not represented by this aggregate. The primary fixture omits region to exercise routing misses. `--warm-region` returns the default region for caching. `--delay` sleeps per downstream request, not per MCP request. With `--rate`, latency runs from intended arrival even when workers queue. Without it, latency starts at worker dispatch. JSON arrays give p50/p90/p95/p99 in ms, RSS in MiB at start/peak/end. Primary JSONL files predate added configuration fields. Use suite.sh line order.

The original and candidate each replayed 15 results per transport, including discovery, successful calls, refusal of a write on the read surface, search variants and stdio resource retrieval. All 30 matched after normalizing fixture ports and generated resource UUIDs. The existing suites exercise auth, cancellation notification acknowledgement, headers, writes, redaction, event streams and Apps. New coverage blocks a service probe while another completes and a concurrent request uses a different environment, checks partial failures and ordering, verifies subsecond bounds and confirms disabled docs leave vectors unloaded. This is sampled equivalence, not proof for every operation. Unit 326 passed, e2e 69 passed, integration 10 passed and 14 skipped. Ruff, Black, Pyright and Docker build passed.

Run in Bash from the candidate repository. The current checkout runs the final implementation. To reproduce this first study exactly, also extract 8301fb8 and use its source for the after run as described in the follow-up. The archive approach uses one installed version for both replays so that build metadata matches. The measured remote run used the same detached checkout before and after applying the source patch.

```bash
set -euo pipefail
uv sync --locked --group e2e
source .venv/bin/activate
uv pip install psutil==7.2.2 py-spy==0.4.4
out=$(mktemp -d)
mkdir "$out/base"
git archive 2714fecebb21667e8b9e0f3f67d94712de7b6453 src | tar -xf - -C "$out/base"
ln -s "$PWD/tests" "$out/base/tests"
cp -R benchmarks "$out/base/"
ln -s ../src/mcp_server_appwrite "$out/base/benchmarks/mcp_server_appwrite"
for v in before after; do
  root=$PWD
  if [[ $v == before ]]; then root=$out/base; fi
  (cd "$root"
   python benchmarks/run.py --replay > "$out/$v.http"
   python benchmarks/run.py --replay --stdio > "$out/$v.stdio"
   bash benchmarks/suite.sh > "$out/$v.jsonl")
done
for t in http stdio; do python benchmarks/compare.py "$out/before.$t" "$out/after.$t"; done
python benchmarks/summary.py "$out/before.jsonl" "$out/after.jsonl"
python benchmarks/run.py --rate 550 --workers 8 --count 2500
python benchmarks/phases.py

# Run each diagnostic from the desired root, with the same activated venv.
python benchmarks/run.py --warm-region --delay 25 --workers 8 --rate 40 --count 800
for name in initialize tools/list read; do
  python benchmarks/run.py --warm-region --case "$name" --count 400
done
for name in search read; do
  python benchmarks/run.py --phases --case "$name" --warm-region --count 200
done
python benchmarks/run.py --phases --case context --warm-region --delay 25 --count 10
python benchmarks/run.py --phases --warm-region --workers 12 --count 800
python benchmarks/run.py --flame "$out/search.svg" --case search --count 250
python benchmarks/run.py --flame "$out/read.svg" --case read --count 800
python benchmarks/run.py --flame "$out/context.svg" --case context --delay 25 --count 15
python benchmarks/run.py --flame "$out/mixed.svg" --workers 12 --count 1400
```

For CI use `bash benchmarks/suite.sh --quick` on both revisions with a dedicated runner. The summary exits nonzero for unexpected errors or >25% regressions in search CPU, context p95, mixed CPU or docs-disabled startup. Replay and check the raw trials before attributing a failure. Never benchmark live endpoints with this harness.

## Proposed rollout and rollback

1. Run the existing live integration suite against a disposable authorized staging project. Measure cold JWKS, regional fan-out, 429s and large reads there. Check OTLP series count and histogram bounds. Compare representative contexts with service access denied and multiple projects.
2. With deployment approval, route 5% to a separate candidate for at least 24h and 30 context calls. Then 25%, 50%, 100%, allowing a peak window and ≥100 contexts per larger step. Preserve the previous immutable image and capacity. No state migration.
3. Stop immediately for auth, redaction, write, cancellation or response regressions. Revert traffic to the previous image if matched read/write mean or comparable tail rises >10%, errors rise >0.5 percentage points, RSS rises >10%, or downstream throttling grows for two consecutive adequately sampled windows. Require search mean ≥50% lower and context mean ≥15% lower with comparable mix before declaring success. Watch for additional series cost and service probe bursts. Do not compare subsecond quantiles against pre-change bucket interpolation.
