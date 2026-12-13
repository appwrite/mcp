//! DNS-pinned HTTPS transport for callbacks and file imports. Never shares the
//! authenticated Appwrite client, follows redirects, or delegates DNS to a proxy.
use super::*;
use base64::{
    Engine,
    engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD as URL},
};

use ring::hmac;

use tokio::time::Duration;
pub async fn destination(target: &str) -> Result<(reqwest::Client, reqwest::Url), String> {
    crate::outbound::pinned(target, false).await
}
pub fn secret(key: &str) -> Option<Vec<u8>> {
    let key = STANDARD.decode(key.strip_prefix("whsec_")?).ok()?;
    (24..=64).contains(&key.len()).then_some(key)
}
async fn attempt(record: &V, message: &str, body: &[u8]) -> Result<(u16, Vec<u8>), String> {
    let delivery = &record["delivery"];
    let key = secret(string(&delivery["secret"])).ok_or("Invalid delivery secret")?;
    let (client, url) = destination(string(&delivery["url"])).await?;
    let stamp = chrono::Utc::now().timestamp().to_string();
    let mut ctx = hmac::Context::with_key(&hmac::Key::new(hmac::HMAC_SHA256, &key));
    ctx.update(format!("{message}.{stamp}.").as_bytes());
    ctx.update(body);
    let response = client
        .post(url)
        .header("webhook-id", message)
        .header("webhook-timestamp", stamp)
        .header(
            "webhook-signature",
            format!("v1,{}", STANDARD.encode(ctx.sign().as_ref())),
        )
        .header("x-mcp-subscription-id", string(&record["id"]))
        .header("content-type", "application/json")
        .body(body.to_vec())
        .send()
        .await;
    let Ok(mut response) = response else {
        return Ok((0, vec![]));
    };
    let mut bytes = vec![];
    while let Ok(Some(part)) = response.chunk().await {
        if bytes.len() + part.len() > 16384 {
            return Ok((response.status().as_u16(), vec![]));
        }
        bytes.extend_from_slice(&part);
    }
    Ok((response.status().as_u16(), bytes))
}
pub async fn verify(record: &V) -> Result<(), String> {
    let challenge = URL.encode(envelope::random::<32>()?);
    let msg = format!("msg_verification_{}", uuid::Uuid::new_v4().simple());
    let body = json!({"type":"verification","challenge":challenge}).to_string();
    let (status, response) = attempt(record, &msg, body.as_bytes()).await?;
    if !(200..300).contains(&status)
        || serde_json::from_slice::<V>(&response)
            .ok()
            .is_none_or(|v| v["challenge"] != challenge)
    {
        return Err("Callback verification failed".into());
    }
    Ok(())
}
// How the delivery ended and, when the callback refused it, why.
pub async fn deliver(record: V, event: V) -> (&'static str, Option<&'static str>) {
    let body = event.to_string();
    if body.len() > 256 * 1024 {
        return ("too_large", None);
    }
    for wait in [0., 30., 120., 480.] {
        let fraction = f64::from(envelope::random::<1>().unwrap_or([128])[0]) / 255.;
        tokio::time::sleep(Duration::from_secs_f64(wait * (0.8 + fraction * 0.4))).await;
        let Ok((status, _)) = attempt(&record, string(&event["eventId"]), body.as_bytes()).await
        else {
            return ("rejected", Some("destination"));
        };
        match status {
            200..300 => return ("delivered", None),
            410 => return ("rejected", Some("gone")),
            413 => return ("rejected", Some("payload_too_large")),
            _ => {}
        }
    }
    ("abandoned", None)
}
