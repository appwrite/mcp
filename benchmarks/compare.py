"""Compare --replay output, preserving ordering and repeated resource references."""

import json
import re
import sys
from pathlib import Path


def load(path):
    ids = {}
    text = Path(path).read_text()
    text = re.sub(r"http://127\.0\.0\.1:\d+/v1", "http://127.0.0.1:PORT/v1", text)
    text = re.sub(
        r"appwrite://operator/results/[\da-f-]{36}",
        lambda m: ids.setdefault(m[0], f"appwrite://operator/results/{len(ids)}"),
        text,
    )
    return json.loads(text)


if __name__ == "__main__":
    before, after = map(load, sys.argv[1:])
    if len(before) != len(after) or not before:
        sys.exit("Different or empty response sets")
    for i, (a, b) in enumerate(zip(before, after, strict=True)):
        if a != b:
            sys.exit(f"Response {i} differs")
    print(f"{len(before)} identical results")
