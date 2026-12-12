"""Summarize live trial blocks and the three repeated HTTP runs."""

import json
import math
import statistics as stats
from pathlib import Path

RESULTS = Path(__file__).resolve().parents[1] / "results"


def read(name):
    return [
        json.loads(row) for row in (RESULTS / f"{name}.jsonl").read_text().splitlines()
    ]


def interval(values, critical):
    return f"{stats.mean(values):.3f} ± {critical * stats.stdev(values) / math.sqrt(len(values)):.3f}"


if __name__ == "__main__":
    live = read("staging-reads")
    http = read("rmcp-http") + read("final-http")
    means = {}
    for build in ("baseline", "optimized", "final", "rust"):
        trials = [r for r in live if r["build"] == build]
        means[build] = [stats.mean(r["ms"]) for r in trials]
        values = sorted(ms for r in trials for ms in r["ms"])
        print(
            build,
            "staging p50/90/95/99",
            stats.median(values),
            *[values[math.ceil(q * len(values)) - 1] for q in (0.90, 0.95, 0.99)],
        )
        for k in ("cpu_ms", "rss_mib", "startup_ms"):
            print(k, interval([r[k] for r in trials], 3.182))
        rows = [r for r in http if r["build"] == build and r["workers"] == 4]
        if len(rows) != 3 or len(trials) != 4:
            raise ValueError("Incomplete trials")
        print(build, "HTTP")
        for k in ("cpu_ms", "rps", "startup_ms"):
            print(k, interval([r[k] for r in rows], 4.303))
        print("p95", interval([r["ms"][2] for r in rows], 4.303))
    for a, b in (("baseline", "final"), ("optimized", "final"), ("final", "rust")):
        print(
            a,
            "minus",
            b,
            "ms",
            interval([x - y for x, y in zip(means[a], means[b], strict=True)], 3.182),
        )
