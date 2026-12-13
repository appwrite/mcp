use super::*;
use axum::extract::Path;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use sha2::{Digest, Sha256};
use tokio::time::{Duration, timeout};

// See docs/events.md, "Always answer 2xx". Appwrite pauses a webhook
// after repeated non-2xx responses. Acknowledging a signed delivery and
// reporting whether the event reached a listener are separate decisions.
fn dropped(reason: &'static str, name: Option<&str>) -> Http {
    telemetry::ingress("dropped", Some(reason), name);
    Json(json!({"status":"dropped","reason":reason})).into_response()
}
fn rejected(reason: &'static str) -> Http {
    telemetry::ingress("rejected", Some(reason), None);
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({"status":"rejected","reason":reason})),
    )
        .into_response()
}
fn accepted(name: &str, event: &V) -> Http {
    telemetry::ingress("accepted", None, Some(name));
    Json(json!({"status":"accepted","eventId":event["eventId"]})).into_response()
}

pub(super) async fn receive(
    Shared(events): Shared<Arc<Events>>,
    Path(id): Path<String>,
    req: Request,
) -> Http {
    let (parts, body) = req.into_parts();
    let header = |name: &str| {
        parts
            .headers
            .get(name)
            .and_then(|v| v.to_str().ok())
            .unwrap_or_default()
    };
    let keys = &events.keys;
    let Some(auth) = header("authorization")
        .split_once(' ')
        .filter(|(k, _)| k.eq_ignore_ascii_case("basic"))
        .and_then(|(_, v)| STANDARD.decode(v).ok())
        .and_then(|v| String::from_utf8(v).ok())
    else {
        return rejected("credentials");
    };
    let Some((_, token)) = auth.split_once(':') else {
        return rejected("credentials");
    };
    let project = header("x-appwrite-webhook-project-id");
    let context = json!({"server":events.public,"tenant":project,"resource":id});
    let Some(record) = keys.open(token, &context) else {
        return rejected("envelope");
    };
    let read = async {
        let _slot = events.reads.acquire().await.ok()?;
        to_bytes(body, 2 * 1024 * 1024).await.ok()
    };
    let Ok(Some(bytes)) = timeout(Duration::from_secs(10), read).await else {
        return dropped("unread", None);
    };
    let url = format!("{}/appwrite/webhooks/{id}", events.public);
    if !keys.verify(&id, &url, &bytes, header("x-appwrite-webhook-signature")) {
        return rejected("signature");
    }
    if string(&record["lease"]["expiresAt"])
        .parse::<chrono::DateTime<Utc>>()
        .ok()
        .is_none_or(|t| t <= Utc::now())
    {
        return dropped("expired", None);
    }
    let name = string(&record["event"]["name"]);
    let a = &record["event"]["arguments"];
    if a["project_id"] != project {
        return rejected("envelope");
    }
    let Ok(payload) = serde_json::from_slice::<V>(&bytes) else {
        return dropped("malformed", Some(name));
    };
    let fired = header("x-appwrite-webhook-events")
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>();
    let (data, time) = match projection::project(name, a, &payload, &fired) {
        Ok(projected) => projected,
        Err("unknown_event") => return dropped("unknown_event", None),
        Err(reason) => return dropped(reason, Some(name)),
    };
    let mut delivery = header("x-appwrite-webhook-delivery-id").to_owned();
    if delivery.is_empty() {
        delivery = envelope::hex(&Sha256::digest(&bytes))
    }
    let event = json!({"eventId":envelope::id("evt",&json!([delivery,id])),"name":name,"timestamp":time.unwrap_or_else(||Utc::now().to_rfc3339_opts(SecondsFormat::Millis,true)),"data":data,"cursor":null});
    if record["delivery"]["mode"] == "push" {
        use redis::AsyncCommands;
        let Some(bus) = &events.bus else {
            return dropped("no_listener", Some(name));
        };
        return match timeout(Duration::from_secs(2), async {
            let mut conn = bus.get_multiplexed_async_connection().await?;
            conn.publish::<_, _, usize>(format!("mcp:events:{id}"), event.to_string())
                .await
        })
        .await
        {
            Ok(Ok(0)) => dropped("no_listener", Some(name)),
            Ok(Ok(_)) => accepted(name, &event),
            _ => dropped("bus_error", Some(name)),
        };
    }
    let mut pending = events.pending.lock().await;
    if pending.values().sum::<usize>() >= 1024 || pending.get(&id).copied().unwrap_or(0) >= 64 {
        return dropped("backlog_full", Some(name));
    }
    *pending.entry(id.clone()).or_default() += 1;
    drop(pending);
    let response = accepted(name, &event);
    let kind = label(name);
    tokio::spawn(async move {
        let (outcome, reason) = delivery::deliver(record, event).await;
        telemetry::delivery(kind, outcome, reason, "webhook");
        let mut pending = events.pending.lock().await;
        if let Some(count) = pending.get_mut(&id) {
            *count -= 1;
            if *count == 0 {
                pending.remove(&id);
            }
        }
    });
    response
}
