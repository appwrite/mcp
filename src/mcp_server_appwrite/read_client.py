"""Reuse connections for ordinary SDK reads without retaining request state.

Console SDK 0.22 uses requests.request (a fresh Session and pool on each call)
and has no transport injection point. Keep this override limited to plain GETs.
The generated service still constructs paths, validates and parses responses.
Check the wire/error parity tests when updating appwrite-console.
"""

from __future__ import annotations

import sys
import threading
from typing import Any

import requests
from appwrite_console.client import Client
from appwrite_console.exception import AppwriteException
from appwrite_console.query import Query
from requests.adapters import HTTPAdapter

_workers = threading.local()


def _get(url: str, headers: dict, params: dict) -> requests.Response:
    # Only the connection adapter survives a request. Each worker uses at
    # most one socket per origin and keeps at most four origin pools.
    if not hasattr(_workers, "adapter"):
        _workers.adapter = HTTPAdapter(pool_connections=4, pool_maxsize=1)
    with requests.Session() as session:
        scheme = url.partition(":")[0].lower() + "://"
        session.mount(scheme, _workers.adapter)
        try:
            return session.get(
                url, headers=headers, params=params, verify=True, allow_redirects=False
            )
        finally:
            # Session.close must not close the borrowed adapter.
            session.adapters.pop(scheme)


class ReadClient(Client):
    def call(
        self,
        method: str,
        path: str = "",
        headers: dict | None = None,
        params: dict | None = None,
        response_type: str = "json",
    ) -> Any:
        merged = {**self._global_headers, **(headers or {})}
        if (
            method != "get"
            or response_type != "json"
            or self._self_signed
            or merged["content-type"]
        ):
            return super().call(method, path, headers, params, response_type)

        query = {key: Query._flatten(value) for key, value in (params or {}).items()}
        response = None
        try:
            response = _get(self._endpoint + path, merged, self.flatten(query))
            response.raise_for_status()
            if 300 <= response.status_code < 400:
                location = response.headers.get("Location", "")
                raise AppwriteException(
                    f"Redirect to {location} not followed",
                    response.status_code,
                    None,
                    response.text,
                )
            warnings = response.headers.get("x-appwrite-warning")
            if warnings:
                for warning in warnings.split(";"):
                    print(f"Warning: {warning}", file=sys.stderr)
            if response.headers["Content-Type"].startswith("application/json"):
                return response.json()
            return response.content
        except AppwriteException:
            raise
        except Exception as exc:
            if response is None:
                raise AppwriteException(exc) from exc
            if response.headers["Content-Type"].startswith("application/json"):
                error = response.json()
                raise AppwriteException(
                    error["message"],
                    response.status_code,
                    error.get("type"),
                    response.text,
                ) from exc
            raise AppwriteException(
                response.text, response.status_code, None, response.text
            ) from exc
