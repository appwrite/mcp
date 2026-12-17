//! Hosted-only OTLP metrics and Sentry error reporting. User inputs never become unbounded labels.
use super::*;
use axum::{
    body::{Body, to_bytes},
    extract::Request,
    http::{Method, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response as HttpResponse},
};
use opentelemetry::{
    KeyValue as K,
    metrics::{Counter, Histogram, MeterProvider, UpDownCounter},
};
use opentelemetry_sdk::{Resource, metrics::SdkMeterProvider};
use std::{
    collections::HashMap,
    sync::{LazyLock, OnceLock},
    time::Instant,
};
use sysinfo::{ProcessesToUpdate, System};
pub fn init_sentry(version: &str) -> Option<sentry::ClientInitGuard> {
    let raw = env::var("SENTRY_DSN").ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    let Ok(dsn) = raw.parse() else {
        eprintln!("Sentry disabled: invalid SENTRY_DSN");
        return None;
    };
    let mut options = sentry::ClientOptions::new()
        .release(env::var("SENTRY_RELEASE").unwrap_or_else(|_| version.to_owned()));
    options.dsn = Some(dsn);
    options.environment = env::var("SENTRY_ENVIRONMENT").ok().map(Into::into);
    Some(sentry::init(options))
}

// Report only bounded metadata. Request arguments and upstream messages can contain user data.
pub fn report_failure(code: u16) {
    if code == 0 || code >= 500 {
        sentry::with_scope(
            |scope| {
                scope.set_tag("appwrite.error_code", code.to_string());
                scope.set_tag(
                    "mcp.error_category",
                    if code == 0 {
                        "connection"
                    } else {
                        "appwrite_5xx"
                    },
                );
            },
            || sentry::capture_message("Appwrite request failed", sentry::Level::Error),
        );
    }
}

pub fn report_model_drift(tool: &str) {
    sentry::with_scope(
        |scope| {
            scope.set_tag("mcp.tool", tool);
            scope.set_tag("mcp.error_category", "sdk_validation");
        },
        || sentry::capture_message("Unexpected Appwrite response model", sentry::Level::Warning),
    );
}

type Counters = HashMap<&'static str, Counter<u64>>;
type Histograms = HashMap<&'static str, Histogram<f64>>;
static METRICS: OnceLock<Metrics> = OnceLock::new();
struct Metrics {
    _provider: SdkMeterProvider,
    counters: Counters,
    hist: Histograms,
    active: UpDownCounter<i64>,
    total: UpDownCounter<i64>,
}
fn client(name: &str) -> &'static str {
    static ALIASES: LazyLock<Vec<(&str, &str)>> = LazyLock::new(|| {
        serde_json::from_str(include_str!("../generated/known_mcp_clients.json")).unwrap()
    });
    if name.is_empty() {
        return "unknown";
    }
    let key = name
        .chars()
        .take(64)
        .collect::<String>()
        .to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    ALIASES
        .iter()
        .find(|(alias, _)| {
            key.strip_prefix(alias)
                .is_some_and(|s| s.is_empty() || s.starts_with('-'))
        })
        .map_or("other", |x| x.1)
}
fn http_client(headers: &axum::http::HeaderMap) -> &'static str {
    headers
        .get("user-agent")
        .and_then(|s| s.to_str().ok())
        .map(client)
        .unwrap_or("unknown")
}
pub async fn init(version: String) {
    if ![
        "OTEL_EXPORTER_OTLP_ENDPOINT",
        "OTEL_EXPORTER_OTLP_METRICS_ENDPOINT",
    ]
    .iter()
    .any(|k| env::var(k).is_ok_and(|s| !s.trim().is_empty()))
    {
        return;
    }
    if tokio::task::spawn_blocking(move || setup(version))
        .await
        .ok()
        != Some(true)
    {
        eprintln!("OTLP metrics initialization failed");
    }
}
fn setup(version: String) -> bool {
    let Ok(exporter) = opentelemetry_otlp::MetricExporter::builder()
        .with_http()
        .build()
    else {
        return false;
    };
    let resource = Resource::builder()
        .with_service_name(
            env::var("OTEL_SERVICE_NAME").unwrap_or_else(|_| "mcp-server-appwrite".into()),
        )
        .with_attributes([
            K::new("service.namespace", "appwrite"),
            K::new("service.version", version.clone()),
            K::new(
                "service.instance.id",
                env::var("HOSTNAME").unwrap_or_else(|_| uuid::Uuid::new_v4().to_string()),
            ),
        ])
        .build();
    let provider = SdkMeterProvider::builder()
        .with_resource(resource)
        .with_periodic_exporter(exporter)
        .build();
    let meter = provider.meter("mcp_server_appwrite");
    let mut counters = Counters::new();
    for (name, unit) in [
        ("handshake", "{handshake}"),
        ("messages.received", "{message}"),
        ("skills.served", "{response}"),
        ("jsonrpc.errors", "{error}"),
        ("tool.calls", "{call}"),
        ("tool.errors", "{error}"),
        ("tool.hallucination", "{call}"),
        ("tool.search.empty", "{search}"),
        ("elicitation", "{request}"),
        ("apps.views", "{call}"),
        ("apps.writes", "{call}"),
        ("token.usage", "{token}"),
        ("session.disconnects", "{disconnect}"),
        ("events.ingress", "{delivery}"),
        ("events.deliveries", "{event}"),
        ("events.subscriptions", "{subscription}"),
    ] {
        counters.insert(
            name,
            meter
                .u64_counter(format!("mcp.{name}"))
                .with_unit(unit)
                .build(),
        );
    }
    let mut hist = Histograms::new();
    for (name, unit) in [
        ("session.duration", "s"),
        ("message.latency", "s"),
        ("message.size", "By"),
        ("tool.duration", "s"),
        ("tool.result.size", "By"),
        ("token.usage.per.call", "{token}"),
    ] {
        let buckets = match unit {
            "By" => include_str!("../generated/byte_buckets.json"),
            "s" => include_str!("../generated/latency_buckets.json"),
            _ => include_str!("../generated/token_buckets.json"),
        };
        hist.insert(
            name,
            meter
                .f64_histogram(format!("mcp.{name}"))
                .with_unit(unit)
                .with_boundaries(serde_json::from_str(buckets).unwrap())
                .build(),
        );
    }
    let active = meter
        .i64_up_down_counter("mcp.tool.inflight")
        .with_unit("{call}")
        .build();
    let total = meter
        .i64_up_down_counter("mcp.tool.inflight.total")
        .with_unit("{call}")
        .build();
    meter
        .u64_observable_gauge("mcp.server.info")
        .with_unit("{server}")
        .with_callback(move |o| {
            o.observe(
                1,
                &[
                    K::new("version", version.clone()),
                    K::new("transport", "http"),
                ],
            )
        })
        .build();
    meter
        .u64_observable_gauge("mcp.active_sessions")
        .with_unit("{session}")
        .with_callback(|o| {
            let Ok(mut activity) = ACTIVITY.lock() else {
                return;
            };
            let now = Instant::now();
            activity.users.retain(|_, expiry| *expiry > now);
            o.observe(activity.users.len() as u64, &[]);
        })
        .build();
    meter
        .u64_observable_gauge("mcp.active_sessions.by_client")
        .with_unit("{session}")
        .with_callback(|o| {
            let now = Instant::now();
            let mut idle = Vec::new();
            let mut counts = HashMap::<&'static str, u64>::new();
            if let Ok(mut activity) = ACTIVITY.lock() {
                activity.sessions.retain(|(client, _), (first, expiry)| {
                    if *expiry > now {
                        *counts.entry(client).or_default() += 1;
                        return true;
                    }
                    idle.push((*client, *first, *expiry));
                    false
                });
            }
            for (client, first, expiry) in idle {
                ended(client, first, expiry);
            }
            for (client, count) in counts {
                o.observe(count, &[K::new("client_id", client)]);
            }
        })
        .build();
    meter
        .u64_observable_gauge("mcp.protocol.version.count")
        .with_unit("{session}")
        .with_callback(|o| {
            let mut counts = HashMap::<(&'static str, &'static str), u64>::new();
            if let Ok(mut activity) = ACTIVITY.lock() {
                let now = Instant::now();
                activity.versions.retain(|(version, client, _), expiry| {
                    if *expiry > now {
                        *counts.entry((version, client)).or_default() += 1;
                    }
                    *expiry > now
                });
            }
            for ((version, client), count) in counts {
                o.observe(
                    count,
                    &[K::new("version", version), K::new("client_id", client)],
                );
            }
        })
        .build();
    if let (Ok(pid), Ok(mut sys)) = (sysinfo::get_current_pid(), System::new()) {
        let cpu = meter.f64_gauge("mcp.cpu.usage.percent").build();
        let mem = meter.f64_gauge("mcp.memory.usage.mb").build();
        std::thread::spawn(move || {
            loop {
                sys.refresh_processes(ProcessesToUpdate::Some(&[pid]), true);
                if let Some(p) = sys.process(pid) {
                    cpu.record(p.cpu_usage() as f64, &[]);
                    mem.record(p.memory() as f64 / 1048576., &[]);
                }
                std::thread::sleep(std::time::Duration::from_secs(10));
            }
        });
    }
    METRICS
        .set(Metrics {
            _provider: provider,
            counters,
            hist,
            active,
            total,
        })
        .is_ok()
}
// The hosted transport keeps no sessions, so a session is one caller's
// activity through one client until five minutes pass without a request.
// Subjects stay in memory and never become labels.
/// The largest request the server reads.
pub const REQUEST_LIMIT: usize = 16 * 1024 * 1024;
const WINDOW: std::time::Duration = std::time::Duration::from_secs(300);
#[derive(Default)]
struct Activity {
    users: HashMap<String, Instant>,
    sessions: HashMap<(&'static str, String), (Instant, Instant)>,
    versions: HashMap<(&'static str, &'static str, String), Instant>,
}
static ACTIVITY: LazyLock<std::sync::Mutex<Activity>> = LazyLock::new(Default::default);
fn active(client: &'static str, subject: &str, version: Option<&'static str>) -> bool {
    let Ok(mut activity) = ACTIVITY.lock() else {
        return false;
    };
    let now = Instant::now();
    let expiry = now + WINDOW;
    activity.users.insert(subject.into(), expiry);
    if let Some(version) = version {
        activity
            .versions
            .insert((version, client, subject.into()), expiry);
    }
    let previous = activity
        .sessions
        .get(&(client, subject.to_owned()))
        .copied();
    // A caller who returns after the idle window starts a new session, even
    // when the gauge has not yet collected the old one.
    let live = previous.filter(|(_, old)| *old > now);
    let first = live.map_or(now, |(first, _)| first);
    activity
        .sessions
        .insert((client, subject.into()), (first, expiry));
    drop(activity);
    if let Some((first, old)) = previous
        && old <= now
    {
        ended(client, first, old);
    }
    live.is_none()
}
// The session lasted until its idle window began.
fn ended(client: &'static str, first: Instant, expiry: Instant) {
    if let Some(m) = METRICS.get() {
        let last = expiry.checked_sub(WINDOW).unwrap_or(first);
        let duration = last.saturating_duration_since(first);
        m.hist["session.duration"].record(duration.as_secs_f64(), &[]);
        m.counters["session.disconnects"]
            .add(1, &[K::new("client_id", client), K::new("reason", "idle")]);
    }
}
pub fn subscription(
    operation: &'static str,
    outcome: &'static str,
    event: Option<&'static str>,
    reason: Option<i32>,
) {
    if let Some(m) = METRICS.get() {
        let mut labels = vec![K::new("operation", operation), K::new("outcome", outcome)];
        if let Some(event) = event {
            labels.push(K::new("event", event));
        }
        if let Some(code) = reason {
            labels.push(K::new("reason", code.to_string()));
        }
        m.counters["events.subscriptions"].add(1, &labels);
    }
}
pub fn delivery(
    event: Option<&'static str>,
    outcome: &'static str,
    reason: Option<&'static str>,
    mode: &'static str,
) {
    if let Some(m) = METRICS.get() {
        let mut labels = vec![K::new("outcome", outcome), K::new("mode", mode)];
        if let Some(event) = event {
            labels.push(K::new("event", event));
        }
        if let Some(reason) = reason {
            labels.push(K::new("reason", reason));
        }
        m.counters["events.deliveries"].add(1, &labels);
    }
}
pub fn ingress(outcome: &'static str, reason: Option<&'static str>, event: Option<&str>) {
    if let Some(m) = METRICS.get() {
        let mut labels = vec![K::new("outcome", outcome)];
        if let Some(reason) = reason {
            labels.push(K::new("reason", reason));
        }
        if let Some(event) = event {
            labels.push(K::new("event", event.to_owned()));
        }
        m.counters["events.ingress"].add(1, &labels);
    }
}
pub fn rejected() {
    if let Some(m) = METRICS.get() {
        m.counters["handshake"].add(
            1,
            &[
                K::new("status", "failure"),
                K::new("client_id", "unknown"),
                K::new("reason", "invalid_token"),
            ],
        );
    }
}
const METHODS: [&str; 15] = [
    "tools/list",
    "tools/call",
    "skills/list",
    "skills/get",
    "resources/read",
    "resources/list",
    "resources/templates/list",
    "initialize",
    "ping",
    "server/discover",
    "notifications/initialized",
    "events/list",
    "events/subscribe",
    "events/unsubscribe",
    "events/stream",
];
fn known(method: &str) -> &'static str {
    METHODS
        .iter()
        .find(|name| **name == method)
        .copied()
        .unwrap_or("unknown")
}
#[derive(serde::Deserialize)]
struct Envelope<'a> {
    #[serde(borrow)]
    method: Option<std::borrow::Cow<'a, str>>,
}
pub async fn message(mut req: Request, next: Next) -> HttpResponse {
    let Some(m) = METRICS.get() else {
        return next.run(req).await;
    };
    let start = Instant::now();
    let label = http_client(req.headers());
    let mut method = req
        .headers()
        .get("mcp-method")
        .and_then(|s| s.to_str().ok())
        .map_or("unknown", known);
    let version = req
        .headers()
        .get("mcp-protocol-version")
        .and_then(|s| s.to_str().ok())
        .and_then(|sent| {
            ProtocolVersion::KNOWN_VERSIONS
                .iter()
                .map(ProtocolVersion::as_str)
                .find(|known| *known == sent)
        });
    let started = req
        .extensions()
        .get::<auth::Verified>()
        .map(|user| string(&user.1["sub"]))
        .is_some_and(|subject| !subject.is_empty() && active(label, subject, version));
    // Clients older than 2026-07-28 send no Mcp-Method header.
    if method == "unknown" && req.method() == Method::POST {
        let (parts, body) = req.into_parts();
        let Ok(bytes) = to_bytes(body, REQUEST_LIMIT).await else {
            return StatusCode::PAYLOAD_TOO_LARGE.into_response();
        };
        if let Ok(envelope) = serde_json::from_slice::<Envelope>(&bytes) {
            method = envelope.method.as_deref().map_or("unknown", known);
        }
        req = Request::from_parts(parts, Body::from(bytes));
    }
    let length = |h: &axum::http::HeaderMap, direction: &'static str| {
        if let Some(size) = h
            .get("content-length")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.parse::<u64>().ok())
        {
            m.hist["message.size"].record(size as f64, &[K::new("direction", direction)]);
        }
    };
    length(req.headers(), "input");
    let mut resp = next.run(req).await;
    // A JSON-RPC error is a small JSON body, usually with HTTP 200. Results
    // and streams pass through unread.
    // The Content-Length header is added after this layer, so ask the body.
    let size = axum::body::HttpBody::size_hint(resp.body()).exact();
    if let Some(size) = size {
        m.hist["message.size"].record(size as f64, &[K::new("direction", "output")]);
    }
    let small = size.is_some_and(|size| size <= 4096);
    let mut code = (!resp.status().is_success()).then_some(-32603);
    if small {
        let (parts, body) = resp.into_parts();
        let bytes = to_bytes(body, 4096).await.unwrap_or_default();
        if let Ok(reply) = serde_json::from_slice::<V>(&bytes)
            && let Some(error) = reply["error"]["code"].as_i64()
        {
            code = Some(error);
        }
        resp = HttpResponse::from_parts(parts, Body::from(bytes));
    }
    let outcome = if code.is_none() { "success" } else { "error" };
    if let Some(code) = code {
        let (code, name) = match code {
            -32700 => ("-32700", "ParseError"),
            -32600 => ("-32600", "InvalidRequest"),
            -32601 => ("-32601", "MethodNotFound"),
            -32602 => ("-32602", "InvalidParams"),
            -32603 => ("-32603", "InternalError"),
            _ => ("other", "ServerError"),
        };
        m.counters["jsonrpc.errors"].add(
            1,
            &[K::new("error_code", code), K::new("error_message", name)],
        );
    }
    // Newer clients never initialize, so a new session counts as the handshake.
    if started || method == "initialize" {
        m.counters["handshake"].add(1, &[K::new("status", outcome), K::new("client_id", label)]);
    }
    let attr = K::new("msg_type", method);
    m.hist["message.latency"].record(start.elapsed().as_secs_f64(), std::slice::from_ref(&attr));
    m.counters["messages.received"].add(
        1,
        &[attr, K::new("client_id", label), K::new("outcome", outcome)],
    );
    resp
}
fn mcp_client(ctx: &Ctx) -> &'static str {
    ctx.client_info()
        .map(|c| client(&c.name))
        .unwrap_or("unknown")
}

// Some hosts identify only their SDK in clientInfo. Use a known HTTP alias in that case.
fn skill_client(ctx: &Ctx) -> &'static str {
    let name = mcp_client(ctx);
    if !matches!(name, "unknown" | "other") {
        return name;
    }
    match ctx
        .extensions
        .get::<axum::http::request::Parts>()
        .map(|p| http_client(&p.headers))
    {
        None | Some("unknown" | "other") => name,
        Some(agent) => agent,
    }
}

// Hosts can prefetch and cache SKILL.md. A read only measures delivery.
pub fn skill_served(ctx: &Ctx, operation: &'static str, skill: Option<&skills::Embedded>) {
    if let Some(m) = METRICS.get() {
        let mut labels = vec![
            K::new("client_id", skill_client(ctx)),
            K::new("operation", operation),
        ];
        if let Some(skill) = skill {
            labels.push(K::new(
                "skill_name",
                skill.manifest.frontmatter.name.clone(),
            ));
        }
        m.counters["skills.served"].add(1, &labels);
    }
}

pub struct Tool {
    name: K,
    client: K,
    catalog: K,
    start: Instant,
    input: usize,
    metrics: &'static Metrics,
}
impl Tool {
    pub fn start(state: &State, ctx: &Ctx, name: &str, a: &V) -> Option<Self> {
        let m = METRICS.get()?;
        let known = state.tools[1]
            .tools
            .iter()
            .find(|t| t.name == name)
            .map_or("unknown", |t| t.name.as_ref());
        let tool = state
            .index
            .route(string(arg(a, "tool_name")))
            .map_or("unknown", |r| r.name.as_str());
        let name = K::new("tool_name", known.to_owned());
        m.active.add(1, std::slice::from_ref(&name));
        m.total.add(1, &[]);
        Some(Self {
            name,
            metrics: m,
            client: K::new("client_id", mcp_client(ctx)),
            catalog: K::new("catalog_tool", tool.to_owned()),
            input: a.to_string().chars().count(),
            start: Instant::now(),
        })
    }
    pub fn finish(self, tool: &str, a: &V, params: &V, result: &V, category: Option<&'static str>) {
        let m = self.metrics;
        let error = result["isError"] == true;
        let outcome = if error { "error" } else { "success" };
        let status = K::new("status", outcome);
        let count = |name: &'static str, mut labels: Vec<K>| {
            labels.push(self.client.clone());
            m.counters[name].add(1, &labels);
        };
        // A label is a registered name or a bounded stand-in, never raw input.
        let listed = |value: &V, names: &[&str]| {
            let value = string(value);
            if names.contains(&value) {
                value.to_owned()
            } else {
                "invalid".into()
            }
        };
        // The attempted name is caller input, so only where it missed is a label.
        if self.name.value.as_str() == "unknown" {
            count("tool.hallucination", vec![K::new("surface", "public")]);
        } else if self.catalog.value.as_str() == "unknown"
            && tool.ends_with("_tool")
            && !string(arg(a, "tool_name")).is_empty()
        {
            count("tool.hallucination", vec![K::new("surface", "catalog")]);
        }
        let action = string(&params["inputResponses"]["confirm"]["action"]);
        if result.get("inputRequests").is_some() {
            count("elicitation", vec![K::new("outcome", "offered")]);
        } else if !action.is_empty() {
            let answer = match action {
                "accept" => "accepted",
                "cancel" => "cancelled",
                _ => "declined",
            };
            count("elicitation", vec![K::new("outcome", answer)]);
        }
        match tool {
            "appwrite_search_tools"
                if string(&result["content"][0]["text"]).starts_with("No Appwrite tools") =>
            {
                count("tool.search.empty", vec![])
            }
            "appwrite_show" => {
                let origin = if params["_meta"]["io.appwrite/origin"] == "view" {
                    "view"
                } else {
                    "model"
                };
                count(
                    "apps.views",
                    vec![
                        K::new("view", listed(&a["view"], &views::VIEWS)),
                        K::new("origin", origin),
                        status.clone(),
                    ],
                )
            }
            "appwrite_view_write" => count(
                "apps.writes",
                vec![
                    K::new("action", listed(&a["tool_name"], &views::WRITES)),
                    status.clone(),
                ],
            ),
            _ => {}
        }
        let attrs = std::slice::from_ref(&self.name);
        m.hist["tool.duration"].record(self.start.elapsed().as_secs_f64(), attrs);
        m.counters["tool.calls"].add(1, &[self.name.clone(), self.client.clone(), status]);
        if error {
            m.counters["tool.errors"].add(
                1,
                &[
                    self.name.clone(),
                    self.catalog.clone(),
                    self.client.clone(),
                    K::new("error_type", "tool_error"),
                    K::new("error_category", category.unwrap_or("internal")),
                ],
            );
        }
        let output = result["content"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|part| string(&part["text"]).chars().count())
            .sum::<usize>();
        let mut total = 0;
        for (dir, size) in [("input", self.input), ("output", output)] {
            if size > 0 {
                let tokens = (size as u64 / 4).max(1);
                total += tokens;
                m.counters["token.usage"]
                    .add(tokens, &[self.name.clone(), K::new("direction", dir)]);
            }
        }
        m.hist["token.usage.per.call"].record(total as f64, attrs);
        m.hist["tool.result.size"].record(output as f64, attrs);
    }
}
impl Drop for Tool {
    fn drop(&mut self) {
        self.metrics
            .active
            .add(-1, std::slice::from_ref(&self.name));
        self.metrics.total.add(-1, &[]);
    }
}
