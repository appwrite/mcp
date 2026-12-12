#!/usr/bin/env bash
# The fixture creates fresh, local credentials for every server process.
set -euo pipefail
baseline=${1:?pass the reference executable}
candidate=${2:-target/release/mcp-server-appwrite}
export OPENBLAS_NUM_THREADS=1
for trial in 1 2 3 4 5; do
    if ((trial % 2)); then order="python rust"; else order="rust python"; fi
    for build in $order; do
        binary="$baseline"
        if [[ $build == rust ]]; then binary="$candidate"; fi
        export BUILD="$build" TRIAL="$trial"
        BENCH_COUNT=1200 RATE=0 WORKERS=1,4,16,32 FIXTURE_MS=0 node tests/hosted.mjs "$binary"
        BENCH_COUNT=800 RATE=200 WORKERS=16 FIXTURE_MS=15 node tests/hosted.mjs "$binary"
    done
done
