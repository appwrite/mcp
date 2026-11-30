"""``view=analytics``: an Analytics property's traffic over a range.

One view with three panels that share the property, range and filters:

- ``overview``: visitors, pageviews, visits, bounce rate and visit duration
  against the previous period, a visitors series with the previous period
  under it, the human/bot split, and one breakdown (``dimension``).
- ``agents``: humans and bots per interval, bots by category and by name, and
  the pages bots read.
- ``events``: custom events ranked, one event's series, and its props.

Every number comes from ``analytics_list_metrics``, whose shapes constrain
what the view may ask for:

- A breakdown and an interval can't be combined, and only one dimension is
  allowed, so each chart and table is its own call.
- The flat aggregate, and the entry/exit-page breakdowns, also read the
  sessions table and refuse filters on ``page``, ``userId``, ``eventName`` and
  ``props.<key>``. With one of those filters the view drops the visit metrics
  and counts visitors and events from the ``trafficType`` breakdown instead:
  humans and bots are disjoint, so their sum is the property's total.
- Entry/exit-page breakdowns filtered on ``trafficType`` fail with a server
  error (Cloud 2.7.2), so the view never makes that call.
- ``dateRange`` accepts only ``<N>d`` and reads anything else as 30 days, so
  the view always sends ``startAt``/``endAt``.
- Series leave out empty buckets; the view fills them with zeros.
"""

from __future__ import annotations

import json
from collections.abc import Callable
from dataclasses import dataclass
from datetime import UTC, datetime, timedelta
from typing import Any

Read = Callable[[str, Any, dict[str, Any]], dict[str, Any]]
"""Runs a hidden read tool: ``(tool name, project ID, arguments)``."""

TOOL = "analytics_list_metrics"


@dataclass(frozen=True)
class Range:
    interval: str
    step: timedelta
    points: int


Window = tuple[datetime, datetime]
"""A ``[start, end]`` read window, in UTC."""

RANGES = {
    "24h": Range("1h", timedelta(hours=1), 24),
    "7d": Range("1d", timedelta(days=1), 7),
    "30d": Range("1d", timedelta(days=1), 30),
    "90d": Range("1d", timedelta(days=1), 90),
}

PANELS = ("overview", "agents", "events")

DIMENSIONS = {
    "channel": "Channels",
    "referrerSource": "Referrers",
    "utmSource": "UTM sources",
    "utmMedium": "UTM mediums",
    "utmCampaign": "UTM campaigns",
    "page": "Pages",
    "entryPage": "Entry pages",
    "exitPage": "Exit pages",
    "hostname": "Hostnames",
    "country": "Countries",
    "region": "Regions",
    "city": "Cities",
    "device": "Devices",
    "browser": "Browsers",
    "operatingSystem": "Operating systems",
    "screenSize": "Screen sizes",
    "userId": "Signed-in users",
}
"""Breakdowns the overview offers, with their tab labels."""

FILTERABLE = (
    "country",
    "region",
    "city",
    "browser",
    "browserVersion",
    "operatingSystem",
    "operatingSystemVersion",
    "device",
    "screenSize",
    "referrerSource",
    "channel",
    "utmSource",
    "utmMedium",
    "utmCampaign",
    "utmContent",
    "utmTerm",
    "page",
    "hostname",
    "trafficType",
    "botName",
    "botCategory",
    "userId",
    "eventName",
)
"""Attributes ``queries[]`` accepts, besides ``props.<key>``."""

METHODS = ("equal", "notEqual", "contains", "startsWith", "endsWith")

EVENTS_ONLY = frozenset({"page", "userId", "eventName"})
"""Filters the shapes that read the sessions table refuse (with props.*)."""

SESSION_DIMENSIONS = frozenset({"entryPage", "exitPage"})

MAX_FILTERS = 10

VIEWS = frozenset({"pageview", "screen_view"})

BREAKDOWN_ROWS = 10


def read(
    read: Read, arguments: dict[str, Any], now: datetime | None = None
) -> dict[str, Any]:
    project_id = arguments.get("project_id")
    property_id = arguments.get("property_id")
    if not property_id:
        raise ValueError(
            "view=analytics needs property_id; analytics_list_properties lists them."
        )
    name = arguments.get("range") or "7d"
    if name not in RANGES:
        raise ValueError(f"range must be one of: {', '.join(RANGES)}.")
    panel = arguments.get("panel") or "overview"
    if panel not in PANELS:
        raise ValueError(f"panel must be one of: {', '.join(PANELS)}.")
    filters = _filters(arguments.get("filters"))

    span = RANGES[name]
    end = now or datetime.now(UTC)
    start = _floor(end, span.step) - span.step * (span.points - 1)
    previous = (start - (end - start), start)

    details = read("analytics_get_property", project_id, {"property_id": property_id})
    data: dict[str, Any] = {
        "view": "analytics",
        "projectId": project_id,
        "propertyId": property_id,
        "property": {
            "name": details.get("name") or property_id,
            "domain": details.get("domain") or "",
            "type": details.get("type") or "web",
            "enabled": details.get("enabled", True),
            "createdAt": details.get("$createdAt"),
            "firstEventAt": details.get("firstAccessedAt") or None,
        },
        "panel": panel,
        "range": name,
        "interval": span.interval,
        "start": _iso(start),
        "end": _iso(end),
        "filters": filters,
        "unavailable": [],
        "calls": 1,
    }
    if not data["property"]["firstEventAt"]:
        # No event has ever arrived: an install check, not empty charts.
        data["state"] = "install"
        return data

    metrics = _Metrics(read, project_id, property_id, data)
    window = (start, end)
    times = [start + span.step * index for index in range(span.points)]
    data["times"] = [_iso(time) for time in times]

    if panel == "overview":
        _overview(metrics, data, arguments, window, previous, times, span, filters)
    elif panel == "agents":
        _agents(metrics, data, window, times, span, filters)
    else:
        _events(metrics, data, arguments, window, times, span, filters)
    data["state"] = "ready" if _has_traffic(data) else "quiet"
    return data


class _Metrics:
    """``analytics_list_metrics`` with the view's window and filters."""

    def __init__(
        self, read: Read, project_id: Any, property_id: str, data: dict[str, Any]
    ):
        self._read = read
        self._project_id = project_id
        self._property_id = property_id
        self._data = data

    def __call__(
        self,
        window: Window,
        filters: list[dict[str, Any]],
        **extra: Any,
    ) -> list[dict[str, Any]]:
        arguments: dict[str, Any] = {
            "property_id": self._property_id,
            "start_at": _iso(window[0]),
            "end_at": _iso(window[1]),
            **extra,
        }
        if filters:
            arguments["queries"] = [_query(each) for each in filters]
        self._data["calls"] += 1
        response = self._read(TOOL, self._project_id, arguments)
        return [row for row in response.get("metrics") or [] if isinstance(row, dict)]


def _overview(
    metrics: _Metrics,
    data: dict[str, Any],
    arguments: dict[str, Any],
    window: Window,
    previous: Window,
    times: list[datetime],
    span: Range,
    filters: list[dict[str, Any]],
) -> None:
    dimension = arguments.get("dimension") or "channel"
    if dimension not in DIMENSIONS:
        raise ValueError(f"dimension must be one of: {', '.join(DIMENSIONS)}.")
    sessions_ok = not _refused_by_sessions(filters)
    if dimension in SESSION_DIMENSIONS and (
        not sessions_ok or _has(filters, "trafficType")
    ):
        data["unavailable"].append(
            f"{DIMENSIONS[dimension]} can't be combined with the current filters; "
            "showing Pages."
        )
        dimension = "page"

    split = metrics(window, filters, dimensions=["trafficType"])
    if sessions_ok:
        totals = _totals(metrics(window, filters))
        before = _totals(metrics(previous, filters))
        if totals["visits"] is None and totals["visitors"]:
            data["unavailable"].append(
                "Visits, bounce rate and visit duration aren't available for this "
                "range yet."
            )
    else:
        data["unavailable"].append(
            "Visits, bounce rate and visit duration aren't available with a "
            "page, event, user or prop filter."
        )
        totals = _split_totals(split)
        before = _split_totals(metrics(previous, filters, dimensions=["trafficType"]))
    series = metrics(window, filters, interval=span.interval)
    earlier = metrics(previous, filters, interval=span.interval)
    if not sessions_ok:
        totals["pageviews"] = sum(int(row.get("pageviews") or 0) for row in series)
        before["pageviews"] = sum(int(row.get("pageviews") or 0) for row in earlier)

    rows = metrics(window, filters, dimensions=[dimension], limit=BREAKDOWN_ROWS)
    shift = window[0] - previous[0]
    data.update(
        {
            "dimension": dimension,
            "totals": totals,
            "previous": before,
            "change": _change(totals, before),
            "series": {
                "visitors": _fill(series, times, span, "visitors"),
                "pageviews": _fill(series, times, span, "pageviews"),
                "previousVisitors": _fill(
                    earlier, [time - shift for time in times], span, "visitors"
                ),
            },
            "split": _split(split),
            "breakdown": _rows(rows, totals.get("visitors") or 0, dimension),
        }
    )


def _agents(
    metrics: _Metrics,
    data: dict[str, Any],
    window: Window,
    times: list[datetime],
    span: Range,
    filters: list[dict[str, Any]],
) -> None:
    # A trafficType filter would empty one side of every chart here.
    filters = [each for each in filters if each["attribute"] != "trafficType"]
    data["filters"] = filters
    human = [
        *filters,
        {"attribute": "trafficType", "method": "equal", "values": ["human"]},
    ]
    bot = [*filters, {"attribute": "trafficType", "method": "equal", "values": ["bot"]}]
    split = metrics(window, filters, dimensions=["trafficType"])
    humans = metrics(window, human, interval=span.interval)
    bots = metrics(window, bot, interval=span.interval)
    categories = metrics(window, bot, dimensions=["botCategory"], limit=BREAKDOWN_ROWS)
    names = metrics(window, bot, dimensions=["botName"], limit=BREAKDOWN_ROWS)
    pages = metrics(window, bot, dimensions=["page"], limit=BREAKDOWN_ROWS)
    totals = _split_totals(split)
    bot_visitors = _split(split)["bot"]["visitors"]
    data.update(
        {
            "totals": totals,
            "split": _split(split),
            "series": {
                "humans": _fill(humans, times, span, "visitors"),
                "bots": _fill(bots, times, span, "visitors"),
            },
            "categories": _rows(categories, bot_visitors, "botCategory"),
            "agents": _rows(names, bot_visitors, "botName"),
            "pages": _rows(pages, bot_visitors, "page"),
        }
    )


def _events(
    metrics: _Metrics,
    data: dict[str, Any],
    arguments: dict[str, Any],
    window: Window,
    times: list[datetime],
    span: Range,
    filters: list[dict[str, Any]],
) -> None:
    # The event is this panel's own filter: an eventName filter names the event
    # to open, and the ranking reads every event under the other filters.
    others = [each for each in filters if each["attribute"] != "eventName"]
    named = next(
        (each["values"][0] for each in filters if each["attribute"] == "eventName"),
        None,
    )
    ranked = metrics(window, others, dimensions=["eventName"], limit=25)
    custom = [row for row in ranked if row.get("value") not in VIEWS]
    event = arguments.get("event") or named or (custom[0]["value"] if custom else None)
    data["events"] = _rows(ranked, None, "eventName", by="events")
    data["event"] = event
    if not event:
        data["totals"] = {"events": 0, "visitors": 0}
        return
    only = [*others, {"attribute": "eventName", "method": "equal", "values": [event]}]
    data["filters"] = only
    series = metrics(window, only, interval=span.interval)
    keys = metrics(window, only, dimensions=["props"], limit=BREAKDOWN_ROWS)
    prop = arguments.get("prop") or (keys[0]["value"] if keys else None)
    values = (
        metrics(window, only, dimensions=["props"], prop_key=prop, limit=BREAKDOWN_ROWS)
        if prop
        else []
    )
    row = next((each for each in ranked if each.get("value") == event), {})
    data.update(
        {
            "totals": {
                "events": int(row.get("events") or 0),
                "visitors": int(row.get("visitors") or 0),
                "users": int(row.get("users") or 0),
            },
            "series": {"events": _fill(series, times, span, "events")},
            "props": _rows(keys, None, "props", by="events"),
            "prop": prop,
            "values": _rows(values, int(row.get("visitors") or 0), "props"),
        }
    )


def _filters(value: Any) -> list[dict[str, Any]]:
    if value is None:
        return []
    if not isinstance(value, list):
        raise ValueError("filters must be a list of {attribute, value} objects.")
    if len(value) > MAX_FILTERS:
        raise ValueError(f"Analytics takes at most {MAX_FILTERS} filters.")
    found = []
    for each in value:
        if not isinstance(each, dict):
            raise ValueError("Each filter is an object with attribute and value.")
        attribute = str(each.get("attribute") or "")
        if attribute not in FILTERABLE and not (
            attribute.startswith("props.") and len(attribute) > len("props.")
        ):
            raise ValueError(
                f"Can't filter on {attribute!r}. Use one of {', '.join(FILTERABLE)} "
                "or props.<key>."
            )
        method = each.get("method") or "equal"
        if method not in METHODS:
            raise ValueError(f"method must be one of: {', '.join(METHODS)}.")
        values = each.get("values", each.get("value"))
        values = values if isinstance(values, list) else [values]
        found.append(
            {
                "attribute": attribute,
                "method": method,
                "values": [str(v) for v in values],
            }
        )
    return found


def _query(each: dict[str, Any]) -> str:
    # Analytics parses the JSON form only; its own docs' `equal("a", [..])`
    # form is refused as a syntax error.
    return json.dumps(
        {
            "method": each["method"],
            "attribute": each["attribute"],
            "values": each["values"],
        }
    )


def _has(filters: list[dict[str, Any]], attribute: str) -> bool:
    return any(each["attribute"] == attribute for each in filters)


def _refused_by_sessions(filters: list[dict[str, Any]]) -> bool:
    return any(
        each["attribute"] in EVENTS_ONLY or each["attribute"].startswith("props.")
        for each in filters
    )


def _totals(rows: list[dict[str, Any]]) -> dict[str, Any]:
    row = rows[0] if rows else {}
    visits = int(row.get("visits") or 0)
    bounce = row.get("bounceRate")
    duration = row.get("visitDuration")
    if not (
        visits > 0
        and isinstance(bounce, int | float)
        and 0 <= bounce <= 100
        and isinstance(duration, int | float)
        and duration >= 0
    ):
        # No visit has been rolled up yet, or the sessions table returned
        # impossible values: show neither rather than a wrong number.
        visits, bounce, duration = None, None, None
    return {
        "visitors": int(row.get("visitors") or 0),
        "pageviews": int(row.get("pageviews") or 0),
        "events": int(row.get("events") or 0),
        "users": int(row.get("users") or 0),
        "visits": visits,
        "bounceRate": bounce,
        "visitDuration": duration,
        "viewsPerVisit": row.get("viewsPerVisit") if visits else None,
    }


def _split_totals(rows: list[dict[str, Any]]) -> dict[str, Any]:
    return {
        "visitors": sum(int(row.get("visitors") or 0) for row in rows),
        "events": sum(int(row.get("events") or 0) for row in rows),
        "users": sum(int(row.get("users") or 0) for row in rows),
        "pageviews": None,
        "visits": None,
        "bounceRate": None,
        "visitDuration": None,
        "viewsPerVisit": None,
    }


def _split(rows: list[dict[str, Any]]) -> dict[str, Any]:
    found = {side: {"visitors": 0, "events": 0} for side in ("human", "bot")}
    for row in rows:
        side = found.get(str(row.get("value")))
        if side is not None:
            side["visitors"] = int(row.get("visitors") or 0)
            side["events"] = int(row.get("events") or 0)
    return found


def _change(now: dict[str, Any], before: dict[str, Any]) -> dict[str, Any]:
    change: dict[str, Any] = {}
    for key, value in now.items():
        earlier = before.get(key)
        if value is None or earlier is None:
            change[key] = None
        elif not earlier:
            # No baseline: a percentage would be invented.
            change[key] = None
        else:
            change[key] = round((value - earlier) / earlier * 100, 1)
    return change


def _rows(
    rows: list[dict[str, Any]], whole: int | None, dimension: str, by: str = "visitors"
) -> dict[str, Any]:
    items = []
    for row in rows:
        visitors = int(row.get("visitors") or 0)
        items.append(
            {
                "value": row.get("value") or "",
                "visitors": visitors,
                "events": int(row.get("events") or 0),
                "users": row.get("users"),
                "share": round(visitors / whole * 100, 1) if whole else None,
            }
        )
    return {
        "dimension": dimension,
        "by": by,
        "rows": items,
        # Entry and exit rows can't become filters; every other dimension can.
        "filterable": dimension not in SESSION_DIMENSIONS,
    }


def _fill(
    rows: list[dict[str, Any]], times: list[datetime], span: Range, metric: str
) -> list[int]:
    values: dict[datetime, int] = {}
    for row in rows:
        try:
            moment = datetime.fromisoformat(str(row["date"])).astimezone(UTC)
        except (KeyError, ValueError):
            continue
        values[_floor(moment, span.step)] = int(row.get(metric) or 0)
    return [values.get(time, 0) for time in times]


def _has_traffic(data: dict[str, Any]) -> bool:
    totals = data.get("totals") or {}
    # Pageviews without a custom event are still traffic: the events panel
    # ranks them and says no custom event has been sent.
    ranked = (data.get("events") or {}).get("rows")
    return bool(totals.get("visitors") or totals.get("events") or ranked)


def _floor(moment: datetime, step: timedelta) -> datetime:
    seconds = int(step.total_seconds())
    epoch = int(moment.timestamp())
    return datetime.fromtimestamp(epoch - epoch % seconds, UTC)


def _iso(moment: datetime) -> str:
    return moment.astimezone(UTC).isoformat().replace("+00:00", "Z")


def _percent(value: Any) -> str:
    return "–" if value is None else f"{value:+.0f}%"


def summary(data: dict[str, Any]) -> str:
    details = data["property"]
    head = (
        f"Analytics for {details['name']} ({data['propertyId']}"
        + (f", {details['domain']}" if details["domain"] else "")
        + f") over the last {data['range']}, {data['start']} to {data['end']} UTC"
    )
    filters = data.get("filters") or []
    if filters:
        head += ", filtered to " + "; ".join(
            f"{each['attribute']} {each['method']} {', '.join(each['values'])}"
            for each in filters
        )
    lines = [head + "."]
    if data["state"] == "install":
        lines.append(
            "No event has reached this property yet"
            + ("" if details["enabled"] else ", and it is disabled")
            + ". Install the tracking snippet or send an event with "
            "analytics_create_event, then show the view again."
        )
        return "\n".join(lines)
    totals = data["totals"]
    if data["panel"] == "overview":
        change = data["change"]
        lines.append(
            f"Visitors {totals['visitors']:,} ({_percent(change['visitors'])} vs the "
            f"previous {data['range']}), events {totals['events']:,}"
            + (
                f", pageviews {totals['pageviews']:,} ({_percent(change['pageviews'])})"
                if totals["pageviews"] is not None
                else ""
            )
            + "."
        )
        if totals["visits"] is not None:
            lines.append(
                f"Visits {totals['visits']:,}, bounce rate "
                f"{(totals['bounceRate'] or 0):.0f}%, average visit "
                f"{(totals['visitDuration'] or 0):.0f} s."
            )
        split = data["split"]
        lines.append(
            f"Humans {split['human']['visitors']:,} visitors, bots "
            f"{split['bot']['visitors']:,} (included in the totals)."
        )
        lines.append(_top(data["breakdown"], DIMENSIONS[data["dimension"]]))
    elif data["panel"] == "agents":
        split = data["split"]
        lines.append(
            f"Humans {split['human']['visitors']:,} visitors, bots "
            f"{split['bot']['visitors']:,}."
        )
        lines.append(_top(data["categories"], "Bot categories"))
        lines.append(_top(data["agents"], "Bots"))
        lines.append(_top(data["pages"], "Pages bots read"))
    else:
        lines.append(_top(data["events"], "Events", by="events"))
        if data.get("event"):
            lines.append(
                f"{data['event']}: {totals['events']:,} events from "
                f"{totals['visitors']:,} visitors."
            )
            if data.get("prop"):
                lines.append(
                    _top(
                        data["values"],
                        f"{data['event']} by {data['prop']}",
                        by="events",
                    )
                )
    lines.extend(data["unavailable"])
    if data["state"] == "quiet":
        lines.append("No traffic in this range.")
    return "\n".join(lines)


def _top(breakdown: dict[str, Any], label: str, by: str = "visitors") -> str:
    rows = breakdown["rows"][:5]
    if not rows:
        return f"{label}: none."
    return (
        f"{label}: "
        + ", ".join(f"{row['value'] or '(none)'} {row[by]:,}" for row in rows)
        + "."
    )
