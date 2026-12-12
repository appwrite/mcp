"""Summarize repeated trials from suite.sh or a three-trial CI subset."""

import json
import statistics
import sys
from pathlib import Path


def summarize(path):
    rows = [json.loads(line) for line in Path(path).read_text().splitlines()]
    if any(row["errors"] for row in rows):
        sys.exit(f"Errors in {path}")
    if len(rows) < 12:
        sys.exit(f"Incomplete trials in {path}")
    summary = {}
    for i, case in enumerate(("search", "context", "mixed", "tools/list")):
        group = rows[i:12:4]
        if any(row["case"] != case for row in group):
            sys.exit("Unexpected trial order")
        summary[case] = {}
        for key in ("rps", "cpu_ms", "p95", "startup_ms", "rss_mib"):
            values = [
                (
                    row["ms"][2]
                    if key == "p95"
                    else row["rss_mib"][-1] if key == "rss_mib" else row[key]
                )
                for row in group
            ]
            avg = statistics.mean(values)
            sd = statistics.stdev(values)
            summary[case][key] = avg
            print(f"{case:12} {key:12} {avg:.3f} ± {4.303*sd/3**0.5:.3f} (SD {sd:.3f})")
    return summary


if __name__ == "__main__":
    baseline, candidate = map(summarize, sys.argv[1:])
    for name, key in [
        ("search", "cpu_ms"),
        ("context", "p95"),
        ("mixed", "cpu_ms"),
        ("tools/list", "startup_ms"),
    ]:
        if candidate[name][key] > baseline[name][key] * 1.25:
            sys.exit(f"Investigate >25% regression in {name} {key}")
