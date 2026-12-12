"""Optional per-process diagnostics. Inclusive timings, never used for throughput."""

import asyncio
import gc
import json
import os
import time
from collections import defaultdict
from functools import wraps
from statistics import mean
from time import perf_counter as clock


def instrument():
    from anyio import to_thread
    from appwrite_console.client import Client
    from appwrite_console.service import Service

    from mcp_server_appwrite import http_app, server, telemetry
    from mcp_server_appwrite.docs_search import DocsSearch
    from mcp_server_appwrite.operator import Operator

    samples = defaultdict(list)

    def wrap(target, name):
        fn = getattr(target, name)

        @wraps(fn)
        def timed(*args, **kwargs):
            start = clock()
            try:
                return fn(*args, **kwargs)
            finally:
                samples[name].append(clock() - start)

        setattr(target, name, timed)

    for target, names in [
        (
            server,
            ["register_services", "redact", "_serialize_result"],
        ),
        (http_app, ["build_operator"]),
        (DocsSearch, ["_load_index", "_rank"]),
        (
            Operator,
            ["_search_catalog", "execute_public_tool", "_preview_or_store_result"],
        ),
        (getattr(server, "ReadClient", Client), ["call"]),
        (Service, ["_parse_response"]),
        (telemetry, ["record_message", "tool_call_started", "record_tool_call"]),
    ]:
        for name in names:
            wrap(target, name)

    original = to_thread.run_sync

    @wraps(original)
    async def dispatch(fn, *args, **kwargs):
        start = clock()

        def run(*work):
            samples["worker_dispatch"].append(clock() - start)
            return fn(*work)

        return await original(run, *args, **kwargs)

    to_thread.run_sync = dispatch
    gc_start = 0

    def collection(phase, info):
        nonlocal gc_start
        if phase == "start":
            gc_start = clock()
        else:
            samples["gc"].append(clock() - gc_start)

    gc.callbacks.append(collection)

    def summary():
        gc.callbacks.remove(collection)
        return {
            k: [len(v), round(mean(v) * 1000, 4), round(max(v) * 1000, 4)]
            for k, v in samples.items()
            if v
        }

    return summary


async def auth_cost():
    """Warm verification of a synthetic token, using an in-memory JWKS."""
    import jwt
    from cryptography.hazmat.primitives.asymmetric import rsa

    from mcp_server_appwrite import auth

    os.environ.update(
        APPWRITE_PROJECT_ID="bench",
        APPWRITE_ENDPOINT="https://example.invalid/v1",
        MCP_PUBLIC_URL="https://mcp.invalid",
    )
    issuer = auth.appwrite_endpoint() + "/oauth2/bench"
    uri = issuer + "/jwks"
    key = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    token = jwt.encode(
        dict(
            iss=issuer,
            aud=auth.canonical_resource(),
            exp=int(time.time()) + 600,
            sub="fixture",
        ),
        key,
        algorithm="RS256",
        headers={"kid": "fixture"},
    )
    auth._store_discovery("bench", {"issuer": issuer, "jwks_uri": uri})
    verifier = auth.AppwriteTokenVerifier()
    public = json.loads(jwt.algorithms.RSAAlgorithm.to_jwk(key.public_key()))
    verifier._jwks_client(issuer, uri).jwk_set_cache.put(
        {"keys": [dict(public, kid="fixture")]}
    )
    assert await verifier.verify_token(token)
    start = clock()
    for _ in range(1000):
        if not await verifier.verify_token(token):
            raise RuntimeError("verification failed")
    print("Warm OAuth mean ms", clock() - start)


if __name__ == "__main__":
    asyncio.run(auth_cost())
