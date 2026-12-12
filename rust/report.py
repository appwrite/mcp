"""Summarize paired trial data emitted by bench.sh. Input order defines pairs."""

import json
import sys
from collections import defaultdict
from statistics import mean, stdev

groups = defaultdict(lambda: defaultdict(list))
for line in sys.stdin:
    row = json.loads(line)
    assert row["errors"] == 0
    groups[row["transport"], row["case"]][row["build"]].append(row)

for group, runs in groups.items():
    print(*group)
    for metric, field in {
        "rps": lambda r: r["rps"],
        "cpu ms": lambda r: r["cpu_ms"],
        "p95 ms": lambda r: r["ms"][2],
        "p99 ms": lambda r: r["ms"][3],
        "peak MiB": lambda r: r["rss_mib"][1],
        "start ms": lambda r: r["startup_ms"],
    }.items():
        a, b = ([field(r) for r in runs[key]] for key in ("final", "native"))
        assert len(a) == len(b) == 3
        delta = [y - x for x, y in zip(a, b, strict=True)]
        radius = 4.303 * stdev(delta) / 3**0.5
        print(
            f"{metric}: {mean(a):.3f} -> {mean(b):.3f} ({mean(delta)/mean(a):+.1%}), Δ {mean(delta):+.3f} ± {radius:.3f}"
        )
