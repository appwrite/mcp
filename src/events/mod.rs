//! HTTP-only MCP event extension, served when sealing keys are configured. Protocol methods run inside bearer validation.
//! Ingress has its own bound envelope and signature verification.
mod delivery;
mod envelope;
mod ingress;
mod projection;
mod subscriptions;
use super::*;
use axum::{
    Json, Router,
    body::{Body, to_bytes},
    extract::{Request, State as Shared},
    http::{StatusCode, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Response as Http},
    routing::post,
};
use std::sync::LazyLock;
use tokio::sync::Semaphore;

static CATALOG: LazyLock<V> = LazyLock::new(|| {
    serde_json::from_str(include_str!("../../generated/events.json")).expect("event catalog")
});
struct Events {
    server: Server,
    public: String,
    keys: envelope::Keyring,
    reads: Semaphore,
    pending: Mutex<std::collections::HashMap<String, usize>>,
    streams: Mutex<std::collections::HashMap<String, usize>>,
    bus: Option<redis::Client>,
}
// A catalog event name for a metric label, never the name a caller sent.
fn label(name: &str) -> Option<&'static str> {
    CATALOG
        .as_object()?
        .get_key_value(name)
        .map(|(key, _)| key.as_str())
}
fn expand(t: &str, a: &V) -> Option<String> {
    let mut out = t.to_owned();
    for (k, v) in a.as_object()? {
        out = out.replace(&format!("{{{k}}}"), v.as_str()?);
    }
    (!out.contains('{')).then_some(out)
}
fn patterns(spec: &V, a: &V) -> Option<Vec<String>> {
    spec["templates"]
        .as_array()?
        .iter()
        .map(|t| expand(t.as_str()?, a))
        .collect()
}
// Events are served when sealing keys are configured, and push delivery when a
// Redis URL is too. Keys that are set but unusable stop the server.
pub fn install(
    router: Router,
    server: Server,
    public: String,
) -> Result<(Router, Router), &'static str> {
    let setting = |name| env::var(name).ok().filter(|value| !value.trim().is_empty());
    let Some(keys) = setting("MCP_EVENTS_SEALING_KEYS") else {
        return Ok((router, Router::new()));
    };
    let bus = setting("MCP_EVENTS_REDIS_URL").and_then(|url| redis::Client::open(url).ok());
    let events = Arc::new(Events {
        server,
        public,
        keys: envelope::Keyring::parse(&keys).ok_or("Invalid MCP_EVENTS_SEALING_KEYS")?,
        reads: Semaphore::new(16),
        pending: Mutex::default(),
        streams: Mutex::default(),
        bus,
    });
    Ok((
        router.route_layer(from_fn_with_state(events.clone(), rpc)),
        Router::new()
            .route("/appwrite/webhooks/{id}", post(ingress::receive))
            .with_state(events),
    ))
}
async fn rpc(Shared(events): Shared<Arc<Events>>, request: Request, next: Next) -> Http {
    if request.method() != "POST" {
        return next.run(request).await;
    }
    let (parts, body) = request.into_parts();
    let Ok(bytes) = to_bytes(body, 16 * 1024 * 1024).await else {
        return StatusCode::PAYLOAD_TOO_LARGE.into_response();
    };
    let msg = serde_json::from_slice::<V>(&bytes).unwrap_or_default();
    let method = string(&msg["method"]);
    if matches!(
        method,
        "events/list" | "events/subscribe" | "events/unsubscribe" | "events/stream"
    ) && msg["jsonrpc"] == "2.0"
        && !msg["id"].is_null()
    {
        let Some(user) = parts.extensions.get::<auth::Verified>() else {
            return StatusCode::UNAUTHORIZED.into_response();
        };
        let params = &msg["params"];
        let result = if method == "events/list" {
            if !params["cursor"].is_null() {
                Err((-32602, "Invalid cursor".into()))
            } else {
                let list: Vec<_> = CATALOG
                    .as_object()
                    .unwrap()
                    .values()
                    .map(|s| {
                        let mut d = s["descriptor"].clone();
                        d["delivery"] = if events.bus.is_some() {
                            json!(["webhook", "push"])
                        } else {
                            json!(["webhook"])
                        };
                        d
                    })
                    .collect();
                Ok(json!({"events":list}))
            }
        } else if method == "events/stream" {
            return subscriptions::stream(events, user, params, &msg["id"]).await;
        } else {
            subscriptions::change(&events, user, params, method == "events/unsubscribe").await
        };
        let mut reply = json!({"jsonrpc":"2.0","id":msg["id"]});
        match result {
            Ok(value) => reply["result"] = value,
            Err((code, message)) => {
                let operation = match method {
                    "events/subscribe" => Some("subscribe"),
                    "events/unsubscribe" => Some("unsubscribe"),
                    _ => None,
                };
                if let Some(operation) = operation {
                    let event = label(string(&params["name"]));
                    telemetry::subscription(operation, "error", event, Some(code));
                }
                reply["error"] = json!({"code":code,"message":message})
            }
        };
        return Json(reply).into_response();
    }
    let response = next
        .run(Request::from_parts(parts, Body::from(bytes)))
        .await;
    if !matches!(method, "initialize" | "server/discover") || !response.status().is_success() {
        return response;
    }
    let (mut parts, body) = response.into_parts();
    let Ok(mut bytes) = to_bytes(body, 16 * 1024 * 1024).await else {
        return StatusCode::INTERNAL_SERVER_ERROR.into_response();
    };
    if let Ok(mut v) = serde_json::from_slice::<V>(&bytes)
        && v["result"]["capabilities"].is_object()
    {
        let caps = &mut v["result"]["capabilities"];
        caps["events"] = json!({});
        caps["extensions"]["io.modelcontextprotocol/events"] = json!({"listChanged":false});
        bytes = v.to_string().into();
        parts.headers.remove(header::CONTENT_LENGTH);
    }
    Http::from_parts(parts, Body::from(bytes))
}
