use super::*;
use chrono::{SecondsFormat, Utc};
use futures_util::StreamExt;
use regex::Regex;
use reqwest::Method;
use tokio::time::{Duration, Instant, sleep, timeout, timeout_at};
type Error = (i32, String);
type Result<T> = std::result::Result<T, Error>;
fn bad(message: &str) -> Error {
    (-32602, message.into())
}
fn internal(_: String) -> Error {
    (-32603, "Could not manage event subscription".into())
}
fn forbidden() -> Error {
    (-32012,"Event subscriptions need access to the project and the project:webhooks.read and project:webhooks.write scopes.".into())
}
const RESOURCE_MISSING: &str = "The subscribed resource no longer exists.";
const WEBHOOK_MISSING: &str = "The subscription webhook no longer exists.";
const LEASE_MS: i64 = 300_000;
const LEASE: Duration = Duration::from_millis(LEASE_MS.cast_unsigned());
const RENEW: Duration = Duration::from_secs(120);
const RETRY: Duration = Duration::from_secs(15);
fn upstream(status: u16, missing: &str) -> Error {
    match status {
        401 | 403 => forbidden(),
        404 => (-32011, missing.into()),
        _ => internal(String::new()),
    }
}
async fn checked(req: reqwest::RequestBuilder, missing: &str) -> Result<reqwest::Response> {
    let response = req.send().await.map_err(|_| internal(String::new()))?;
    if response.status().is_success() {
        Ok(response)
    } else {
        Err(upstream(response.status().as_u16(), missing))
    }
}

// The lease begins when sealing the record, before the upstream write.
// Keep timers independent of Redis reads and heartbeat delivery.
async fn maintain<F: Future<Output = Result<()>>>(
    mut lease: Instant,
    renew: impl Fn() -> F,
    notify: impl Fn(&str, V) -> bool,
) {
    let mut delay = RENEW;
    loop {
        let expiry = lease + LEASE;
        let attempt = async {
            sleep(delay).await;
            let issued = Instant::now();
            let result = timeout(Duration::from_secs(30), renew())
                .await
                .unwrap_or_else(|_| Err((-32603, "Appwrite did not answer in time".into())));
            (issued, result)
        };
        let Ok((issued, result)) = timeout_at(expiry, attempt).await else {
            notify(
                "terminated",
                json!({"error":{"code":-32603,"message":"The subscription could not be renewed"}}),
            );
            return;
        };
        match result {
            Ok(()) => {
                lease = issued;
                delay = RENEW;
            }
            Err((code, message)) => {
                let mut error = json!({"code":code,"message":message});
                if code == -32011 {
                    error["data"] =
                        json!({"kind":if message==WEBHOOK_MISSING{"subscription"}else{"resource"}});
                }
                if matches!(code, -32011 | -32012) {
                    notify("terminated", json!({"error":error}));
                    return;
                }
                if !notify("error", json!({"error":error})) {
                    return;
                }
                delay = RETRY;
            }
        }
    }
}

fn timestamp(ms: i64) -> Result<String> {
    chrono::DateTime::from_timestamp_millis(ms)
        .map(|date| date.to_rfc3339_opts(SecondsFormat::Millis, true))
        .ok_or_else(|| bad("Invalid lease timestamp"))
}
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^MCP events( push)? \| ([^|]+) \| until (\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ) \| owner ([a-zA-Z0-9_-]{8})$").unwrap()
});
static ID: LazyLock<Regex> =
    LazyLock::new(|| Regex::new("^[A-Za-z0-9][A-Za-z0-9_-]{0,35}$").unwrap());
fn validate(p: &V) -> Result<&'static V> {
    let spec = CATALOG
        .get(string(&p["name"]))
        .ok_or_else(|| (-32011, "Unknown event".into()))?;
    let schema = &spec["descriptor"]["inputSchema"];
    let args = p["arguments"]
        .as_object()
        .ok_or_else(|| bad("arguments is required"))?;
    for key in schema["required"]
        .as_array()
        .ok_or_else(|| internal("Missing event schema".into()))?
    {
        if !ID.is_match(string(&p["arguments"][string(key)])) {
            return Err(bad(&format!("Invalid {}", string(key))));
        }
    }
    for (key, value) in args {
        let prop = &schema["properties"][key];
        if prop.is_null()
            || prop["enum"]
                .as_array()
                .is_some_and(|values| !values.contains(value))
        {
            return Err(bad("Invalid event arguments"));
        }
    }
    if !p["maxAgeMs"].is_null() && !p["maxAgeMs"].is_u64() {
        return Err(bad("maxAgeMs must be a non-negative integer or null"));
    }
    Ok(spec)
}
fn principal(user: &auth::Verified) -> Result<String> {
    let c = &user.1;
    let client = ["client_id", "azp", "aud"]
        .into_iter()
        .map(|k| string(&c[k]))
        .find(|s| !s.is_empty())
        .ok_or_else(forbidden)?;
    let subject = string(&c["sub"]);
    let scope = string(&c["scope"]);
    if subject.is_empty()
        || (!scope.is_empty()
            && !scope
                .split_whitespace()
                .any(|s| matches!(s, "all" | "project:all" | "project:webhooks.write")))
    {
        return Err(forbidden());
    }
    Ok(envelope::principal(string(&c["iss"]), subject, client))
}

struct Subscription {
    events: Arc<Events>,
    account: Account,
    id: String,
    owner: String,
    spec: &'static V,
    params: V,
    push: bool,
}
impl Subscription {
    async fn new(events: Arc<Events>, user: &auth::Verified, p: &V, push: bool) -> Result<Self> {
        let spec = validate(p)?;
        let owner = principal(user)?;
        let a = &p["arguments"];
        let name = &p["name"];
        let url = string(&p["delivery"]["url"]);
        let id = if push {
            format!("sub_{}", uuid::Uuid::new_v4().simple())
        } else {
            if url.is_empty() {
                return Err(bad("delivery.url is required"));
            }
            envelope::id("sub", &json!([owner, url, name, a]))
        };
        let s = &events.server.0;
        let account = Account {
            bearer: Some(user.0.clone()),
            ..s.account.clone()
        }
        .target(s, string(&a["project_id"]), "", "")
        .await
        .map_err(|_| forbidden())?;
        Ok(Self {
            events,
            account,
            id,
            owner,
            spec,
            params: p.clone(),
            push,
        })
    }
    fn request(&self, method: Method, path: &str) -> reqwest::RequestBuilder {
        self.account.request(&self.events.server.0, method, path)
    }
    fn managed(&self, hook: &V) -> bool {
        LABEL.captures(string(&hook["name"])).is_some_and(|m| {
            m.get(1).is_some() == self.push
                && m[2] == *string(&self.params["name"])
                && m[4] == self.owner[..8]
                && m[3].parse::<chrono::DateTime<Utc>>().is_ok()
        })
    }
    async fn remove(&self) -> Result<()> {
        let path = format!("/webhooks/{}", self.id);
        let response = self
            .request(Method::GET, &path)
            .send()
            .await
            .map_err(|_| forbidden())?;
        let event = label(string(&self.params["name"]));
        if response.status() == 404 {
            if !self.push {
                telemetry::subscription("unsubscribe", "absent", event, None);
            }
            return Ok(());
        }
        if !response.status().is_success()
            || !self.managed(&response.json().await.map_err(|_| forbidden())?)
        {
            return Err(forbidden());
        }
        api::send(self.request(Method::DELETE, &path))
            .await
            .map_err(internal)?;
        if !self.push {
            telemetry::subscription("unsubscribe", "removed", event, None);
        }
        Ok(())
    }
    async fn prepare(&self) -> Result<bool> {
        let a = &self.params["arguments"];
        let access = expand(string(&self.spec["access"]), a).ok_or_else(forbidden)?;
        let mut req = self.request(Method::GET, &access);
        if access == "/users" {
            req = req.query(&[
                ("queries[]", string(&self.spec["params"]["queries"][0])),
                ("total", "false"),
            ]);
        }
        checked(req, RESOURCE_MISSING).await?;
        let mut offset = 0;
        let mut exists = false;
        let mut expired = Vec::new();
        loop {
            let queries = [
                (
                    "queries[]",
                    json!({"method":"limit","values":[100]}).to_string(),
                ),
                (
                    "queries[]",
                    json!({"method":"offset","values":[offset]}).to_string(),
                ),
            ];
            let page = checked(
                self.request(Method::GET, "/webhooks").query(&queries),
                RESOURCE_MISSING,
            )
            .await?
            .json::<V>()
            .await
            .map_err(|_| internal(String::new()))?;
            let hooks = page["webhooks"]
                .as_array()
                .ok_or_else(|| internal(String::new()))?;
            for hook in hooks {
                let id = string(&hook["$id"]);
                if id == self.id {
                    if !self.managed(hook) {
                        return Err(forbidden());
                    }
                    exists = true
                } else if id.len() == 36
                    && id.starts_with("sub_")
                    && id[4..].bytes().all(|b| b.is_ascii_hexdigit())
                    && let Some(m) = LABEL.captures(string(&hook["name"]))
                    && m[4] == self.owner[..8]
                    && let Ok(exp) = m[3].parse::<chrono::DateTime<Utc>>()
                    && exp.timestamp() + if m.get(1).is_some() { 60 } else { 600 }
                        < Utc::now().timestamp()
                {
                    expired.push((id.to_owned(), label(m[2].trim())));
                }
            }
            if hooks.len() < 100 {
                break;
            }
            offset += hooks.len();
        }
        for (id, event) in expired {
            if api::send(self.request(Method::DELETE, &format!("/webhooks/{id}")))
                .await
                .is_ok()
            {
                telemetry::subscription("cleanup", "removed", event, None);
            }
        }
        Ok(exists)
    }
    async fn save(&self, ttl: i64, renew: bool) -> Result<V> {
        let id = &self.id;
        let key = &self.events.keys.0[0];
        let name = string(&self.params["name"]);
        let a = &self.params["arguments"];
        let expires = Utc::now().timestamp_millis() + ttl;
        let refresh = timestamp(expires - ttl / 10)?;
        let context = json!({"server":self.events.public,"tenant":a["project_id"],"resource":id});
        let d = &self.params["delivery"];
        let delivery = if self.push {
            json!({"mode":"push"})
        } else {
            json!({"mode":"webhook","url":d["url"],"secret":d["secret"]})
        };
        let record = json!({"version":1,"id":id,"principal":self.owner,"event":{"name":name,"arguments":a},"delivery":delivery,"lease":{"expiresAt":timestamp(expires)?,"refreshBefore":refresh},"extensions":{}});
        let password = key.seal(&context, &record).map_err(internal)?;
        let exists = self.prepare().await?;
        if renew && !exists {
            return Err((-32011, WEBHOOK_MISSING.into()));
        }
        if self.push && exists && !renew {
            return Err(forbidden());
        }
        if !self.push {
            delivery::verify(&record).await.map_err(|e| (-32015, e))?
        }
        let until = chrono::DateTime::from_timestamp((expires + 999) / 1000, 0)
            .ok_or_else(|| bad("Invalid lease expiry"))?
            .to_rfc3339_opts(SecondsFormat::Secs, true);
        let label = format!(
            "MCP events{} | {name} | until {until} | owner {}",
            if self.push { " push" } else { "" },
            &self.owner[..8]
        );
        let secret = key.signing_key(id);
        let mut body = json!({"url":format!("{}/appwrite/webhooks/{id}",self.events.public),"name":label,"events":patterns(self.spec,a).ok_or_else(forbidden)?,"enabled":true,"tls":true,"authUsername":"mcp-events","authPassword":password});
        let req = if exists {
            checked(
                self.request(Method::PATCH, &format!("/webhooks/{id}/secret"))
                    .json(&json!({"secret":secret})),
                WEBHOOK_MISSING,
            )
            .await?;
            self.request(Method::PUT, &format!("/webhooks/{id}"))
        } else {
            body["secret"] = json!(secret);
            body["webhookId"] = json!(id);
            self.request(Method::POST, "/webhooks")
        };
        checked(req.json(&body), WEBHOOK_MISSING).await?;
        if !self.push {
            let outcome = if exists { "refreshed" } else { "created" };
            telemetry::subscription("subscribe", outcome, super::label(name), None);
        }
        Ok(json!({"id":id,"refreshBefore":refresh,"cursor":null,"truncated":false}))
    }
}

pub(super) async fn change(
    events: &Arc<Events>,
    user: &auth::Verified,
    p: &V,
    remove: bool,
) -> Result<V> {
    validate(p)?;
    if remove {
        Subscription::new(events.clone(), user, p, false)
            .await?
            .remove()
            .await?;
        return Ok(json!({}));
    }
    let d = &p["delivery"];
    if d.get("mode").is_some_and(|m| m != "webhook") {
        return Err((-32014, "For push, open an events/stream".into()));
    }
    delivery::secret(string(&d["secret"])).ok_or_else(|| bad("Invalid delivery.secret"))?;
    let ttl = if p["ttlMs"].is_null() {
        3600000
    } else {
        p["ttlMs"]
            .as_u64()
            .filter(|v| *v > 0)
            .ok_or_else(|| bad("ttlMs must be a positive integer or null"))?
            .clamp(300000, 86400000) as i64
    };
    delivery::destination(string(&d["url"]))
        .await
        .map_err(|e| (-32015, e))?;
    Subscription::new(events.clone(), user, p, false)
        .await?
        .save(ttl, false)
        .await
}

pub(super) async fn stream(events: Arc<Events>, user: &auth::Verified, p: &V, id: &V) -> Http {
    let response = open(events, user, p, id).await;
    response.unwrap_or_else(|(code, message)| {
        telemetry::subscription("stream", "error", label(string(&p["name"])), Some(code));
        Json(json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}}))
            .into_response()
    })
}
async fn open(events: Arc<Events>, user: &auth::Verified, p: &V, id: &V) -> Result<Http> {
    use axum::response::sse::{Event, Sse};
    let bus = events
        .bus
        .as_ref()
        .ok_or_else(|| (-32601, "Method not found".into()))?;
    if !p["cursor"].is_null() && !p["cursor"].is_string() {
        return Err(bad("cursor must be a string or null"));
    }
    let sub = Subscription::new(events.clone(), user, p, true).await?;
    let event = label(string(&p["name"]));
    let mut slots = events.streams.lock().await;
    if slots.values().sum::<usize>() >= 1000
        || slots.get(&sub.owner).copied().unwrap_or_default() >= 25
    {
        return Err((-32013, "Stream limit reached".into()));
    }
    *slots.entry(sub.owner.clone()).or_default() += 1;
    drop(slots);
    let id = id.clone();
    let final_response = json!({"jsonrpc":"2.0","id":id,"result":{"_meta":{}}});
    let expires = user.1["exp"].as_i64().ok_or_else(forbidden)?;
    let (tx, mut rx) = tokio::sync::mpsc::channel::<V>(32);
    let (ready, opened) = tokio::sync::oneshot::channel();
    let bus = bus.clone();
    tokio::spawn(async move {
        let channel = format!("mcp:events:{}", sub.id);
        let connect = || async {
            let mut connection = bus
                .get_async_pubsub()
                .await
                .map_err(|_| internal(String::new()))?;
            connection
                .subscribe(&channel)
                .await
                .map_err(|_| internal(String::new()))?;
            Ok::<_, Error>(connection)
        };
        let init = async {
            let c = connect().await?;
            let issued = Instant::now();
            sub.save(LEASE_MS, false).await?;
            Ok::<_, Error>((c, issued))
        };
        let start = timeout(Duration::from_secs(30), init)
            .await
            .unwrap_or_else(|_| Err(internal(String::new())));
        match start {
            Err(e) => {
                let _ = ready.send(Err(e));
            }
            Ok((mut connection, issued)) => {
                let _ = ready.send(Ok(()));
                let notify = |kind: &str, mut params: V| {
                    params["_meta"]["io.modelcontextprotocol/subscriptionId"] = id.clone();
                    tx.try_send(json!({"jsonrpc":"2.0","method":format!("notifications/events/{kind}"),"params":params})).is_ok()
                };
                let listen = async {
                    let mut truncated = false;
                    loop {
                        if !notify("active", json!({"cursor":null,"truncated":truncated})) {
                            return;
                        }
                        {
                            let mut messages = connection.on_message();
                            while let Some(message) = messages.next().await {
                                if let Ok(v) =
                                    serde_json::from_slice::<V>(message.get_payload_bytes())
                                    && v.is_object()
                                {
                                    if !notify("event", v) {
                                        return;
                                    }
                                    telemetry::delivery(event, "delivered", None, "push");
                                }
                            }
                        }
                        if !notify(
                            "error",
                            json!({"error":{"code":-32603,"message":"Event bus connection lost"}}),
                        ) {
                            return;
                        }
                        loop {
                            sleep(RETRY).await;
                            if let Ok(Ok(new)) = timeout(Duration::from_secs(10), connect()).await {
                                connection = new;
                                truncated = true;
                                break;
                            }
                        }
                    }
                };
                let heartbeat = async {
                    loop {
                        sleep(Duration::from_secs(25)).await;
                        if !notify("heartbeat", json!({"cursor":null})) {
                            return;
                        }
                    }
                };
                let remaining = expires
                    .saturating_sub(Utc::now().timestamp() + 60)
                    .max(0)
                    .cast_unsigned();
                let outcome = tokio::select! {
                    biased;
                    _=tx.closed()=>"closed",
                    _=listen=>"closed",
                    _=sleep(Duration::from_secs(remaining))=>"expired",
                    _=maintain(issued,|| async {sub.save(LEASE_MS,true).await.map(|_|())},notify)=>"terminated",
                    _=heartbeat=>"closed",
                };
                telemetry::subscription("stream", outcome, event, None);
            }
        }
        // Drain queued notifications before the final response. A disconnected
        // client has already dropped the SSE body and cannot receive a result.
        drop(tx);
        let _ = timeout(Duration::from_secs(10), sub.remove()).await;
        let mut slots = events.streams.lock().await;
        if let Some(n) = slots.get_mut(&sub.owner) {
            *n -= 1;
            if *n == 0 {
                slots.remove(&sub.owner);
            }
        }
    });
    opened.await.map_err(|_| internal(String::new()))??;
    telemetry::subscription("stream", "opened", event, None);
    Ok(Sse::new(async_stream::stream! {
        while let Some(value)=rx.recv().await{
            yield Ok::<_,std::convert::Infallible>(Event::default().data(value.to_string()))
        }
        yield Ok(Event::default().data(final_response.to_string()));
    })
    .into_response())
}

// Virtual time exercises multiple five-minute leases without test-only
// configuration in the public server or a real wait in the HTTP suite.
#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[tokio::test(start_paused = true)]
    async fn transient_renewals_retry_then_return_to_normal_schedule() {
        let start = Instant::now();
        let calls = RefCell::new(Vec::new());
        let messages = RefCell::new(Vec::new());
        maintain(
            start,
            || async {
                let i = {
                    let mut v = calls.borrow_mut();
                    v.push(start.elapsed().as_secs());
                    v.len()
                };
                match i {
                    1 => Err(upstream(503, RESOURCE_MISSING)),
                    2 => std::future::pending().await,
                    3 => Ok(()),
                    _ => Err(upstream(403, RESOURCE_MISSING)),
                }
            },
            |method, p| {
                messages
                    .borrow_mut()
                    .push((method.to_owned(), p["error"]["code"].as_i64().unwrap()));
                true
            },
        )
        .await;
        assert_eq!(*calls.borrow(), [120, 135, 180, 300]);
        assert_eq!(
            *messages.borrow(),
            [
                ("error".into(), -32603),
                ("error".into(), -32603),
                ("terminated".into(), -32012)
            ]
        );
    }

    #[tokio::test(start_paused = true)]
    async fn lost_webhook_and_resource_end_immediately() {
        for (missing, kind) in [
            (RESOURCE_MISSING, "resource"),
            (WEBHOOK_MISSING, "subscription"),
        ] {
            let start = Instant::now();
            let called = std::cell::Cell::new(false);
            maintain(
                start,
                || async { Err(upstream(404, missing)) },
                |method, p| {
                    called.set(true);
                    assert_eq!(method, "terminated");
                    assert_eq!(p["error"]["code"], -32011);
                    assert_eq!(p["error"]["data"]["kind"], kind);
                    true
                },
            )
            .await;
            assert!(called.get());
            assert_eq!(start.elapsed(), RENEW);
        }
    }

    #[tokio::test(start_paused = true)]
    async fn repeated_timeouts_end_only_at_expiry() {
        let start = Instant::now();
        let terminated = std::cell::Cell::new(false);
        maintain(start, std::future::pending, |method, p| {
            assert_eq!(p["error"]["code"], -32603);
            if method == "terminated" {
                assert!(start.elapsed() >= LEASE);
                terminated.set(true);
            }
            true
        })
        .await;
        assert!(terminated.get());
        assert_eq!(start.elapsed(), LEASE);
    }
}
