use super::*;
use axum::extract::Path;
use base64::{Engine, engine::general_purpose::STANDARD};
use chrono::{SecondsFormat, Utc};
use sha2::{Digest, Sha256};
use tokio::time::{Duration, timeout};

pub(super) async fn receive(
    Shared(events): Shared<Arc<Events>>,
    Path(id): Path<String>,
    req: Request,
) -> StatusCode {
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
        return StatusCode::UNAUTHORIZED;
    };
    let Some((_, token)) = auth.split_once(':') else {
        return StatusCode::UNAUTHORIZED;
    };
    let project = header("x-appwrite-webhook-project-id");
    let context = json!({"server":events.public,"tenant":project,"resource":id});
    let Some(record) = keys.open(token, &context) else {
        return StatusCode::UNAUTHORIZED;
    };
    let read = async {
        let _slot = events.reads.acquire().await.ok()?;
        to_bytes(body, 2 * 1024 * 1024).await.ok()
    };
    let Ok(Some(bytes)) = timeout(Duration::from_secs(10), read).await else {
        return StatusCode::OK;
    };
    let url = format!("{}/appwrite/webhooks/{id}", events.public);
    if !keys.verify(&id, &url, &bytes, header("x-appwrite-webhook-signature")) {
        return StatusCode::UNAUTHORIZED;
    }
    if string(&record["lease"]["expiresAt"])
        .parse::<chrono::DateTime<Utc>>()
        .ok()
        .is_none_or(|t| t <= Utc::now())
    {
        return StatusCode::OK;
    }
    let name = string(&record["event"]["name"]);
    let a = &record["event"]["arguments"];
    if a["project_id"] != project {
        return StatusCode::UNAUTHORIZED;
    }
    let Ok(payload) = serde_json::from_slice::<V>(&bytes) else {
        return StatusCode::OK;
    };
    let fired = header("x-appwrite-webhook-events")
        .split(',')
        .map(str::trim)
        .collect::<Vec<_>>();
    let Some((data, time)) = projection::project(name, a, &payload, &fired) else {
        return StatusCode::OK;
    };
    let mut delivery = header("x-appwrite-webhook-delivery-id").to_owned();
    if delivery.is_empty() {
        delivery = envelope::hex(&Sha256::digest(&bytes))
    }
    let event = json!({"eventId":envelope::id("evt",&json!([delivery,id])),"name":name,"timestamp":time.unwrap_or_else(||Utc::now().to_rfc3339_opts(SecondsFormat::Millis,true)),"data":data,"cursor":null});
    if record["delivery"]["mode"] == "push" {
        use redis::AsyncCommands;
        let Some(bus) = &events.bus else {
            return StatusCode::SERVICE_UNAVAILABLE;
        };
        return match timeout(Duration::from_secs(5), async {
            let mut conn = bus.get_multiplexed_async_connection().await?;
            conn.publish::<_, _, usize>(format!("mcp:events:{id}"), event.to_string())
                .await
        })
        .await
        {
            Ok(Ok(_)) => StatusCode::OK,
            _ => StatusCode::SERVICE_UNAVAILABLE,
        };
    }
    let mut pending = events.pending.lock().await;
    if pending.values().sum::<usize>() >= 1024 || pending.get(&id).copied().unwrap_or(0) >= 64 {
        return StatusCode::OK;
    }
    *pending.entry(id.clone()).or_default() += 1;
    drop(pending);
    tokio::spawn(async move {
        delivery::deliver(record, event).await;
        let mut pending = events.pending.lock().await;
        if let Some(count) = pending.get_mut(&id) {
            *count -= 1;
            if *count == 0 {
                pending.remove(&id);
            }
        }
    });
    StatusCode::OK
}
