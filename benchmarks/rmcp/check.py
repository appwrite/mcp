"""Reject any difference except the implementation version on the selected requests."""

import json
import sys
from pathlib import Path


def load(name):
    results = json.loads((Path(sys.argv[1]) / f"{name}.json").read_text())
    if len(results) != 13:
        sys.exit("Incomplete replay")
    results[0]["serverInfo"].pop("version")
    for result in results[1:]:
        result["_meta"]["io.modelcontextprotocol/serverInfo"].pop("version")
    return results


base = load("baseline")
for build in ("optimized", "final", "rust"):
    for n, (x, y) in enumerate(zip(base, load(build), strict=True)):
        if x != y:
            sys.exit(
                f"{build} replay differs at {n}: {[k for k in set(x)|set(y) if x.get(k)!=y.get(k)]}"
            )
