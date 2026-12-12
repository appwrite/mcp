#!/usr/bin/env bash
# Alternate order across trials. Run from repository root.
set -euo pipefail
for trial in 1 2 3; do
  modes=("" "--native")
  if [[ $trial = 2 ]]; then modes=("--native" ""); fi
  for mode in "${modes[@]}"; do
    for workload in search tools/list mixed; do
      python benchmarks/run.py $mode --stdio --case "$workload" --count 250
    done
    python benchmarks/run.py $mode --case search --count 200
    python benchmarks/run.py $mode --case mixed --workers 4 --count 300
  done
done
