//! Map operator calls onto the generated Console API descriptors.
use super::*;
use catalog::{Route, Transport};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use reqwest::{Method, RequestBuilder};
use std::collections::HashMap;

mod sites;

// Region routing is global per project. No token, project document or authorization
// decision is cached. Appwrite still checks the caller on every data request.
type RegionSlot = Arc<Mutex<Option<(std::time::Instant, String)>>>;
#[derive(Default)]
pub struct Regions(Mutex<std::collections::HashMap<String, RegionSlot>>);
impl Regions {
    async fn slot(&self, project: &str) -> RegionSlot {
        let mut slots = self.0.lock().await;
        if slots.len() >= 4096
            && !slots.contains_key(project)
            && let Some(key) = slots.keys().next().cloned()
        {
            slots.remove(&key);
        }
        slots.entry(project.into()).or_default().clone()
    }

    fn region(doc: &V) -> Option<&str> {
        let region = string(&doc["region"]);
        (!region.is_empty()
            && region.len() <= 63
            && region.bytes().all(|c| c.is_ascii_alphanumeric()))
        .then_some(region)
    }

    pub async fn remember<'a>(&self, doc: &'a V) -> Option<&'a str> {
        let id = string(&doc["$id"]);
        let region = Self::region(doc)?;
        if id.is_empty() {
            return None;
        }
        *self.slot(id).await.lock().await = Some((std::time::Instant::now(), region.into()));
        Some(region)
    }

    async fn lookup(
        &self,
        account: &Account,
        s: &State,
        project: &str,
    ) -> Result<Option<String>, String> {
        let id = segment(project)?;
        let slot = self.slot(project).await;
        let mut cached = slot.lock().await;
        if let Some((at, value)) = &*cached
            && at.elapsed().as_secs() < 300
        {
            return Ok(Some(value.clone()));
        }
        // A grant can list its accessible projects without project.read.
        let doc = account
            .get(s, &format!("/projects/{id}"))
            .await
            .unwrap_or_default();
        let region = if let Some(region) = Self::region(&doc) {
            region.to_owned()
        } else {
            let Some(region) = account.oauth_region(s, project).await else {
                return Ok(None);
            };
            region
        };
        *cached = Some((std::time::Instant::now(), region.clone()));
        Ok(Some(region))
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
// The pinned SDK models trail the API, so a field they do not declare is copied
// back from the response. No model vouches for such a field: it is redacted by name.
fn restore(
    decoded: &mut V,
    raw: &V,
    secrets: Option<&HashSet<String>>,
    names: &mut std::collections::BTreeSet<String>,
) {
    match (decoded, raw) {
        (V::Object(decoded), V::Object(raw)) => {
            let mut extra = serde_json::Map::new();
            for (key, value) in raw {
                match decoded.get_mut(key) {
                    Some(known) => restore(known, value, secrets, names),
                    None => {
                        extra.insert(key.clone(), value.clone());
                    }
                }
            }
            let mut extra = V::Object(extra);
            if let Some(secrets) = secrets {
                result::redact(&mut extra, result::Policy::Raw(secrets), names);
            }
            if let V::Object(extra) = extra {
                decoded.extend(extra);
            }
        }
        (V::Array(decoded), V::Array(raw)) if decoded.len() == raw.len() => {
            for (known, value) in decoded.iter_mut().zip(raw) {
                restore(known, value, secrets, names);
            }
        }
        _ => (),
    }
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
    fn headers(&self) -> HashMap<String, String> {
        let mut headers = HashMap::from([("x-appwrite-project".into(), self.project.clone())]);
        if let Some(token) = &self.bearer {
            headers.insert("authorization".into(), format!("Bearer {token}"));
        } else if !self.key.is_empty() {
            headers.insert("x-appwrite-key".into(), self.key.clone());
        }
        for (name, value) in [
            ("organization", &self.organization),
            ("environment", &self.environment),
        ] {
            if !value.is_empty() {
                headers.insert(format!("x-appwrite-{name}"), value.clone());
            }
        }
        if self.admin {
            headers.insert("x-appwrite-mode".into(), "admin".into());
        }
        headers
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
            .header("x-appwrite-response-format", "2.8.0");
        for (name, value) in self.headers() {
            r = r.header(name, value);
        }
        r
    }
    pub async fn get(&self, s: &State, path: &str) -> Response {
        json_response(self.request(s, Method::GET, path)).await
    }
    async fn oauth_region(&self, s: &State, project: &str) -> Option<String> {
        let path = format!("/oauth2/{}/projects", self.project);
        let mut offset = 0;
        loop {
            let page = self
                .get(s, &format!("{path}?limit=100&offset={offset}"))
                .await
                .ok()?;
            let projects = page["projects"].as_array()?;
            if let Some(doc) = projects.iter().find(|doc| doc["$id"] == project) {
                return Regions::region(doc).map(str::to_owned);
            }
            offset += projects.len() as u64;
            if projects.is_empty() || offset >= page["total"].as_u64()? {
                return None;
            }
        }
    }

    // Only the region label comes from discovery. Never forward a bearer to a returned URL.
    pub fn route(&mut self, base: &str, region: &str) -> Result<(), String> {
        if region == "default" {
            self.endpoint = base.into();
            return Ok(());
        }
        let mut url = reqwest::Url::parse(base).map_err(|_| "Invalid endpoint")?;
        let host = url.host_str().unwrap_or_default();
        let host = match host.split_once('.') {
            Some((prefix, "cloud.appwrite.io"))
                if serde_json::from_value::<appwrite_console::enums::Region>(json!(prefix))
                    .is_ok() =>
            {
                "cloud.appwrite.io"
            }
            _ => host,
        };
        if !host.starts_with(&format!("{region}.")) {
            url.set_host(Some(&format!("{region}.{host}")))
                .map_err(|_| "Invalid region")?;
        }
        self.endpoint = url.to_string();
        Ok(())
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
                if let Some(region) = s.regions.lookup(self, s, project).await? {
                    acc.route(&self.endpoint, &region)?;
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
const FAILED: &str = "Appwrite request failed";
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
            return format!("{FAILED}: {}", self.message);
        }
        let kind = self.kind.map(|t| format!(", type={t}")).unwrap_or_default();
        let message = self
            .message
            .replace('\n', " ")
            .chars()
            .take(500)
            .collect::<String>();
        format!("{FAILED} (code={}{kind}): {message}", self.code)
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

fn supports_form(ctx: &Ctx) -> bool {
    let caps = ctx
        .client_capabilities()
        .map(|c| json!(c))
        .unwrap_or_default();
    let el = &caps["elicitation"];
    modern(ctx) && el.is_object() && (el.get("form").is_some() || el.get("url").is_none())
}

fn confirmation_form(message: String, schema: V) -> V {
    json!({
        "resultType":"input_required",
        "inputRequests":{"confirm":{"method":"elicitation/create","params":{
            "mode":"form","message":message,"requestedSchema":schema
        }}}
    })
}

pub fn approval(ctx: &Ctx, params: &V, message: String) -> Result<Option<V>, String> {
    if !supports_form(ctx) {
        return Ok(None);
    }
    match string(&params["inputResponses"]["confirm"]["action"]) {
        "accept" => Ok(None),
        "" => Ok(Some(confirmation_form(message, json!({"type":"object","properties":{}})))),
        _ => Err("The user did not approve this change, so it was not made. Do not retry it unless they ask again.".into())
    }
}
fn approval_message(
    r: &Route,
    org: &str,
    project: &str,
    environment: &str,
    raw: &V,
    why: Option<&str>,
) -> String {
    let mut msg = format!("Allow {}?", r.name);
    for (label, val) in [
        ("Organization", org),
        ("Project", project),
        ("Environment", environment),
    ] {
        if !val.is_empty() {
            msg.push_str(&format!("\n{label}: {val}"));
        }
    }
    if let Some(args) = raw.as_object().filter(|args| !args.is_empty()) {
        let args = args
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
    if let Some(why) = why {
        msg.push_str(&format!("\nReason: {why}"));
    }
    msg
}

#[derive(Clone, Copy)]
pub enum Call {
    OperatorRead,
    OperatorWrite,
    ViewRead,
    ViewWrite,
}

impl Call {
    fn is_view(self) -> bool {
        matches!(self, Self::ViewRead | Self::ViewWrite)
    }

    fn reason<'a>(self, a: &'a V, r: &Route) -> Result<Option<&'a str>, String> {
        let tool = match self {
            Self::OperatorRead | Self::ViewRead => return Ok(None),
            Self::ViewWrite if a.get("reason").is_none() => return Ok(None),
            Self::ViewWrite => "appwrite_view_write",
            Self::OperatorWrite => "appwrite_call_write_tool",
        };
        let reason = string(&a["reason"]).trim();
        if reason.is_empty() {
            if self.is_view() {
                return Err("Supply a non-empty reason or omit it for appwrite_view_write.".into());
            }
            return Err(format!(
                "Tool {} is {}. Re-run {tool} with reason set to why you are making this change, in one line (max 256 characters). Appwrite records it on the project's audit log.",
                r.name, r.classification
            ));
        }
        let len = reason.chars().count();
        if len > 256 {
            return Err(format!(
                "reason must be at most 256 characters; it has {len}. Shorten it. Re-run {tool} with it fixed."
            ));
        }
        if reason
            .chars()
            .any(|c| c.is_control() || matches!(c as u32,0x2028..=0x202e|0x2066..=0x2069))
        {
            return Err(format!(
                "reason must be one line of text without control characters (line breaks, tabs, terminal escapes or bidirectional controls). Re-run {tool} with it fixed."
            ));
        }
        Ok(Some(reason))
    }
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
fn argument_key(name: &str) -> String {
    // Split before a capital at a word boundary, keeping acronyms like ID together.
    let mut key = String::new();
    let mut chars = name.trim_start_matches('$').chars().peekable();
    let mut prev = '_';
    while let Some(c) = chars.next() {
        if matches!(c, '-' | '_' | ' ' | '.') {
            prev = '_';
            continue;
        }
        if !key.is_empty()
            && (prev == '_'
                || c.is_ascii_uppercase()
                    && (prev.is_ascii_lowercase()
                        || prev.is_ascii_digit()
                        || chars.peek().is_some_and(char::is_ascii_lowercase)))
        {
            key.push('_');
        }
        key.push(c.to_ascii_lowercase());
        prev = c;
    }
    key
}
fn prepare(route: &Route, raw: &V) -> Response {
    let mut values = json!({});
    let props = route.schema["properties"]
        .as_object()
        .ok_or("Invalid tool schema")?;
    for (name, v) in raw.as_object().ok_or("Expected arguments object")? {
        let mut key = if props.contains_key(name) {
            name.clone()
        } else {
            argument_key(name)
        };
        if key == "id" && !props.contains_key("id") {
            let ids = props
                .keys()
                .filter(|k| k.ends_with("_id") && values.get(k).is_none())
                .collect::<Vec<_>>();
            if ids.len() == 1 {
                key = ids[0].clone();
            }
        }
        let schema = props.get(&key).ok_or_else(|| {
            let allowed = props.keys().map(String::as_str).collect::<Vec<_>>();
            format!(
                "Unsupported arguments for {}: {name}. Allowed arguments: {}.",
                route.name,
                allowed.join(", ")
            )
        })?;
        if let Some(existing) = values.get(&key) {
            if existing == v {
                continue;
            }
            return Err(format!("Conflicting values provided for '{key}'."));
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
struct BoundRequest {
    method: Method,
    path: String,
    fields: HashMap<String, V>,
}

impl BoundRequest {
    fn new(r: &Route, acc: &Account, values: &V) -> Result<Self, String> {
        let mut path = r.path.clone();
        for (token, key) in &r.paths {
            let value = if key == "$project" {
                acc.project.clone()
            } else {
                scalar(&values[key])
            };
            path = path.replace(&format!("{{{token}}}"), &segment(&value)?);
        }
        let fields = r
            .params
            .iter()
            .filter(|(_, key)| !values[*key].is_null())
            .map(|(wire, key)| (wire.clone(), values[key].clone()))
            .collect();
        let method = Method::from_bytes(r.method.as_bytes()).map_err(|_| "Invalid method")?;
        Ok(Self {
            method,
            path,
            fields,
        })
    }

    fn download(self, account: &Account, state: &State) -> RequestBuilder {
        let mut query = vec![];
        for (key, value) in self.fields {
            if let Some(items) = value.as_array() {
                for (n, item) in items.iter().enumerate() {
                    query.push((format!("{key}[{n}]"), scalar(item)));
                }
            } else {
                query.push((key, scalar(&value)))
            }
        }
        account
            .request(state, self.method, &self.path)
            .query(&query)
    }
}

// Why a tool call failed, so metrics can tell a caller's mistake from an outage.
pub enum OperatorError {
    Confirmation(String),
    WrongTool(String),
    Input(String),
    Upstream(u16, String),
    TooLarge(String),
    Internal(String),
    ZeroRecovery(String),
}

// A plain message describes input the caller can correct.
impl From<String> for OperatorError {
    fn from(message: String) -> Self {
        Self::Input(message)
    }
}

impl From<&str> for OperatorError {
    fn from(message: &str) -> Self {
        Self::Input(message.into())
    }
}

impl From<OperatorError> for String {
    fn from(error: OperatorError) -> Self {
        match error {
            OperatorError::Confirmation(message)
            | OperatorError::WrongTool(message)
            | OperatorError::Input(message)
            | OperatorError::Upstream(_, message)
            | OperatorError::TooLarge(message)
            | OperatorError::Internal(message)
            | OperatorError::ZeroRecovery(message) => message,
        }
    }
}

impl OperatorError {
    pub fn category(&self) -> &'static str {
        match self {
            Self::Confirmation(_) => "write_confirmation",
            Self::WrongTool(_) => "wrong_call_tool",
            Self::Input(_) => "input_validation",
            Self::Upstream(400..500, _) | Self::ZeroRecovery(_) => "appwrite_4xx",
            Self::Upstream(500..600, _) => "appwrite_5xx",
            Self::TooLarge(_) => "response_too_large",
            Self::Upstream(..) | Self::Internal(_) => "internal",
        }
    }
    // Classify a message from `send`, which formats every Appwrite failure.
    pub fn reported(message: String) -> Self {
        let Some(rest) = message.strip_prefix(FAILED) else {
            return Self::Input(message);
        };
        let code = rest
            .strip_prefix(" (code=")
            .and_then(|rest| rest.get(..3)?.parse().ok())
            .unwrap_or(0);
        Self::Upstream(code, message)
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
        if self.http {
            telemetry::report_failure(failure.code);
        }
        OperatorError::Upstream(failure.code, failure.format())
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
            match checked_send(self.account.request(self, Method::GET, path)).await {
                Ok(_) => return Ok(()),
                // An unreachable endpoint fails every probe the same way.
                Err(failure) if failure.code == 0 => break,
                Err(_) => {}
            }
        }
        Err("Could not validate Appwrite access. Check APPWRITE_ENDPOINT, APPWRITE_PROJECT_ID and APPWRITE_API_KEY.".into())
    }
    pub async fn execute(
        &self,
        account: Option<&Account>,
        call: Call,
        a: &V,
        params: &V,
        ctx: &Ctx,
    ) -> Result<Execution, OperatorError> {
        let name = string(arg(a, "tool_name"));
        if name.is_empty() {
            return Err("tool_name is required.".into());
        }
        let r = self.index.route(name)?;
        let write = matches!(call, Call::OperatorWrite | Call::ViewWrite);
        if write != r.mutating {
            let through = if r.mutating {
                "appwrite_call_write_tool with confirm_write=true"
            } else {
                "appwrite_call_tool"
            };
            return Err(OperatorError::WrongTool(format!(
                "Tool {name} is {}. Call it through {through}.",
                r.classification
            )));
        }
        if write && arg(a, "confirm_write") != true {
            return Err(OperatorError::Confirmation(format!(
                "Tool {name} is {}. Re-run appwrite_call_write_tool with confirm_write=true if you intend to mutate Appwrite state.",
                r.classification
            )));
        }
        let why = call.reason(a, r).map_err(OperatorError::Confirmation)?;
        let org = string(arg(a, "organization_id"));
        let environment = string(arg(a, "environment_id"));
        // Resolve the target once for approval and dispatch. A nested
        // arguments.project_id still identifies the resource in the path.
        let project = if self.http && r.requires_console_project() {
            if !environment.is_empty() {
                return Err(format!("Tool {name} does not support environment_id.").into());
            }
            ""
        } else {
            string(arg(a, "project_id"))
        };
        let raw = arguments(a)?;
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
        let mut values = prepare(r, &raw)?;
        if write && r.approval {
            let msg = approval_message(r, org, project, environment, &values, why);
            if let Some(form) = approval(ctx, params, msg).map_err(OperatorError::Confirmation)? {
                return Ok(Execution::Protocol(form));
            }
        }
        let account = account.ok_or(NO_PROJECT)?;
        let acc = account.target(self, project, org, environment).await?;
        if name == "sites_create"
            && let Some(form) = sites::choose_analytics(&acc, &mut values, ctx, params)?
        {
            return Ok(Execution::Protocol(form));
        }
        let request = BoundRequest::new(r, &acc, &values)?;
        if matches!(r.transport, Transport::CallBytes) {
            let response = match checked_send(request.download(&acc, self)).await {
                Ok(response) => response,
                Err(failure) => return Err(self.operator_error(account, failure).await),
            };
            let result = self
                .binary(name, response, matches!(call, Call::ViewRead))
                .await?;
            return Ok(Execution::Protocol(result));
        }
        let mut payload = self.send_sdk(&acc, r, request, why).await?;
        let mut warning = None;
        if name == "sites_create"
            && values["analytics"] == true
            && payload["analyticsEnabled"] != true
        {
            let requested_id = string(&values["site_id"]);
            let created_id = string(&payload["$id"]);
            match self
                .enable_site_analytics(&acc, requested_id, created_id, why)
                .await
            {
                Ok(updated) => payload = updated,
                Err(message) => {
                    warning = Some(format!(
                        "Site created. {message} Do not retry sites_create."
                    ))
                }
            }
        }
        let mut result = self.present(r, call, a, &values, payload).await;
        if let Some(message) = warning
            && let Execution::Protocol(reply) = &mut result
            && let Some(content) = reply["content"].as_array_mut()
        {
            content.push(text(message));
        }
        Ok(result)
    }

    async fn send_sdk(
        &self,
        acc: &Account,
        r: &Route,
        request: BoundRequest,
        why: Option<&str>,
    ) -> Result<V, OperatorError> {
        let BoundRequest {
            method,
            path,
            mut fields,
        } = request;
        let sdk = self.sdk_for(&acc.endpoint).await;
        let mut headers = acc.headers();
        if let Some(why) = why {
            headers.insert("x-appwrite-reason".into(), encode(why));
        }
        if r.multipart {
            headers.insert("content-type".into(), "multipart/form-data".into());
        }
        let headers = Some(headers);
        let payload = match &r.transport {
            Transport::Call => sdk.call(method, &path, headers, Some(fields)).await,
            Transport::CallText => sdk
                .call_text(method, &path, headers, Some(fields))
                .await
                .map(V::String),
            Transport::CallLocation => sdk
                .call_location(method, &path, headers, Some(fields))
                .await
                .map(V::String),
            Transport::Upload { upload_field } | Transport::SingleUpload { upload_field } => {
                if let Some(input) = fields.remove(upload_field) {
                    let file = result::upload(input, self.http).await?;
                    if matches!(r.transport, Transport::SingleUpload { .. }) {
                        sdk.single_upload(method, &path, headers, fields, upload_field, file)
                            .await
                    } else {
                        let id = fields.get("fileId").and_then(V::as_str).map(str::to_owned);
                        sdk.upload(method, &path, headers, fields, upload_field, file, id)
                            .await
                    }
                } else {
                    // Optional attachment omitted. Required fields were checked by prepare.
                    sdk.call(method, &path, headers, Some(fields)).await
                }
            }
            Transport::CallBytes => {
                return Err(OperatorError::Internal(
                    "Binary reads require streaming.".into(),
                ));
            }
        };
        match payload {
            Ok(data) => Ok(data),
            Err(error) => Err(self.operator_error(acc, error.into()).await),
        }
    }

    async fn present(&self, r: &Route, call: Call, a: &V, values: &V, payload: V) -> Execution {
        let name = r.name.as_str();
        let write = r.mutating;
        // A successful HTTP exchange must stay successful even on SDK drift.
        // Borrow for conversion so the original response is available on error.
        let view = call.is_view();
        let hide = view || arg(a, "reveal_secrets") != true;
        let mut names = std::collections::BTreeSet::new();
        let (mut payload, fallback) = if selects_columns(values) {
            (payload, false)
        } else {
            match decode_model(name, &payload) {
                Ok(mut decoded) => {
                    restore(
                        &mut decoded,
                        &payload,
                        hide.then_some(&self.secrets),
                        &mut names,
                    );
                    (decoded, false)
                }
                Err(_) => {
                    if self.http {
                        telemetry::report_model_drift(name);
                    }
                    (payload, true)
                }
            }
        };
        if hide {
            if fallback {
                result::redact(&mut payload, result::Policy::Raw(&self.secrets), &mut names);
            } else if let Some(model) = response_model(name) {
                result::redact(&mut payload, result::Policy::Typed(model), &mut names);
            }
        }
        if view && !(write && fallback) {
            return Execution::Document(payload);
        }
        Execution::Protocol(self.output(name, payload, names, write, fallback).await)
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
