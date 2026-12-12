#!/usr/bin/env bash
# Run from repository root with the E2E venv active.
set -euo pipefail
base=${1:?Supply baseline src path}
opt=${2:?Supply 8301fb8 src path}
bench() {
    local build=$1
    shift
    case "$build" in
        baseline) python benchmarks/run.py --subset --baseline "$base" "$@" ;;
        optimized) python benchmarks/run.py --subset --optimized "$opt" "$@" ;;
        final) python benchmarks/run.py --subset "$@" ;;
        rust) python benchmarks/run.py --rust "$@" ;;
    esac
}
scratch=$(mktemp -d)
cleanup() {
    for file in "$scratch"/{baseline,optimized,final,rust}.json; do
        if [[ -f $file ]]; then rm "$file"; fi
    done
    rmdir "$scratch"
}
trap cleanup EXIT
for build in baseline optimized final rust; do
    bench "$build" --replay > "$scratch/$build.json"
done
python benchmarks/rmcp/check.py "$scratch"
for order in 'baseline optimized rust' 'rust baseline optimized' 'optimized rust baseline' 'final' 'final' 'final'; do
    for build in $order; do
        bench "$build" --workers 4 --count 800
    done
done
for build in baseline optimized final rust; do
    for name in search read tools/list; do
        bench "$build" --case "$name" --count 250
    done
    bench "$build" --workers 8 --count 1200 --rate 350
    bench "$build" --workers 8 --count 1000
done
