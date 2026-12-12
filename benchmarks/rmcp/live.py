"""Low-rate stdio reads of a disposable staging project. Never emit response bodies."""

import hashlib
import json
import os
import statistics
import subprocess
import sys
import time
from pathlib import Path
from time import perf_counter as clock

import psutil

HERE = Path(__file__).parent.resolve()
ENDPOINT = "https://cloud.staging.appwrite.io/v1"


def trial(build, sources, expected, n, context=False):
    env = {
        k: os.environ[k] for k in ("PATH", "APPWRITE_API_KEY", "APPWRITE_PROJECT_ID")
    }
    env.update(
        APPWRITE_ENDPOINT=ENDPOINT,
        PYTHON_DOTENV_DISABLED="1",
        OPENAI_API_KEY="",
        PYTHONHASHSEED="1",
        OPENBLAS_NUM_THREADS="1",
    )
    if build in sources:
        env["PYTHONPATH"] = str(sources[build])
    cmd = [sys.executable, "-m", "mcp_server_appwrite"]
    if build == "rust":
        cmd = [HERE / "target/release/appwrite-perf-slice"]
    start = clock()
    with subprocess.Popen(
        cmd, env=env, stdin=-1, stdout=-1, stderr=subprocess.DEVNULL, text=True
    ) as proc:

        def send(i, method, params):
            msg = dict(jsonrpc="2.0", method=method, params=params)
            if i is not None:
                msg["id"] = i
            proc.stdin.write(json.dumps(msg) + "\n")
            proc.stdin.flush()
            if i is None:
                return
            line = proc.stdout.readline()
            if not line:
                raise RuntimeError(f"{build} exited before {method}")
            result = json.loads(line)
            if (
                result.get("id") != i
                or "result" not in result
                or result["result"].get("isError")
            ):
                raise RuntimeError(f"{build} failed {method}")
            return result["result"]

        try:
            send(
                1,
                "initialize",
                dict(
                    protocolVersion="2025-11-25",
                    capabilities={},
                    clientInfo=dict(name="bench", version="1"),
                ),
            )
            startup = clock() - start
            send(None, "notifications/initialized", {})
            app = psutil.Process(proc.pid)

            def cpu():
                c = app.cpu_times()
                return c.user + c.system

            samples = []
            before = cpu()
            for i in range(n + 1):
                t = clock()
                result = send(
                    i + 2,
                    "tools/call",
                    (
                        dict(name="appwrite_get_context", arguments={})
                        if context
                        else dict(
                            name="appwrite_call_tool",
                            arguments=dict(tool_name="storage_list_buckets"),
                        )
                    ),
                )
                samples.append(round((clock() - t) * 1000, 3))
                payload = json.loads(result["content"][0]["text"])
                if context:
                    services = payload["projects"][0]["services"]
                    if len(services) != 8 or any(
                        "error" in entry for entry in services.values()
                    ):
                        raise RuntimeError(
                            f"Unsuccessful probes: {[k for k,v in services.items() if 'error' in v]}"
                        )
                elif payload["total"] != 1 or payload["buckets"][0]["$id"] != "perf":
                    raise RuntimeError("expected one fixture bucket")
                digest = hashlib.sha256(
                    json.dumps(payload, sort_keys=True).encode()
                ).digest()
                if expected and expected != digest:
                    raise RuntimeError("response mismatch")
                expected = digest
                time.sleep(max(0, (3.0 if context else 0.65) - (clock() - t)))
            print(
                json.dumps(
                    dict(
                        build=build,
                        startup_ms=round(startup * 1000),
                        first_ms=samples[0],
                        median_ms=statistics.median(samples[1:]),
                        ms=samples[1:],
                        cpu_ms=round((cpu() - before) * 1000 / len(samples), 3),
                        rss_mib=round(app.memory_info().rss / 2**20, 2),
                    )
                ),
                flush=True,
            )
            return expected
        finally:
            proc.stdin.close()
            proc.wait(timeout=10)


if __name__ == "__main__":
    sources = {
        "baseline": Path(sys.argv[1]).resolve(),
        "optimized": Path(sys.argv[2]).resolve(),
    }
    for path in sources.values():
        if not (path / "mcp_server_appwrite/server.py").is_file():
            raise ValueError("supply original and optimized src paths")
    digest = None
    if sys.argv[3:] == ["--context"]:
        for name in ("baseline", "final", "final", "baseline"):
            digest = trial(name, sources, digest, 2, context=True)
        sys.exit(0)
    for order in [
        "baseline optimized final rust",
        "rust final optimized baseline",
        "final baseline rust optimized",
        "optimized rust baseline final",
    ]:
        for name in order.split():
            digest = trial(name, sources, digest, 10)
