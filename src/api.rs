//! Map operator calls onto the generated Console API descriptors.
use super::*;
use catalog::Route;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Method, RequestBuilder};

// Region routing is global per project. No token, project document or authorization
// decision is cached. Appwrite still checks the caller on every data request.
type RegionSlot = Arc<Mutex<Option<(std::time::Instant, String)>>>;
#[derive(Default)]
pub struct Regions(Mutex<std::collections::HashMap<String, RegionSlot>>);
impl Regions {
    async fn lookup(
        &self,
        account: &Account,
        s: &State,
        project: &str,
    ) -> Result<Option<String>, String> {
        let id = segment(project)?;
        let slot = {
            let mut slots = self.0.lock().await;
            if slots.len() >= 4096
                && !slots.contains_key(project)
                && let Some(key) = slots.keys().next().cloned()
            {
                slots.remove(&key);
            }
            slots.entry(project.into()).or_default().clone()
        };
        let mut cached = slot.lock().await;
        if let Some((at, value)) = &*cached
            && at.elapsed().as_secs() < 300
        {
            return Ok(Some(value.clone()));
        }
        let Ok(doc) = account.get(s, &format!("/projects/{id}")).await else {
            return Ok(None);
        };
        let region = string(&doc["region"]);
        if region.is_empty()
            || region.len() > 63
            || !region.bytes().all(|c| c.is_ascii_alphanumeric())
        {
            return Ok(None);
        }
        *cached = Some((std::time::Instant::now(), region.into()));
        Ok(Some(region.into()))
    }
}
#[derive(Default, Clone)]
pub struct Account {
    pub endpoint: String,
    pub project: String,
    pub key: String,
    pub environment: String,
    pub organization: String,
    pub admin: bool,
    pub bearer: Option<String>,
}
pub fn encode(s: &str) -> String {
    utf8_percent_encode(
        s,
        const {
            &NON_ALPHANUMERIC
                .remove(b'-')
                .remove(b'.')
                .remove(b'_')
                .remove(b'~')
                .remove(b'!')
                .remove(b'\'')
                .remove(b'(')
                .remove(b')')
                .remove(b'*')
        },
    )
    .to_string()
}
pub fn segment(s: &str) -> Result<String, String> {
    if s.is_empty() || matches!(s, "." | "..") {
        return Err("Invalid path parameter.".into());
    }
    Ok(encode(s))
}
fn scalar(v: &V) -> String {
    v.as_str()
        .map(String::from)
        .unwrap_or_else(|| v.to_string())
}
include!("../generated/models.rs");
fn model<T: DeserializeOwned + serde::Serialize>(data: &V) -> Response {
    let result = T::deserialize(data).map_err(|_| "Invalid Appwrite response model.")?;
    serde_json::to_value(result).map_err(|_| "Failed to serialize Appwrite result.".into())
}
fn selects_columns(arguments: &V) -> bool {
    arguments["queries"].as_array().is_some_and(|queries| {
        queries.iter().any(|q| match q {
            V::String(s) => {
                serde_json::from_str::<V>(s).is_ok_and(|query| query["method"] == "select")
            }
            _ => q["method"] == "select",
        })
    })
}

impl Account {
    pub fn configured(http: bool) -> Result<Self, String> {
        let var = |name| env::var(name).unwrap_or_default().trim().to_owned();
        let mut project = var("APPWRITE_PROJECT_ID");
        let key = if http {
            String::new()
        } else {
            var("APPWRITE_API_KEY")
        };
        let environment = if http {
            String::new()
        } else {
            var("APPWRITE_ENVIRONMENT_ID")
        };
        if http && project.is_empty() {
            project = "console".into();
        }
        if !http && project.is_empty() != key.is_empty() {
            return Err(
                "APPWRITE_PROJECT_ID and APPWRITE_API_KEY must be configured together.".into(),
            );
        }
        let mut endpoint = env::var("APPWRITE_ENDPOINT")
            .unwrap_or_else(|_| "https://cloud.appwrite.io/v1".into())
            .trim_end_matches('/')
            .to_owned();
        let url = reqwest::Url::parse(&endpoint).map_err(|_| "Invalid APPWRITE_ENDPOINT")?;
        if !matches!(url.scheme(), "https" | "http")
            || url.host().is_none()
            || url.query().is_some()
            || url.fragment().is_some()
            || !url.username().is_empty()
        {
            return Err("Invalid APPWRITE_ENDPOINT".into());
        }
        if url.path() == "/" {
            endpoint.push_str("/v1");
        }
        Ok(Self {
            endpoint,
            project,
            key,
            environment,
            ..Self::default()
        })
    }
    pub fn request(&self, s: &State, method: Method, path: &str) -> RequestBuilder {
        let mut r = s
            .client
            .request(method, format!("{}{path}", self.endpoint))
            .header("x-sdk-name", "mcp")
            .header(
                "user-agent",
                format!("AppwriteMCP/{}", s.info.server_info.version),
            )
            .header("x-appwrite-response-format", "2.8.0")
            .header("x-appwrite-project", &self.project);
        if let Some(t) = &self.bearer {
            r = r.bearer_auth(t)
        } else if !self.key.is_empty() {
            r = r.header("x-appwrite-key", &self.key)
        }
        for (k, v) in [
            ("organization", &self.organization),
            ("environment", &self.environment),
        ] {
            if !v.is_empty() {
                r = r.header(format!("x-appwrite-{k}"), v);
            }
        }
        if self.admin {
            r = r.header("x-appwrite-mode", "admin");
        }
        r
    }
    pub async fn get(&self, s: &State, path: &str) -> Response {
        json_response(self.request(s, Method::GET, path)).await
    }
    pub async fn target(
        &self,
        s: &State,
        project: &str,
        org: &str,
        environment: &str,
    ) -> Result<Self, String> {
        let mut acc = self.clone();
        if s.http {
            if !environment.is_empty() && project.is_empty() {
                return Err("environment_id requires project_id: pass the ID of the project the environment belongs to as project_id.".into());
            }
            if !project.is_empty() {
                if let Some(region) = s.regions.lookup(self, s, project).await?
                    && !region.is_empty()
                    && region != "default"
                    && region.bytes().all(|c| c.is_ascii_alphanumeric())
                {
                    let mut url =
                        reqwest::Url::parse(&self.endpoint).map_err(|_| "Invalid endpoint")?;
                    let host = url.host_str().unwrap_or_default();
                    if !host.starts_with(&format!("{region}.")) {
                        url.set_host(Some(&format!("{region}.{host}")))
                            .map_err(|_| "Invalid region")?;
                        acc.endpoint = url.to_string();
                    }
                }
                acc.project = project.into();
                acc.admin = true;
                acc.environment = environment.into();
            }
            acc.organization = org.into();
        } else if !environment.is_empty() && environment != self.environment {
            let target = if self.environment.is_empty() {
                "the project itself".into()
            } else {
                format!("environment {}", self.environment)
            };
            return Err(format!(
                "This server acts in {target}, as configured by APPWRITE_ENVIRONMENT_ID. To act in environment {environment}, start a server with APPWRITE_ENVIRONMENT_ID={environment}."
            ));
        }
        Ok(acc)
    }
}
// Keep Appwrite failures structured until the operator has checked Zero.
struct Failure {
    code: u16,
    kind: Option<String>,
    message: String,
}

impl From<appwrite_console::AppwriteError> for Failure {
    fn from(error: appwrite_console::AppwriteError) -> Self {
        Self {
            code: error.code,
            kind: error.error_type,
            message: if error.code == 0 {
                "connection or response error".into()
            } else {
                error.message
            },
        }
    }
}

impl Failure {
    fn format(self) -> String {
        if self.code == 0 {
            return format!("Appwrite request failed: {}", self.message);
        }
        let kind = self.kind.map(|t| format!(", type={t}")).unwrap_or_default();
        let message = self
            .message
            .replace('\n', " ")
            .chars()
            .take(500)
            .collect::<String>();
        format!(
            "Appwrite request failed (code={}{kind}): {message}",
            self.code
        )
    }
}

async fn checked_send(r: RequestBuilder) -> Result<reqwest::Response, Failure> {
    let resp = r.send().await.map_err(|_| Failure {
        code: 0,
        kind: None,
        message: "connection error".into(),
    })?;
    let status = resp.status();
    if status.is_success() {
        return Ok(resp);
    }
    let data = resp.json::<V>().await.unwrap_or_default();
    Err(Failure {
        code: status.as_u16(),
        kind: data["type"].as_str().map(str::to_owned),
        message: data["message"]
            .as_str()
            .unwrap_or("Request failed")
            .to_owned(),
    })
}

pub async fn send(r: RequestBuilder) -> Result<reqwest::Response, String> {
    checked_send(r).await.map_err(Failure::format)
}
pub async fn json_response(r: RequestBuilder) -> Response {
    let resp = send(r).await?;
    if resp.status().as_u16() == 204 {
        return Ok(V::Null);
    }
    resp.json()
        .await
        .map_err(|_| "Invalid Appwrite response".into())
}

pub fn approval(ctx: &Ctx, params: &V, message: String) -> Result<Option<V>, String> {
    let caps = ctx
        .client_capabilities()
        .map(|c| json!(c))
        .unwrap_or_default();
    let el = &caps["elicitation"];
    if !modern(ctx) || !el.is_object() || (el.get("form").is_none() && el.get("url").is_some()) {
        return Ok(None);
    }
    match string(&params["inputResponses"]["confirm"]["action"]){
        "accept"=>Ok(None),
        ""=>Ok(Some(json!({"resultType":"input_required","inputRequests":{"confirm":{"method":"elicitation/create","params":{"mode":"form","message":message,"requestedSchema":{"type":"object","properties":{}}}}}}))),
        _=>Err("The user did not approve this change, so it was not made. Do not retry it unless they ask again.".into())
    }
}
fn reason<'a>(a: &'a V, r: &Route) -> Result<&'a str, String> {
    let reason = string(&a["reason"]).trim();
    if reason.is_empty() {
        return Err(format!(
            "Tool {} is {}. Re-run appwrite_call_write_tool with reason set to why you are making this change, in one line (max 256 characters). Appwrite records it on the project's audit log.",
            r.name, r.classification
        ));
    }
    let len = reason.chars().count();
    if len > 256 {
        return Err(format!(
            "reason must be at most 256 characters; it has {len}. Shorten it. Re-run appwrite_call_write_tool with it fixed."
        ));
    }
    if reason
        .chars()
        .any(|c| c.is_control() || matches!(c as u32,0x2028..=0x202e|0x2066..=0x2069))
    {
        return Err("reason must be one line of text without control characters (line breaks, tabs, terminal escapes or bidirectional controls). Re-run appwrite_call_write_tool with it fixed.".into());
    }
    Ok(reason)
}
fn arguments(a: &V) -> Response {
    let mut raw = match a.get("arguments").or_else(|| a.get("args")) {
        Some(V::String(s)) => serde_json::from_str(s)
            .map_err(|_| "arguments must be valid JSON when passed as a string.")?,
        Some(v) if !v.is_null() => v.clone(),
        _ => json!({}),
    };
    if !raw.is_object() {
        return Err("arguments JSON must decode to an object.".into());
    }
    for (k, v) in a.as_object().ok_or("Expected an object.")? {
        if !v.is_null()
            && !matches!(
                k.as_str(),
                "tool_name"
                    | "toolName"
                    | "arguments"
                    | "args"
                    | "confirm_write"
                    | "confirmWrite"
                    | "project_id"
                    | "projectId"
                    | "organization_id"
                    | "organizationId"
                    | "environment_id"
                    | "environmentId"
                    | "reason"
                    | "reveal_secrets"
                    | "revealSecrets"
            )
        {
            raw[k] = v.clone();
        }
    }
    Ok(raw)
}
fn prepare(route: &Route, raw: &V) -> Response {
    let mut values = json!({});
    let props = route.schema["properties"]
        .as_object()
        .ok_or("Invalid tool schema")?;
    for (name, v) in raw.as_object().ok_or("Expected arguments object")? {
        let mut key = String::new();
        for c in name.chars() {
            if c.is_ascii_uppercase() && !key.is_empty() {
                key.push('_')
            }
            key.push(c.to_ascii_lowercase())
        }
        if props.contains_key(name) {
            key = name.clone()
        }
        if key == "id" && !props.contains_key("id") {
            let ids = props
                .keys()
                .filter(|k| k.ends_with("_id") && values.get(k).is_none())
                .collect::<Vec<_>>();
            if ids.len() == 1 {
                key = ids[0].clone();
            }
        }
        let schema = props
            .get(&key)
            .ok_or_else(|| format!("Unsupported arguments for {}: {name}.", route.name))?;
        if values.get(&key).is_some() {
            return Err(format!("Duplicate argument: {key}"));
        }
        if let Some(choices) = schema["enum"].as_array()
            && !choices.contains(v)
        {
            return Err(format!("Invalid value for {key}."));
        }
        values[key] = v.clone();
    }
    let missing = route
        .required
        .iter()
        .filter(|k| values[*k].is_null())
        .cloned()
        .collect::<Vec<_>>();
    if !missing.is_empty() {
        return Err(format!(
            "Missing required arguments for {}: {}.",
            route.name,
            missing.join(", ")
        ));
    }
    Ok(values)
}

// A view can return a protocol result (elicitation or fallback warning).
// Application columns named content or inputRequests must remain plain data.
pub enum Execution {
    Document(V),
    Protocol(V),
}
impl Execution {
    pub fn value(self) -> V {
        match self {
            Self::Document(v) | Self::Protocol(v) => v,
        }
    }
}
pub enum OperatorError {
    Ordinary(String),
    ZeroRecovery(String),
}

impl From<String> for OperatorError {
    fn from(message: String) -> Self {
        Self::Ordinary(message)
    }
}

impl From<&str> for OperatorError {
    fn from(message: &str) -> Self {
        Self::Ordinary(message.into())
    }
}

impl From<OperatorError> for String {
    fn from(error: OperatorError) -> Self {
        match error {
            OperatorError::Ordinary(message) | OperatorError::ZeroRecovery(message) => message,
        }
    }
}

impl State {
    async fn operator_error(&self, account: &Account, failure: Failure) -> OperatorError {
        if let Some(lock) = &self.zero
            && let Some(kind) = failure.kind.as_deref()
            && let Some(message) = lock
                .lock()
                .await
                .explain(self, account, failure.code, kind)
                .await
        {
            return OperatorError::ZeroRecovery(message);
        }
        OperatorError::Ordinary(failure.format())
    }

    pub async fn validate(&self) -> Result<(), String> {
        for path in [
            "/tablesdb",
            "/users",
            "/teams",
            "/functions",
            "/sites",
            "/storage/buckets",
            "/messaging/messages",
            "/locale/codes",
            "/avatars/browsers/chrome?width=1&height=1",
            "/analytics/properties",
        ] {
            if send(self.account.request(self, Method::GET, path))
                .await
                .is_ok()
            {
                return Ok(());
            }
        }
        Err("Could not validate Appwrite access. Check APPWRITE_ENDPOINT, APPWRITE_PROJECT_ID and APPWRITE_API_KEY.".into())
    }
    pub async fn execute(
        &self,
        account: Option<&Account>,
        public: &str,
        a: &V,
        params: &V,
        ctx: &Ctx,
    ) -> Result<Execution, OperatorError> {
        let name = string(arg(a, "tool_name"));
        if name.is_empty() {
            return Err("tool_name is required.".into());
        }
        let r = self.index.route(name)?;
        let write = matches!(public, "appwrite_call_write_tool" | "appwrite_view_write");
        if write != r.mutating {
            let through = if r.mutating {
                "appwrite_call_write_tool with confirm_write=true"
            } else {
                "appwrite_call_tool"
            };
            return Err(format!(
                "Tool {name} is {}. Call it through {through}.",
                r.classification
            )
            .into());
        }
        if write && arg(a, "confirm_write") != true {
            return Err(format!(
                "Tool {name} is {}. Re-run appwrite_call_write_tool with confirm_write=true if you intend to mutate Appwrite state.",
                r.classification
            ).into());
        }
        let why = if write { reason(a, r)? } else { "" };
        let project = string(arg(a, "project_id"));
        let org = string(arg(a, "organization_id"));
        let environment = string(arg(a, "environment_id"));
        let raw = arguments(a)?;
        if write && r.approval {
            let mut msg = format!("Allow {name}?");
            for (label, val) in [
                ("Organization", org),
                ("Project", project),
                ("Environment", environment),
            ] {
                if !val.is_empty() {
                    msg.push_str(&format!("\n{label}: {val}"));
                }
            }
            if raw != json!({}) {
                let args = raw
                    .as_object()
                    .unwrap()
                    .iter()
                    .map(|(k, v)| format!("{}: {v}", json!(k)))
                    .collect::<Vec<_>>()
                    .join(", ");
                let full = format!("{{{args}}}");
                let tail = if full.chars().count() > 500 {
                    "…"
                } else {
                    ""
                };
                msg.push_str(&format!(
                    "\nArguments: {}{tail}",
                    full.chars().take(500).collect::<String>()
                ));
            }
            msg.push_str(&format!("\nReason: {why}"));
            if let Some(form) = approval(ctx, params, msg)? {
                return Ok(Execution::Protocol(form));
            }
        }
        if self.http {
            for (scope, id) in [("project", project), ("organization", org)] {
                if r.scope == scope && id.is_empty() {
                    let article = if scope == "project" { "a" } else { "an" };
                    return Err(format!(
                        "Tool {name} requires {scope}_id. Use appwrite_get_context to select {article} {scope}, then retry with that {scope} ID."
                    ).into());
                }
            }
        }
        let values = prepare(r, &raw)?;
        let account = account.ok_or(NO_PROJECT)?;
        let acc = account.target(self, project, org, environment).await?;
        let mut path = r.path.clone();
        for (token, key) in &r.paths {
            let value = if key == "$project" {
                acc.project.clone()
            } else {
                scalar(&values[key])
            };
            path = path.replace(&format!("{{{token}}}"), &segment(&value)?);
        }
        let mut body = json!({});
        for (wire, key) in &r.params {
            if !values[key].is_null() {
                body[wire] = values[key].clone();
            }
        }
        let method = Method::from_bytes(r.method.as_bytes()).map_err(|_| "Invalid method")?;

        // Keep binary reads streaming to enforce the hosted size limit before buffering.
        if r.binary {
            let mut query = vec![];
            for (key, value) in body.as_object().unwrap() {
                if let Some(items) = value.as_array() {
                    for (n, item) in items.iter().enumerate() {
                        query.push((format!("{key}[{n}]"), scalar(item)));
                    }
                } else {
                    query.push((key.clone(), scalar(value)))
                }
            }
            let response = match checked_send(acc.request(self, method, &path).query(&query)).await
            {
                Ok(response) => response,
                Err(failure) => return Err(self.operator_error(account, failure).await),
            };
            let result = self
                .binary(name, response, public == "appwrite_show")
                .await?;
            return Ok(Execution::Protocol(result));
        }
        let sdk = self.sdk_for(&acc.endpoint).await;
        let mut headers = std::collections::HashMap::<String, String>::new();
        for (key, value) in [
            ("project", acc.project),
            ("key", acc.key),
            ("organization", acc.organization),
            ("environment", acc.environment),
        ] {
            if !value.is_empty() {
                headers.insert(format!("x-appwrite-{key}"), value);
            }
        }
        if acc.admin {
            headers.insert("x-appwrite-mode".into(), "admin".into());
        }
        if let Some(token) = &acc.bearer {
            headers.insert("authorization".into(), format!("Bearer {token}"));
        }
        if write {
            headers.insert("x-appwrite-reason".into(), encode(why));
        }
        if r.multipart {
            headers.insert("content-type".into(), "multipart/form-data".into());
        }
        let mut fields = serde_json::from_value::<std::collections::HashMap<String, V>>(body)
            .map_err(|_| "Invalid body")?;
        let headers = Some(headers);
        let payload = match r.transport.as_str() {
            "call_text" => sdk
                .call_text(method, &path, headers, Some(fields))
                .await
                .map(V::String),
            "call_location" => sdk
                .call_location(method, &path, headers, Some(fields))
                .await
                .map(V::String),
            "upload" | "single_upload"
                if let Some(key) = ["file", "code", "attachment"]
                    .into_iter()
                    .find(|k| fields.contains_key(*k)) =>
            {
                let file = result::upload(fields.remove(key).unwrap(), self.http).await?;
                if r.transport == "single_upload" {
                    sdk.single_upload(method, &path, headers, fields, key, file)
                        .await
                } else {
                    let id = fields.get("fileId").and_then(V::as_str).map(str::to_owned);
                    sdk.upload(method, &path, headers, fields, key, file, id)
                        .await
                }
            }
            _ => sdk.call(method, &path, headers, Some(fields)).await,
        };
        let payload = match payload {
            Ok(data) => data,
            Err(error) => return Err(self.operator_error(account, error.into()).await),
        };
        // A successful HTTP exchange must stay successful even on SDK drift.
        // Borrow for conversion so the original response is available on error.
        let (mut payload, fallback) = if selects_columns(&values) {
            (payload, false)
        } else {
            match decode_model(name, &payload) {
                Ok(decoded) => (decoded, false),
                Err(_) => (payload, true),
            }
        };
        let view = matches!(public, "appwrite_show" | "appwrite_view_write");
        let mut names = std::collections::BTreeSet::new();
        if view || arg(a, "reveal_secrets") != true {
            if fallback {
                result::redact(&mut payload, result::Policy::Raw(&self.secrets), &mut names);
            } else if let Some(model) = response_model(name) {
                result::redact(&mut payload, result::Policy::Typed(model), &mut names);
            }
        }
        if view && !(write && fallback) {
            return Ok(Execution::Document(payload));
        }
        Ok(Execution::Protocol(
            self.output(name, payload, names, write, fallback).await,
        ))
    }
    // Cloned SDK clients share configuration. Never install a caller's identity
    // on a pooled client, even temporarily.
    async fn sdk_for(&self, endpoint: &str) -> appwrite_console::Client {
        let mut clients = self.sdk.lock().await;
        if let Some((_, client)) = clients.iter().find(|(url, _)| url == endpoint) {
            return client.clone();
        }
        let client = appwrite_console::Client::new()
            .set_endpoint(endpoint)
            .add_header("x-sdk-name", "mcp")
            .add_header(
                "user-agent",
                format!("AppwriteMCP/{}", self.info.server_info.version),
            );
        if clients.len() >= 16 {
            clients.pop_front();
        }
        clients.push_back((endpoint.into(), client.clone()));
        client
    }
}
