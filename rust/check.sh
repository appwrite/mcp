#!/usr/bin/env bash
# Run from the repository root with the wheel installed.
set -euo pipefail
export PYTHON_DOTENV_DISABLED=1 OPENAI_API_KEY=""
out=$(mktemp -d)
trap 'rm -rf "$out"' EXIT
python rust/verify.py
python rust/cancellation.py
for transport in "" "--stdio"; do
  python benchmarks/run.py $transport --replay > "$out/reference"
  python benchmarks/run.py $transport --replay --native > "$out/native"
  python benchmarks/compare.py "$out/reference" "$out/native"
done
MCP_RUST=1 python -m unittest discover -s tests/e2e -p test_stdio.py -v
