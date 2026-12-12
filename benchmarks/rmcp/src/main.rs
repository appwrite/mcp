//! Measurement-only operator subset. HTTP is restricted to synthetic loopback calls.
//! The live stdio path permits reads against the staging Zero project only.
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    model::*,
    service::{RequestContext, RoleServer},
    transport::{
        stdio,
        streamable_http_server::{
            StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
        },
    },
};
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    env,
    fmt::Write,
    sync::Arc,
};

#[derive(Deserialize)]
struct Entry {
    name: String,
    verb: String,
    mutating: bool,
    required: bool,
    tokens: Vec<String>,
    header: String,
    body: String,
}
#[derive(Deserialize)]
struct Catalog {
    info: Implementation,
    capabilities: ServerCapabilities,
    entries: Vec<Entry>,
    tools: Vec<Tool>,
    resources: Vec<Resource>,
    instructions: String,
    hints: Vec<Vec<String>>,
    limit: usize,
    uri: String,
}
type Index = HashMap<String, HashMap<String, Vec<usize>>>;
struct State {
    catalog: Catalog,
    index: Index,
    client: reqwest::Client,
    endpoint: String,
    http: bool,
}
#[derive(Clone)]
struct Bench(Arc<State>);

fn prefix(word: &str) -> &str {
    &word[..word.len().min(3)]
}
impl State {
    fn search(&self, query: &str) -> String {
        let c = &self.catalog;
        let mut spaced = String::new();
        let mut last = false;
        for ch in query.chars() {
            if last && ch.is_ascii_uppercase() {
                spaced.push(' ');
            }
            last = ch.is_ascii_lowercase() || ch.is_ascii_digit();
            spaced.push(ch.to_ascii_lowercase());
        }
        let tokens: HashSet<_> = spaced
            .split(|ch: char| !ch.is_ascii_alphanumeric())
            .filter(|s| s.len() >= 2)
            .collect();
        let intent = c
            .hints
            .iter()
            .position(|set| set.iter().any(|s| tokens.contains(s.as_str())))
            .map(|i| ["create", "update", "delete", "list", "get", "read"][i]);
        let mut scores = vec![0i32; c.entries.len()];
        let mut delta = vec![0i32; c.entries.len()];
        for t in tokens {
            let Some(group) = self.index.get(prefix(t)) else {
                continue;
            };
            delta.fill(0);
            for (w, ids) in group {
                let points = if w == t {
                    5
                } else if t.len() >= 3
                    && t.len().abs_diff(w.len()) <= 2
                    && t.as_bytes()
                        .iter()
                        .zip(w.as_bytes())
                        .take_while(|(a, b)| a == b)
                        .count()
                        >= 3.max(t.len().min(w.len()).saturating_sub(2))
                {
                    3
                } else {
                    continue;
                };
                for &id in ids {
                    delta[id] = delta[id].max(points);
                }
            }
            for (s, d) in scores.iter_mut().zip(&delta) {
                *s += d;
            }
        }
        let lower = query.to_lowercase();
        let mut ranked = Vec::new();
        for (e, mut s) in c.entries.iter().zip(scores) {
            if e.mutating && !matches!(intent, Some("create" | "update" | "delete")) {
                continue;
            }
            let named = lower.contains(&e.name);
            if s == 0 && !named {
                continue;
            }
            s += match intent {
                Some("read") => {
                    if e.mutating {
                        -5
                    } else {
                        6
                    }
                }
                Some(v) if v == e.verb => 12,
                Some(v) if matches!(v, "get" | "list") == e.mutating => -5,
                None if !e.mutating => 2,
                _ => 0,
            };
            if e.required {
                s += 3;
            }
            if named {
                s += 10;
            }
            if s > 0 {
                ranked.push((-s, e));
            }
        }
        ranked.sort_unstable_by(|a, b| a.0.cmp(&b.0).then(a.1.name.cmp(&b.1.name)));
        if ranked.is_empty() {
            return "No Appwrite tools matched. Try broader terms.".into();
        }
        let mut out = String::new();
        for (i, (s, e)) in ranked.iter().take(c.limit).enumerate() {
            writeln!(out, "{}. {} score={}{}", i + 1, e.header, -s, e.body).unwrap();
        }
        write!(out,"\nRun each match through its call_tool with tool_name and arguments: reads through appwrite_call_tool, everything else through appwrite_call_write_tool with confirm_write=true and a reason. Full catalog resource: {}",c.uri).unwrap();
        out
    }
}

// Explicit projection for this one SDK response. No arbitrary payload passthrough.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct Bucket {
    #[serde(rename = "$id")]
    id: String,
    #[serde(rename = "$createdAt")]
    created: String,
    #[serde(rename = "$updatedAt")]
    updated: String,
    #[serde(rename = "$permissions")]
    permissions: Vec<String>,
    file_security: bool,
    name: String,
    #[serde(default)]
    description: String,
    enabled: bool,
    maximum_file_size: f64,
    allowed_file_extensions: Vec<String>,
    compression: String,
    encryption: bool,
    antivirus: bool,
    transformations: bool,
    strip_metadata: bool,
    total_size: f64,
}
#[derive(Deserialize, Serialize)]
struct Buckets {
    total: f64,
    buckets: Vec<Bucket>,
}

impl State {
    async fn run(&self, p: CallToolRequestParams) -> Result<String, &'static str> {
        let args = serde_json::Value::Object(p.arguments.unwrap_or_default());
        let name = p.name.as_ref();
        if name == "appwrite_search_tools" {
            let q = args["query"].as_str().ok_or("missing query")?.trim();
            if q.len() < 3 || !q.is_ascii() || args.as_object().unwrap().len() != 1 {
                return Err("unsupported search");
            }
            return Ok(self.search(q));
        }
        if self.http && args["project_id"] != "bench" {
            return Err("fixture project required");
        }
        if name == "appwrite_call_tool" && args["tool_name"] == "storage_create_bucket" {
            return Err(
                "Tool storage_create_bucket is write. Call it through appwrite_call_write_tool with confirm_write=true.",
            );
        }
        let url = format!("{}/storage/buckets", self.endpoint);
        if name == "appwrite_call_tool"
            && args["tool_name"] == "storage_list_buckets"
            && args["arguments"].is_null()
        {
            let response = self
                .client
                .get(url)
                .send()
                .await
                .map_err(|_| "read failed")?
                .error_for_status()
                .map_err(|_| "read refused")?;
            let data = response
                .json::<Buckets>()
                .await
                .map_err(|_| "invalid bucket list")?;
            return serde_json::to_string_pretty(&data).map_err(|_| "serialization failed");
        }
        if self.http
            && name == "appwrite_call_write_tool"
            && args["tool_name"] == "storage_create_bucket"
            && args["confirm_write"] == true
            && args["reason"] == "Exercise local fixture"
            && args["arguments"] == serde_json::json!({"bucket_id":"example","name":"Example"})
        {
            let data = self
                .client
                .post(url)
                .header("x-appwrite-reason", "Exercise%20local%20fixture")
                .json(&serde_json::json!({"bucketId":"example","name":"Example"}))
                .send()
                .await
                .map_err(|_| "write failed")?
                .error_for_status()
                .map_err(|_| "write refused")?
                .json::<Bucket>()
                .await
                .map_err(|_| "invalid bucket")?;
            return serde_json::to_string_pretty(&data).map_err(|_| "serialization failed");
        }
        Err("outside benchmark subset")
    }
}
impl Bench {
    fn metadata(&self) -> Option<MetaObject> {
        self.0.http.then(|| {
            let mut meta = MetaObject::default();
            meta.insert(
                "io.modelcontextprotocol/serverInfo".into(),
                serde_json::json!(&self.0.catalog.info),
            );
            meta
        })
    }
}
impl ServerHandler for Bench {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(self.0.catalog.capabilities.clone())
            .with_server_info(self.0.catalog.info.clone())
            .with_instructions(self.0.catalog.instructions.clone())
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        Ok(ListToolsResult {
            meta: self.metadata(),
            tools: self.0.catalog.tools.clone(),
            ..Default::default()
        })
    }
    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult {
            meta: self.metadata(),
            resources: self.0.catalog.resources.clone(),
            ..Default::default()
        })
    }
    async fn call_tool(
        &self,
        p: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let mut result = match self.0.run(p).await {
            Ok(s) => CallToolResult::success(vec![ContentBlock::text(s)]),
            Err(e) => CallToolResult::error(vec![ContentBlock::text(e)]),
        };
        result.meta = self.metadata();
        Ok(result.into())
    }
}

#[tokio::main(worker_threads = 2)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let http = env::args().nth(1).as_deref() == Some("http");
    let file = if http { "http.json" } else { "stdio.json" };
    let catalog: Catalog = serde_json::from_slice(&std::fs::read(
        env::current_exe()?
            .parent()
            .unwrap()
            .parent()
            .unwrap()
            .join(file),
    )?)?;
    let mut index = Index::new();
    for (i, e) in catalog.entries.iter().enumerate() {
        for t in &e.tokens {
            index
                .entry(prefix(t).into())
                .or_default()
                .entry(t.clone())
                .or_default()
                .push(i);
        }
    }
    let endpoint = env::var("APPWRITE_ENDPOINT")?;
    let mut headers = reqwest::header::HeaderMap::new();
    if http {
        let u = reqwest::Url::parse(&endpoint)?;
        assert!(u.scheme() == "http" && u.host_str() == Some("127.0.0.1") && u.path() == "/v1");
        headers.insert("authorization", "Bearer e2e-access-token".parse()?);
        headers.insert("x-appwrite-project", "bench".parse()?);
        headers.insert("x-appwrite-mode", "admin".parse()?);
    } else {
        assert_eq!(endpoint, "https://cloud.staging.appwrite.io/v1");
        headers.insert(
            "x-appwrite-project",
            env::var("APPWRITE_PROJECT_ID")?.parse()?,
        );
        let mut key = reqwest::header::HeaderValue::from_str(&env::var("APPWRITE_API_KEY")?)?;
        key.set_sensitive(true);
        headers.insert("x-appwrite-key", key);
    }
    headers.insert("x-sdk-name", "mcp".parse()?);
    headers.insert("x-appwrite-response-format", "2.8.0".parse()?);
    let client = reqwest::Client::builder()
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .no_proxy()
        .timeout(std::time::Duration::from_secs(20))
        .build()?;
    if !http {
        client
            .get(format!("{endpoint}/tablesdb"))
            .send()
            .await?
            .error_for_status()?
            .json::<serde_json::Value>()
            .await?;
    }
    let bench = Bench(Arc::new(State {
        catalog,
        index,
        client,
        endpoint,
        http,
    }));
    if !http {
        bench.serve(stdio()).await?.waiting().await?;
        return Ok(());
    }
    let service = StreamableHttpService::new(
        move || Ok(bench.clone()),
        Arc::new(LocalSessionManager::default()),
        StreamableHttpServerConfig::default()
            .with_legacy_session_mode(false)
            .with_json_response(true),
    );
    let app = axum::Router::new()
        .route_service("/", service)
        .layer(axum::middleware::from_fn(
            |req: axum::extract::Request, next: axum::middleware::Next| async move {
                if req
                    .headers()
                    .get("authorization")
                    .and_then(|v| v.to_str().ok())
                    != Some("Bearer e2e-access-token")
                {
                    return Err(axum::http::StatusCode::UNAUTHORIZED);
                }
                Ok(next.run(req).await)
            },
        ));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    println!("http://{}", socket.local_addr()?);
    axum::serve(socket, app)
        .with_graceful_shutdown(async {
            use tokio::io::AsyncReadExt;
            let _ = tokio::io::stdin().read_u8().await;
        })
        .await?;
    Ok(())
}
