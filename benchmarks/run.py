"""Loopback-only MCP benchmark. Run with uv run --group e2e --with psutil python benchmarks/run.py."""

import argparse
import asyncio
import json
import math
import os
import random
import re
import subprocess
import sys
import threading
import time
from concurrent.futures import ThreadPoolExecutor
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from time import perf_counter as clock
from unittest.mock import patch

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tests/e2e"))


def serve(mode):
    from mcp_server_appwrite import docs_search, server

    with patch.object(
        docs_search,
        "_default_embedder",
        lambda: None if args.no_docs else lambda q: [1.0] + [0.0] * 1535,
    ):
        if mode == "stdio":
            asyncio.run(server.run_stdio())
            return
        from support import Server

        if args.phases:
            from phases import instrument

            summary = instrument()

        with Server({"APPWRITE_ENDPOINT": os.environ["APPWRITE_ENDPOINT"]}) as app:
            print(app.url, flush=True)
            if args.alloc:
                import tracemalloc

                tracemalloc.start()
            for line in sys.stdin:
                if line.strip() == "phases":
                    print(json.dumps(summary()), flush=True)
                    continue
                if line.strip() == "reset":
                    tracemalloc.reset_peak()
                print(json.dumps(tracemalloc.get_traced_memory()), flush=True)


class Fixture(BaseHTTPRequestHandler):
    def log_message(self, *a):
        pass

    def do_GET(self):
        time.sleep(args.delay / 1000)
        path = self.path.split("?")[0]
        body = self.responses.get(
            self.command + " " + path, self.responses.get(path, b'{"total":0}')
        )
        self.send_response(200)
        self.send_header("Content-Type", "application/json")
        self.send_header("Content-Length", str(len(body)))
        self.end_headers()
        self.wfile.write(body)

    do_POST = do_GET


def fixture():
    from support import bucket

    item = bucket("example")
    item.update(
        {
            "$createdAt": "2026-01-01",
            "$updatedAt": "2026-01-01",
            "description": "x" * 400,
            "stripMetadata": False,
        }
    )
    project = {"$id": "bench", "name": "Fixture"}
    Fixture.responses = {
        k: json.dumps(v).encode()
        for k, v in {
            "POST /v1/storage/buckets": item,
            "/v1/projects/bench": (
                {"region": "default"} if args.warm_region else {"total": 0}
            ),
            "/v1/project": project,
            "/v1/organizations": {"teams": [{"$id": "org"}]},
            "/v1/organization/projects": {"projects": [project]},
            "/v1/storage/buckets": {"total": 80, "buckets": [item] * 80},
        }.items()
    }

    class Local(ThreadingHTTPServer):
        request_queue_size = 128

    host = Local(("127.0.0.1", 0), Fixture)
    threading.Thread(target=host.serve_forever, daemon=True).start()
    return f"http://127.0.0.1:{host.server_port}/v1"


def request(name, i):
    target = {} if args.stdio else {"project_id": "bench"}
    if name in ("initialize", "tools/list", "resources/list"):
        return name, (
            {}
            if name != "initialize"
            else {
                "protocolVersion": "2025-11-25",
                "capabilities": {},
                "clientInfo": {"name": "e2e", "version": "1"},
            }
        )
    tools = {
        "read": ("call_tool", dict(tool_name="storage_list_buckets", **target)),
        "write": (
            "call_write_tool",
            dict(
                tool_name="storage_create_bucket",
                confirm_write=True,
                reason="Exercise local fixture",
                arguments={"bucket_id": "example", "name": "Example"},
                **target,
            ),
        ),
        "context": ("get_context", target),
        "docs": ("search_docs", {"query": "create a database"}),
        "search": (
            "search_tools",
            {
                "query": [
                    "list storage buckets",
                    "create database table",
                    "update row permissions",
                    "policy",
                    "users_get",
                    "get file preview",
                ][i % 6]
            },
        ),
        "invalid": ("call_tool", dict(tool_name="storage_create_bucket", **target)),
    }
    tool, arguments = tools[name]
    return "tools/call", dict(name="appwrite_" + tool, arguments=arguments)


def run():
    import psutil
    from support import Client

    env = dict(
        PATH=os.environ["PATH"],
        MCP_RUST="1" if args.native else "0",
        APPWRITE_ENDPOINT=fixture(),
        APPWRITE_PROJECT_ID="bench",
        APPWRITE_API_KEY="fixture",
        DOCS_SEARCH_MIN_SCORE="-1",
        OPENBLAS_NUM_THREADS="1",
        PYTHONHASHSEED="1",
        PYTHONNOUSERSITE="1",
        PYTHON_DOTENV_DISABLED="1",
    )
    cmd = [sys.executable, __file__, "--child", *sys.argv[1:]]
    if args.source:
        env["PYTHONPATH"] = str(args.source.resolve())
    if args.rust:
        cmd = [ROOT / "benchmarks/rmcp/target/release/appwrite-perf-slice", "http"]
    if args.flame:
        cmd = [
            "py-spy",
            "record",
            *(["--idle"] if args.case == "context" else []),
            "-o",
            args.flame,
            "--",
            *cmd,
        ]
    start = clock()
    with subprocess.Popen(
        cmd, env=env, stdin=-1, stdout=-1, text=True, bufsize=1
    ) as proc:

        def pipe(data):
            proc.stdin.write(data + "\n")
            proc.stdin.flush()
            return json.loads(proc.stdout.readline())

        if not args.stdio:
            url = next(
                (
                    line.strip()
                    for line in proc.stdout
                    if line.startswith("http://127.0.0.1:")
                ),
                None,
            )
            if not url:
                raise RuntimeError("startup failed")
            client = Client(url)
        process = psutil.Process(proc.pid)
        if args.flame:
            process = process.children()[0]

        def call(method, params, i):
            if args.stdio:
                return pipe(
                    json.dumps(dict(jsonrpc="2.0", id=i, method=method, params=params))
                )
            status, msg = (
                client.initialize()
                if method == "initialize"
                else client.call(method, params)
            )
            if status != 200:
                raise RuntimeError(status)
            return msg

        def invoke(name, i):
            msg = call(*request(name, i), i)
            if "result" not in msg or bool(msg["result"].get("isError")) != (
                name == "invalid"
            ):
                raise RuntimeError(str(msg)[:350])
            result = msg["result"]
            if args.stdio and name == "read":
                uri = re.search(r"stored at (\S+)\. Use", result["content"][0]["text"])[
                    1
                ]
                result = call("resources/read", {"uri": uri}, i)["result"]
            return result

        try:
            init = invoke("initialize", 0)
            startup = clock() - start
            if args.stdio:
                proc.stdin.write(
                    '{"jsonrpc":"2.0","method":"notifications/initialized"}\n'
                )
                proc.stdin.flush()
            cases = [
                "tools/list",
                "resources/list",
                "read",
                "write",
                "context",
                "search",
                "invalid",
            ]
            if args.subset:
                cases.remove("context")
            if not args.no_docs:
                cases.append("docs")
            if args.replay:
                data = [init] + [
                    invoke(n, i + 1) for i, n in enumerate(cases + ["search"] * 6)
                ]
                print(json.dumps(data, sort_keys=True))
                return
            mix = (
                ["tools/list"] * 40
                + ["resources/list"] * 14
                + ["read"] * 24
                + ["write"] * 10
                + ["search"] * 8
                + ["context"] * 2
                + ["docs"] * 2
            )
            if args.subset:
                mix = [n for n in mix if n not in ("docs", "context")]
            names = (
                random.Random(42).choices(mix, k=args.count)
                if args.case == "mixed"
                else [args.case] * args.count
            )
            for i, n in enumerate(sorted(set(names))):
                invoke(n, i + 1)
            if args.alloc:
                before = pipe("reset")[0]

            def cpu():
                c = process.cpu_times()
                return c.user + c.system

            rss = [process.memory_info().rss]
            done = threading.Event()

            def sample():
                while not done.wait(0.05):
                    rss.append(process.memory_info().rss)

            threading.Thread(target=sample, daemon=True).start()
            c = cpu()
            t = clock()

            def job(i, n):
                due = t + i / args.rate if args.rate else clock()
                if due > clock():
                    time.sleep(due - clock())
                try:
                    invoke(n, i + 100)
                except Exception as e:
                    print(e, file=sys.stderr)
                    return None
                return (clock() - due) * 1000

            with ThreadPoolExecutor(args.workers) as pool:
                rows = list(pool.map(job, range(len(names)), names))
            elapsed = clock() - t
            done.set()
            cpu_ms = (cpu() - c) * 1000 / len(rows)
            rss.append(process.memory_info().rss)
            ok = sorted(x for x in rows if x is not None)
            print(
                json.dumps(
                    dict(
                        case=args.case,
                        build=(
                            "rust"
                            if args.rust
                            else (
                                "native"
                                if args.native
                                else (
                                    "baseline"
                                    if args.baseline
                                    else "optimized" if args.optimized else "final"
                                )
                            )
                        ),
                        workers=args.workers,
                        rate=args.rate,
                        delay=args.delay,
                        transport="stdio" if args.stdio else "http",
                        warm_region=args.warm_region,
                        docs=not args.no_docs,
                        n=len(rows),
                        errors=len(rows) - len(ok),
                        startup_ms=round(startup * 1000),
                        rps=round(len(ok) / elapsed, 2),
                        cpu_ms=round(cpu_ms, 3),
                        rss_mib=[
                            round(x / 2**20, 2) for x in (rss[0], max(rss), rss[-1])
                        ],
                        ms=(
                            [
                                round(ok[math.ceil(p * len(ok)) - 1], 3)
                                for p in [0.5, 0.9, 0.95, 0.99]
                            ]
                            if ok
                            else []
                        ),
                        phases=pipe("phases") if args.phases else None,
                        peak_traced_delta=(
                            pipe("peak")[1] - before if args.alloc else None
                        ),
                    )
                )
            )
            if len(ok) != len(rows):
                raise SystemExit(1)
        finally:
            proc.stdin.close()
            if not args.stdio:
                client.__exit__()
            proc.wait(timeout=30)


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    for flag in ["child", "stdio", "no-docs", "alloc", "replay", "warm-region"]:
        parser.add_argument("--" + flag, action="store_true")
    sources = parser.add_mutually_exclusive_group()
    sources.add_argument("--baseline", type=Path, help="original Python src directory")
    sources.add_argument(
        "--optimized", type=Path, help="first optimized Python src directory"
    )
    parser.add_argument(
        "--subset",
        action="store_true",
        help="only the operations covered by the rmcp slice",
    )
    parser.add_argument("--rust", action="store_true")
    sources.add_argument(
        "--native", action="store_true", help="Run the integrated Rust runtime"
    )
    parser.add_argument("--phases", action="store_true")
    parser.add_argument("--flame")
    parser.add_argument("--case", default="mixed")
    parser.add_argument("--workers", type=int, default=1)
    parser.add_argument("--count", type=int, default=100)
    parser.add_argument("--rate", type=float, default=0)
    parser.add_argument("--delay", type=float, default=0)
    args = parser.parse_args()
    if args.native and args.rust:
        parser.error("--rust is the isolated slice, use --native alone")
    args.source = args.baseline or args.optimized
    if args.count < 1 or args.workers < 1 or args.rate < 0 or args.delay < 0:
        parser.error("positive count and workers, nonnegative rate and delay required")
    if args.stdio and args.case == "initialize" and not args.replay:
        parser.error("stdio initializes once per process")
    if args.stdio and (args.workers != 1 or args.alloc):
        parser.error("stdio requires one worker and no allocation tracing")
    if args.source and not (args.source / "mcp_server_appwrite/server.py").is_file():
        parser.error("expected a baseline src directory")
    if args.rust and (args.source or args.phases or args.flame or args.alloc):
        parser.error("incompatible with --rust")
    if args.rust:
        args.subset = True
    if args.subset:
        if args.stdio or args.case in ("docs", "context"):
            parser.error("unsupported by rmcp HTTP subset")
        args.warm_region = True
        args.no_docs = True
    if (
        not args.subset
        and args.no_docs
        and args.case in ("mixed", "docs")
        and not args.replay
    ):
        parser.error("choose a non-docs case")
    if args.phases and (args.stdio or args.flame):
        parser.error("run phase timings separately over HTTP")
    if args.flame and (args.alloc or args.stdio):
        parser.error("profile HTTP separately")
    if args.child:
        serve("stdio" if args.stdio else "http")
    else:
        run()
