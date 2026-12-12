#!/usr/bin/env bash
# Run in a synced venv with psutil. Each line is a separate fresh process.
set -euo pipefail
bench() { python benchmarks/run.py "$@"; }
for trial in 1 2 3; do
    bench --case search --count 120
    bench --case context --delay 25 --count 14
    bench --case mixed --workers 4 --count 500
    bench --case tools/list --no-docs --count 100
done
if [[ ${1:-} == --quick ]]; then exit 0; fi
bench --case search --stdio --count 100
bench --case read --stdio --count 100
bench --case read --alloc --count 60
bench --case search --alloc --count 50
for workers in 1 8 16; do bench --workers "$workers" --count 500; done
bench --workers 8 --count 1200 --rate 100
for name in initialize tools/list read write docs context; do bench --case "$name" --count 100; done
bench --workers 8 --count 1500 --rate 350
bench --workers 8 --count 6000 --rate 100
