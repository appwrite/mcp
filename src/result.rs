use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;

use uuid::Uuid;

#[derive(Clone, Copy)]
pub enum Policy<'a> {
    Typed(&'static str),
    Raw(&'a HashSet<String>),
}
pub fn redact(v: &mut V, policy: Policy<'_>, names: &mut BTreeSet<String>) {
    match v {
        V::Array(values) => {
            for x in values {
                redact(x, policy, names)
            }
        }
        V::Object(fields) => {
            let mut fingerprints = vec![];
            for (key, value) in fields.iter_mut() {
                let secret = match policy {
                    Policy::Typed(model) => api::secret_fields(model).contains(&key.as_str()),
                    Policy::Raw(keys) => keys.contains(key),
                };
                if secret
                    && !value.is_null()
                    && value != ""
                    && !value.as_array().is_some_and(Vec::is_empty)
                {
                    names.insert(key.clone());
                    if let Some(s) = value.as_str() {
                        let digest = Sha256::digest(s)
                            .iter()
                            .map(|b| format!("{b:02x}"))
                            .collect::<String>();
                        fingerprints.push((
                            format!("{key}Fingerprint"),
                            json!(format!("sha256:{}", &digest[..12])),
                        ));
                    }
                    *value = json!("[redacted]");
                } else {
                    match policy {
                        Policy::Raw(_) => redact(value, policy, names),
                        Policy::Typed(model) => {
                            if let Some(child) = api::child_model(model, key) {
                                redact(value, Policy::Typed(child), names)
                            }
                        }
                    }
                }
            }
            fields.extend(fingerprints);
        }
        _ => (),
    }
}
fn matrix(v: &V) -> Option<V> {
    let mut groups = Vec::<(V, Vec<(i64, String)>)>::new();
    let mut add = |labels: V, time: &V, value: &V| {
        let t = chrono::DateTime::parse_from_rfc3339(string(time))
            .ok()?
            .timestamp_micros();
        let val = value.as_f64()?.to_string();
        if let Some(g) = groups.iter_mut().find(|g| g.0 == labels) {
            g.1.push((t, val));
        } else {
            groups.push((labels, vec![(t, val)]));
        }
        Some(())
    };
    if let Some(metrics) = v["metrics"].as_array() {
        for m in metrics {
            for p in m["points"].as_array().into_iter().flatten() {
                let mut labels = json!({"__name__":m["metric"]});
                for (k, v) in p.as_object()? {
                    if k != "time" && k != "value" && !v.is_null() {
                        labels[k] = json!(
                            v.as_str()
                                .map(String::from)
                                .unwrap_or_else(|| v.to_string())
                        );
                    }
                }
                add(labels, &p["time"], &p["value"]);
            }
        }
    } else {
        for (k, values) in v.as_object()? {
            if let Some(points) = values.as_array()
                && points.iter().all(|p| {
                    p["value"].is_number()
                        && chrono::DateTime::parse_from_rfc3339(string(&p["date"])).is_ok()
                })
            {
                for p in points {
                    add(json!({"__name__":k}), &p["date"], &p["value"]);
                }
            }
        }
    }
    if groups.is_empty() {
        return None;
    }
    let result = groups
        .into_iter()
        .map(|(metric, mut pts)| {
            pts.sort();
            let values = pts
                .into_iter()
                .map(|(t, v)| json!([t as f64 / 1e6, v]))
                .collect::<Vec<_>>();
            json!({"metric":metric,"values":values})
        })
        .collect::<Vec<_>>();
    Some(json!({"resultType":"matrix","result":result}))
}
impl State {
    pub async fn output(
        &self,
        name: &str,
        payload: V,
        names: BTreeSet<String>,
        write: bool,
        fallback: bool,
    ) -> V {
        let body = pretty(&payload);
        let mut content = vec![text(if fallback {
            format!(
                "Appwrite accepted the request and it succeeded. The SDK could not deserialize the response into its model, so the raw payload follows. Do not retry.\n{body}"
            )
        } else {
            body
        })];
        if !names.is_empty() {
            let list = names.into_iter().collect::<Vec<_>>().join(", ");
            content.push(text(format!("Secrets redacted from this result: {list}. Each redacted string has a <field>Fingerprint (a SHA-256 prefix) to compare against a stored copy. Only if the user explicitly asks to see a secret in this conversation, read it again with reveal_secrets=true (do not repeat a create, which would make a new secret).")));
        }
        let mut result = self.preview(name, content, None).await;
        if !write && let Some(series) = matrix(&payload) {
            result["structuredContent"] = series;
        }
        result
    }
    pub async fn preview(&self, name: &str, mut content: Vec<V>, summary: Option<String>) -> V {
        if !self.http {
            let full = content
                .iter()
                .map(|v| string(&v["text"]))
                .collect::<Vec<_>>()
                .join("\n");
            if summary.is_some() || full.chars().count() > 4000 {
                let uri = format!("appwrite://operator/results/{}", Uuid::new_v4());
                let message = match summary {
                    Some(desc) => format!(
                        "Result for {name} was stored at {uri}. Content summary: {desc}. Use resources/read with that URI to inspect the full payload."
                    ),
                    None => format!(
                        "{}\n...\nFull result stored at {uri}. Use resources/read with that URI to inspect the complete output.",
                        full.chars().take(4000).collect::<String>()
                    ),
                };
                for part in &mut content {
                    part["annotations"] = V::Null;
                    part["_meta"] = V::Null;
                }
                let body = pretty(&V::Array(content));
                let mut store = self.store.lock().await;
                store.push_back((uri, name.into(), body));
                if store.len() > 50 {
                    store.pop_front();
                }
                return ok(message);
            }
        }
        json!({"content":content,"isError":false})
    }
    pub async fn binary(
        &self,
        name: &str,
        mut resp: reqwest::Response,
        embedded: bool,
    ) -> Result<V, api::OperatorError> {
        let mut data = Vec::new();
        while let Some(chunk) = resp
            .chunk()
            .await
            .map_err(|_| api::OperatorError::Internal("Binary read failed".into()))?
        {
            if self.http && data.len() + chunk.len() > 25 * 1024 * 1024 {
                return Err(api::OperatorError::TooLarge(format!(
                    "{name} response exceeds the hosted 25 MB limit."
                )));
            }
            data.extend_from_slice(&chunk);
        }
        let mime = if data.starts_with(b"\x89PNG") {
            "image/png"
        } else if data.starts_with(b"\xff\xd8") {
            "image/jpeg"
        } else if data.starts_with(b"GIF8") {
            "image/gif"
        } else if data.get(8..12) == Some(b"WEBP") {
            "image/webp"
        } else if data.starts_with(b"PK\x03\x04") {
            "application/zip"
        } else if data.starts_with(b"\x1f\x8b") {
            "application/gzip"
        } else if data.starts_with(b"%PDF-") {
            "application/pdf"
        } else {
            "application/octet-stream"
        };
        let encoded = STANDARD.encode(data);
        let (part, kind) = if mime.starts_with("image/") {
            (
                json!({"type":"image","data":encoded,"mimeType":mime}),
                "image",
            )
        } else {
            (
                json!({"type":"resource","resource":{"uri":format!("appwrite://tool/{name}"),"blob":encoded,"mimeType":mime}}),
                "resource",
            )
        };
        if embedded {
            return Ok(json!({"content":[part]}));
        }
        Ok(self
            .preview(name, vec![part], Some(format!("{kind}:{mime}")))
            .await)
    }
}

pub async fn upload(file: V, http: bool) -> Result<appwrite_console::InputFile, String> {
    let path = file.as_str().unwrap_or_else(|| string(&file["path"]));
    let (name, data) =
        if !file["url"].is_null() || path.starts_with("https://") || path.starts_with("http://") {
            return fetch(file["url"].as_str().unwrap_or(path)).await;
        } else if !path.is_empty() {
            if http {
                return Err("Local file paths are only supported over stdio.".into());
            }
            let data = tokio::fs::read(path)
                .await
                .map_err(|_| "Cannot read local file")?;
            (
                std::path::Path::new(path)
                    .file_name()
                    .ok_or("Missing filename")?
                    .to_string_lossy()
                    .into_owned(),
                data,
            )
        } else {
            let content = file["content"].as_str().ok_or("Missing inline content")?;
            let data = match file["encoding"]
                .as_str()
                .unwrap_or("utf-8")
                .to_ascii_lowercase()
                .as_str()
            {
                "base64" => STANDARD
                    .decode(content)
                    .map_err(|_| "Invalid base64 content")?,
                "utf-8" => content.as_bytes().to_vec(),
                _ => return Err("Invalid encoding".into()),
            };
            if data.len() > 10 * 1024 * 1024 {
                return Err("Inline content exceeds 10 MiB".into());
            }
            (
                file["filename"]
                    .as_str()
                    .ok_or("Missing filename")?
                    .to_string(),
                data,
            )
        };
    Ok(appwrite_console::InputFile::from_bytes(
        data,
        name,
        file["mime_type"].as_str(),
    ))
}

async fn fetch(target: &str) -> Result<appwrite_console::InputFile, String> {
    const LIMIT: usize = 25 * 1024 * 1024;
    const SIZE: &str = "Fetched file exceeds 25 MiB";
    const FAILED: &str = "Cannot fetch file";
    static DISPOSITION: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r#"(?i)filename\*?=(?:[^']*'[^']*')?"?([^";]+)"?"#).unwrap()
    });
    let mut target = target.to_owned();
    for _ in 0..=5 {
        let (client, url) = outbound::pinned(&target, true).await?;
        let mut response = client.get(url.clone()).send().await.map_err(|_| FAILED)?;
        let header = |key: &str| {
            response
                .headers()
                .get(key)
                .and_then(|v| v.to_str().ok())
                .unwrap_or_default()
        };
        if matches!(response.status().as_u16(), 301 | 302 | 303 | 307 | 308)
            && !header("location").is_empty()
        {
            target = url
                .join(header("location"))
                .map_err(|_| FAILED)?
                .to_string();
            continue;
        }
        if !response.status().is_success() {
            return Err(FAILED.into());
        }
        if response
            .content_length()
            .is_some_and(|size| size > LIMIT as u64)
        {
            return Err(SIZE.into());
        }
        let mime = header("content-type")
            .split(';')
            .next()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let candidate = DISPOSITION
            .captures(header("content-disposition"))
            .and_then(|m| m.get(1))
            .map(|m| m.as_str())
            .unwrap_or_else(|| url.path().trim_end_matches('/'));
        let decoded = percent_encoding::percent_decode_str(candidate).decode_utf8_lossy();
        let name = match decoded.trim().rsplit(['/', '\\']).next() {
            Some("" | "." | "..") | None => "upload",
            Some(s) if s.contains(char::is_control) => return Err(FAILED.into()),
            Some(s) => s,
        }
        .to_owned();
        let mut data = Vec::new();
        while let Some(chunk) = response.chunk().await.map_err(|_| FAILED)? {
            if data.len() + chunk.len() > LIMIT {
                return Err(SIZE.into());
            }
            data.extend_from_slice(&chunk)
        }
        return Ok(appwrite_console::InputFile::from_bytes(
            data,
            name,
            mime.as_deref(),
        ));
    }
    Err("Too many redirects fetching file".into())
}
