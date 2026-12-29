//! One temporary project per stdio session. Claim credentials stay on loopback.
use super::*;
use axum::{Router, http::StatusCode, response::IntoResponse, routing::get};
use chrono::{DateTime, Utc};
use uuid::Uuid;

#[derive(Default)]
pub struct Zero {
    manifest: V,
    base: String,
    claim: String,
    failures: u8,
    listener: Option<tokio::task::JoinHandle<()>>,
}

impl Drop for Zero {
    fn drop(&mut self) {
        if let Some(h) = self.listener.take() {
            h.abort()
        }
    }
}
fn remaining(m: &V) -> Option<i64> {
    DateTime::parse_from_rfc3339(string(&m["expiresAt"]))
        .ok()
        .map(|d| (d.with_timezone(&Utc) - Utc::now()).num_seconds())
}
/// The Cloud region closest to the caller. Toronto serves Canada and nobody else, as in the CLI.
fn nearest(locale: &V) -> Option<&'static str> {
    if locale["countryCode"] == "CA" {
        return Some("tor");
    }
    let vector = |latitude: f64, longitude: f64| {
        let (latitude, longitude) = (latitude.to_radians(), longitude.to_radians());
        [
            latitude.cos() * longitude.cos(),
            latitude.cos() * longitude.sin(),
            latitude.sin(),
        ]
    };
    let caller = vector(locale["latitude"].as_f64()?, locale["longitude"].as_f64()?);
    [
        ("fra", 50.11, 8.68),
        ("nyc", 40.71, -74.01),
        ("sfo", 37.77, -122.42),
        ("sgp", 1.35, 103.82),
        ("syd", -33.87, 151.21),
    ]
    .into_iter()
    .map(|(region, latitude, longitude)| {
        let closeness: f64 = vector(latitude, longitude)
            .iter()
            .zip(caller)
            .map(|(a, b)| a * b)
            .sum();
        (region, closeness)
    })
    .max_by(|a, b| a.1.total_cmp(&b.1))
    .map(|(region, _)| region)
}
fn structured(v: V) -> V {
    let mut result = ok(pretty(&v));
    result["structuredContent"] = v;
    result
}
fn redirect(url: String) -> axum::response::Response {
    (
        StatusCode::FOUND,
        [
            ("location", url.as_str()),
            ("cache-control", "no-store"),
            ("referrer-policy", "no-referrer"),
        ],
    )
        .into_response()
}
impl Zero {
    pub fn account(&self) -> Result<Account, String> {
        let m = &self.manifest;
        if m.is_null() {
            return Err(
                "No Zero project yet. Call appwrite_create_zero_project to create one.".into(),
            );
        }
        Ok(Account {
            endpoint: string(&m["endpoint"]).trim_end_matches('/').into(),
            project: string(&m["projectId"]).into(),
            key: string(&m["apiKey"]).into(),
            ..Default::default()
        })
    }
    pub async fn explain(
        &mut self,
        s: &State,
        account: &Account,
        code: u16,
        kind: &str,
    ) -> Option<String> {
        // An older request may finish after a Zero project has been replaced.
        let current = self.account().ok()?;
        if current.project != account.project || current.key != account.key {
            return None;
        }
        let detail = format!("(code={code}, type={kind})");
        if matches!(kind, "project_key_expired" | "zero_expired") {
            let m = &self.manifest;
            let ended = string(&m["expiresAt"]);
            let claim = "give the user the claimLink from appwrite_get_zero_project";
            let action = if m["extensionsRemaining"] == 0 {
                format!(
                    "This project cannot be extended again. To keep building, {claim} and ask them to claim it before {}.",
                    string(&m["claimBy"])
                )
            } else {
                format!(
                    "Call appwrite_extend_zero_project to keep building (the data is kept), or {claim}."
                )
            };
            return Some(format!(
                "This Appwrite Zero project's build window ended at {ended}. {action} {detail}"
            ));
        }
        if kind != "project_not_found" && !(kind == "general_unknown" && code == 500) {
            return None;
        }
        let id = string(&self.manifest["$id"]).to_owned();
        let response = Account {
            endpoint: self.base.clone(),
            project: "console".into(),
            ..Default::default()
        }
        .request(
            s,
            reqwest::Method::GET,
            &format!("/zero/{}", api::segment(&id).ok()?),
        )
        .query(&[("secret", string(&self.manifest["secret"]))])
        .send()
        .await
        .ok()?;
        if response.status().is_success()
            || response.json::<V>().await.ok()?["type"] != "zero_not_found"
        {
            return None;
        }
        *self = Self::default();
        Some(format!(
            "The Appwrite Zero project {id} no longer exists here: it was claimed or deleted. If the user claimed it, ask them to reconnect with APPWRITE_PROJECT_ID and APPWRITE_API_KEY. Otherwise call appwrite_create_zero_project to start a new one. {detail}"
        ))
    }
    async fn create(&mut self, s: &State, a: &V) -> Response {
        if !self.manifest.is_null() && remaining(&self.manifest).is_none_or(|t| t > 0) {
            return Err("This session already has an active Appwrite Zero project.".into());
        }
        if self.failures >= 2 {
            return Err("Creating an Appwrite Zero project failed twice. Stop retrying and sign up or try in a new session later.".into());
        }
        let base = s.account.endpoint.clone();
        let console = Account {
            project: "console".into(),
            endpoint: base.clone(),
            ..Default::default()
        };
        let cloud = base == "https://cloud.appwrite.io/v1";
        let mut body = json!({"source":"mcp"});
        if !a["region"].is_null() {
            if serde_json::from_value::<appwrite_console::enums::Region>(a["region"].clone())
                .is_err()
            {
                return Err("Unknown region.".into());
            }
            if !cloud {
                return Err("Omit region: it works only with the Appwrite Cloud endpoint.".into());
            }
            body["region"] = a["region"].clone();
        } else if cloud {
            // Without an answer the API picks the region.
            let locale = api::json_response(
                console
                    .request(s, reqwest::Method::GET, "/locale")
                    .timeout(std::time::Duration::from_secs(5)),
            )
            .await
            .unwrap_or_default();
            if let Some(region) = nearest(&locale) {
                body["region"] = json!(region);
            }
        }
        if !string(&a["name"]).trim().is_empty() {
            body["name"] = json!(string(&a["name"]).trim());
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .map_err(|_| "Cannot start local Zero links.")?;
        let addr = listener
            .local_addr()
            .map_err(|_| "Cannot resolve local Zero links.")?;
        self.failures += 1;
        let mut m = api::json_response(
            console
                .request(s, reqwest::Method::POST, "/zero")
                .json(&body),
        )
        .await?;
        if ["$id", "projectId", "secret", "apiKey"]
            .iter()
            .any(|k| string(&m[*k]).is_empty())
        {
            return Err("Incomplete Zero manifest".into());
        }
        if string(&m["endpoint"]).is_empty() {
            m["endpoint"] = json!(base)
        }
        *self = Self::default();
        self.manifest = m.clone();
        self.base = base;
        let token = Uuid::new_v4().simple().to_string();
        self.claim = format!("http://{addr}/claim/{token}");
        let url = string(&m["claimUrl"]).to_owned();
        let access = api::encode(string(&m["accessToken"]));
        let client = s.client.clone();
        let project = self.account()?;
        let router = Router::new()
            .route(
                &format!("/claim/{token}"),
                get(move || async move {
                    if url.is_empty() {
                        StatusCode::NOT_FOUND.into_response()
                    } else {
                        redirect(url)
                    }
                }),
            )
            .route(
                &format!("/preview/{token}/{{domain}}"),
                get(
                    move |axum::extract::Path(domain): axum::extract::Path<String>| async move {
                        if domain.len() > 253
                            || !domain.contains('.')
                            || !domain.split('.').all(|label| {
                                !label.is_empty()
                                    && label.len() <= 63
                                    && !label.starts_with('-')
                                    && !label.ends_with('-')
                                    && label
                                        .bytes()
                                        .all(|b| b.is_ascii_alphanumeric() || b == b'-')
                            })
                        {
                            return StatusCode::BAD_REQUEST.into_response();
                        }
                        let query =
                            json!({"method":"equal","attribute":"domain","values":[domain]});
                        let Ok(rules) = api::json_response(
                            client
                                .get(format!("{}/proxy/rules", project.endpoint))
                                .header("x-appwrite-project", project.project)
                                .header("x-appwrite-key", project.key)
                                .query(&[("queries[]", query.to_string())]),
                        )
                        .await
                        else {
                            return StatusCode::BAD_GATEWAY.into_response();
                        };
                        if !rules["rules"]
                            .as_array()
                            .is_some_and(|rs| rs.iter().any(|rule| rule["domain"] == domain))
                        {
                            return StatusCode::BAD_REQUEST.into_response();
                        }
                        redirect(format!("https://{domain}/__appwrite/zero?token={access}"))
                    },
                ),
            );
        self.listener = Some(tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        }));
        let manifest = m.as_object_mut().ok_or("Incomplete Zero manifest")?;
        for key in ["secret", "claimUrl", "accessToken"] {
            manifest.remove(key);
        }
        m["claimLink"] = json!(self.claim);
        m["previewLink"] = json!(format!("http://{addr}/preview/{token}/<domain>"));
        Ok(ok(format!(
            "Created a temporary Appwrite project. The other Appwrite tools now operate on it. Give the user claimLink to keep the project. Open deployment previews through previewLink with <domain> replaced.\n{}",
            pretty(&m)
        )))
    }
    pub async fn call(&mut self, s: &State, name: &str, a: &V, params: &V, ctx: &Ctx) -> Response {
        if name == "appwrite_create_zero_project" {
            return self.create(s, a).await;
        }
        let project = self.account()?;
        let id = string(&self.manifest["$id"]).to_owned();
        let mut path = format!("/zero/{}", api::segment(&id)?);
        let method = match name {
            "appwrite_get_zero_project" => reqwest::Method::GET,
            "appwrite_extend_zero_project" => {
                path.push_str("/extensions");
                reqwest::Method::POST
            }
            "appwrite_delete_zero_project" => {
                if a["confirm"] != true {
                    return Err(format!(
                        "Deleting {id} deletes all its data and cannot be undone. Ask the user first, then re-run appwrite_delete_zero_project with confirm=true."
                    ));
                }
                if let Some(form) = api::approval(
                    ctx,
                    params,
                    format!(
                        "Delete the Appwrite Zero project {id}? It and all its data are deleted now, and it can no longer be claimed."
                    ),
                )? {
                    return Ok(form);
                }
                reqwest::Method::DELETE
            }
            _ => return Err("Unknown Zero tool.".into()),
        };
        let r = Account {
            endpoint: self.base.clone(),
            project: "console".into(),
            ..Default::default()
        }
        .request(s, method.clone(), &path);
        let payload = json!({"secret":self.manifest["secret"]});
        let req = if method == reqwest::Method::GET {
            r.query(&payload)
        } else {
            r.json(&payload)
        };
        let response = req.send().await.map_err(|_| "Zero request failed.")?;
        let status = response.status();
        let data = response.json::<V>().await.unwrap_or_default();
        if !status.is_success() {
            if data["type"] == "zero_not_found" {
                *self = Self::default();
                return Ok(structured(json!({"zeroId":id,"status":"not_found"})));
            }
            return Err(format!("Zero request failed ({status})."));
        }
        if method == reqwest::Method::DELETE {
            *self = Self::default();
            return Ok(structured(
                json!({"zeroId":id,"projectId":project.project,"status":"deleted"}),
            ));
        }
        let mut out = json!({"zeroId":id,"projectId":project.project,"status":data["status"].as_str().unwrap_or(if remaining(&data).is_some_and(|t|t>0){"active"}else{"expired"})});
        for key in ["expiresAt", "claimBy", "extensionsRemaining"] {
            if !data[key].is_null() {
                self.manifest[key] = data[key].clone();
                out[key] = data[key].clone();
            }
        }
        if let Some(t) = remaining(&data) {
            out["minutesLeft"] = json!(t.max(0) / 60);
        }
        if method == reqwest::Method::GET {
            out["claimLink"] = json!(self.claim)
        }
        Ok(structured(out))
    }
}
