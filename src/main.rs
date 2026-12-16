//! Native MCP runtime. No interpreter, Python bindings or subprocesses.
mod api;
mod auth;
mod catalog;
mod context;
mod docs;
mod events;
mod outbound;
mod ranking;
mod result;
mod skills;
mod telemetry;
mod views;
mod zero;

use api::{Account, OperatorError};
use catalog::Index;
use clap::Parser;
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    model::*,
    service::{RequestContext, RoleServer},
};
use serde::de::DeserializeOwned;
use serde_json::{Value as V, json};
use std::{
    collections::{HashSet, VecDeque},
    env,
    sync::Arc,
};
use tokio::sync::Mutex;

type Ctx = RequestContext<RoleServer>;
const NO_PROJECT: &str = "No Appwrite project is configured. Call appwrite_create_zero_project to create a temporary one, or set APPWRITE_PROJECT_ID and APPWRITE_API_KEY.";
type Response = Result<V, String>;
fn string(v: &V) -> &str {
    v.as_str().unwrap_or_default()
}
fn arg<'a>(v: &'a V, key: &str) -> &'a V {
    if let Some(value) = v.get(key) {
        return value;
    }
    let mut camel = String::new();
    let mut upper = false;
    for c in key.chars() {
        if c == '_' {
            upper = true;
        } else {
            camel.push(if upper { c.to_ascii_uppercase() } else { c });
            upper = false;
        }
    }
    &v[camel]
}
fn text(s: impl AsRef<str>) -> V {
    json!({"type":"text","text":s.as_ref()})
}
fn ok(s: impl AsRef<str>) -> V {
    json!({"content":[text(s)],"isError":false})
}
fn pretty(v: &V) -> String {
    serde_json::to_string_pretty(v).expect("JSON value")
}
fn typed<T: DeserializeOwned>(v: V) -> Result<T, ErrorData> {
    serde_json::from_value(v)
        .map_err(|_| ErrorData::internal_error("Invalid server response", None))
}
fn modern(ctx: &Ctx) -> bool {
    ctx.protocol_version()
        .is_some_and(|p| p.as_str() >= ProtocolVersion::V_2026_07_28.as_str())
}
/// The hosted server keeps no session, so before 2026-07-28 it never learns a
/// host's capabilities: rmcp then reports empty ones, which would hide the views
/// from every such host. Only what the request itself carries counts there.
fn apps(ctx: &Ctx, http: bool) -> usize {
    let capabilities = if http {
        ctx.meta.client_capabilities()
    } else {
        ctx.client_capabilities()
    };
    usize::from(capabilities.is_none_or(|caps| {
        caps.extensions
            .as_ref()
            .and_then(|ext| ext.get("io.modelcontextprotocol/ui"))
            .is_some_and(|settings| {
                settings
                    .get("mimeTypes")
                    .and_then(V::as_array)
                    .is_none_or(|types| types.iter().any(|t| t == "text/html;profile=mcp-app"))
            })
    }))
}

struct State {
    index: Index,
    info: ServerConfig,
    tools: [ListToolsResult; 2],
    resources: [ListResourcesResult; 2],
    templates: ListResourceTemplatesResult,
    skills: Vec<skills::Embedded>,
    store: Mutex<VecDeque<(String, String, String)>>,
    regions: api::Regions,
    sdk: Mutex<VecDeque<(String, appwrite_console::Client)>>,
    http: bool,
    client: reqwest::Client,
    account: Account,
    zero: Option<Mutex<zero::Zero>>,
    docs: Option<docs::Docs>,
    secrets: HashSet<String>,
    view: String,
    notice: Option<String>,
    docs_instructions: String,
}
#[derive(Clone)]
struct Server(Arc<State>, bool);

impl Server {
    fn skills(&self, ctx: &Ctx) -> &[skills::Embedded] {
        if self.1 || !modern(ctx) {
            return &[];
        }
        &self.0.skills
    }

    fn server_meta(&self) -> MetaObject {
        MetaObject(rmcp::object!({
            "io.modelcontextprotocol/serverInfo": self.get_info().server_info
        }))
    }

    fn stamp(&self, ctx: &Ctx, v: &mut V) {
        if modern(ctx) {
            if v.get("inputRequests").is_none() {
                v["resultType"] = json!("complete");
            }
            v["_meta"]["io.modelcontextprotocol/serverInfo"] = json!(self.get_info().server_info);
        }
    }

    async fn dispatch(&self, name: &str, a: &V, params: &V, ctx: &Ctx) -> Result<V, OperatorError> {
        let state = &self.0;
        if name == "appwrite_search_docs"
            && let Some(docs) = &state.docs
        {
            let payload = docs.find(a).await.map_err(|message| {
                if message.starts_with("query") || message.starts_with("limit") {
                    OperatorError::Input(message)
                } else {
                    OperatorError::Internal(message)
                }
            })?;
            return Ok(if payload["results"] == json!([]) {
                ok(format!(
                    "No documentation matched \"{}\". Try broader terms.",
                    string(&payload["query"])
                ))
            } else {
                state
                    .preview(name, vec![text(pretty(&payload))], None)
                    .await
            });
        }
        if self.1 {
            return Err(format!("Unknown tool: {name}. Use appwrite_search_docs.").into());
        }
        if name == "appwrite_search_tools" {
            return Ok(ok(state.index.search(a)?));
        }
        let account = if let Some(lock) = &state.zero {
            let mut z = lock.lock().await;
            if name.ends_with("_zero_project") {
                return Ok(z.call(state, name, a, params, ctx).await?);
            }
            z.account().ok()
        } else if state.http {
            let token = ctx
                .extensions
                .get::<axum::http::request::Parts>()
                .and_then(|p| p.extensions.get::<auth::Verified>())
                .ok_or_else(|| OperatorError::Internal("Missing verified OAuth identity".into()))?;
            Some(Account {
                bearer: Some(token.0.clone()),
                ..state.account.clone()
            })
        } else {
            Some(state.account.clone())
        };
        match name {
            "appwrite_show" | "appwrite_view_write" if apps(ctx, state.http) == 1 => {
                views::call(
                    state,
                    account.as_ref().ok_or(NO_PROJECT)?,
                    name,
                    a,
                    params,
                    ctx,
                )
                .await
            }
            "appwrite_get_context" => state
                .context(account.as_ref().ok_or(NO_PROJECT)?, a)
                .await
                .map(|v| ok(pretty(&v)))
                .map_err(OperatorError::reported),
            "appwrite_call_tool" => state
                .execute(account.as_ref(), api::Call::OperatorRead, a, params, ctx)
                .await
                .map(api::Execution::value),
            "appwrite_call_write_tool" => state
                .execute(account.as_ref(), api::Call::OperatorWrite, a, params, ctx)
                .await
                .map(api::Execution::value),
            "appwrite_send_feedback" if state.http => state
                .feedback(account.as_ref().ok_or(NO_PROJECT)?, a, ctx)
                .await
                .map_err(OperatorError::reported),
            _ => Err(format!("Tool {name} not found").into()),
        }
    }
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        if self.1 {
            let mut info =
                Implementation::new("Appwrite Docs", self.0.info.server_info.version.clone());
            info.title = None;
            return ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
                .with_server_info(info)
                .with_instructions(self.0.docs_instructions.clone());
        }
        self.0.info.clone()
    }
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        ctx: Ctx,
    ) -> Result<InitializeResult, ErrorData> {
        let mut info = self.negotiate_initialize(&request)?;
        ctx.peer.set_peer_info(request);
        if info.protocol_version.as_str() < ProtocolVersion::V_2026_07_28.as_str() {
            info.capabilities.extensions = None;
        }
        Ok(info)
    }
    async fn discover(&self, ctx: Ctx) -> Result<DiscoverResult, ErrorData> {
        let mut info = self.get_info();
        // rmcp also accepts discovery probes carrying an older protocol version.
        if !modern(&ctx)
            && let Some(extensions) = &mut info.capabilities.extensions
        {
            extensions.remove(SKILLS_EXTENSION_ID);
        }
        Ok(DiscoverResult::from_server_info(
            self.supported_protocol_versions().into_owned(),
            info,
        ))
    }
    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        ctx: Ctx,
    ) -> Result<ListToolsResult, ErrorData> {
        let mut result = self.0.tools[apps(&ctx, self.0.http)].clone();
        if self.1 {
            result.tools.retain(|t| t.name == "appwrite_search_docs");
        }
        if modern(&ctx) {
            result.result_type = Some(ResultType::COMPLETE);
            result.meta = Some(self.server_meta());
        }
        Ok(result)
    }
    async fn call_tool(
        &self,
        p: CallToolRequestParams,
        ctx: Ctx,
    ) -> Result<CallToolResponse, ErrorData> {
        if self.1 && p.name != "appwrite_search_docs" {
            return Err(ErrorData::invalid_params(
                format!("Unknown tool: {}. Use appwrite_search_docs.", p.name),
                None,
            ));
        }
        let params = json!(p);
        let args = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));
        let timer = telemetry::Tool::start(&self.0, &ctx, &p.name, &args);
        let outcome = tokio::select! {
            _=ctx.ct.cancelled()=>return Err(ErrorData::internal_error("Cancelled",None)),
            r=self.dispatch(&p.name,&args,&params,&ctx)=>r,
        };
        let category = outcome.as_ref().err().map(OperatorError::category);
        let mut result =
            outcome.unwrap_or_else(|e| json!({"content":[text(String::from(e))],"isError":true}));
        if let Some(t) = timer {
            t.finish(&p.name, &args, &params, &result, category);
        }
        self.stamp(&ctx, &mut result);
        if result.get("inputRequests").is_some() {
            typed::<InputRequiredResult>(result).map(Into::into)
        } else {
            typed::<CallToolResult>(result).map(Into::into)
        }
    }
    async fn list_skills(
        &self,
        p: Option<PaginatedRequestParams>,
        ctx: Ctx,
    ) -> Result<ListSkillsResult, ErrorData> {
        let skills = self.skills(&ctx);
        if skills.is_empty() {
            return Err(ErrorData::method_not_found::<ListSkillsRequestMethod>());
        }
        if p.and_then(|p| p.cursor).is_some() {
            return Err(ErrorData::invalid_params("Unknown skills cursor", None));
        }
        let mut result =
            ListSkillsResult::with_all_items(skills.iter().map(|s| s.manifest.clone()).collect())
                .with_ttl_ms(skills::TTL_MS)
                .with_cache_scope(CacheScope::Private);
        result.meta = Some(self.server_meta());
        Ok(result)
    }
    async fn get_skill(
        &self,
        p: GetSkillRequestParams,
        ctx: Ctx,
    ) -> Result<GetSkillResult, ErrorData> {
        let skills = self.skills(&ctx);
        if skills.is_empty() {
            return Err(ErrorData::method_not_found::<GetSkillRequestMethod>());
        }
        let skill = skills
            .iter()
            .find(|s| s.manifest.uri == p.uri)
            .ok_or_else(|| ErrorData::invalid_params("Unknown skill URI", None))?;
        Ok(GetSkillResult::new(skill.manifest.clone())
            .with_ttl_ms(skills::TTL_MS)
            .with_cache_scope(CacheScope::Private)
            .with_meta(self.server_meta()))
    }
    async fn list_resources(
        &self,
        _: Option<PaginatedRequestParams>,
        ctx: Ctx,
    ) -> Result<ListResourcesResult, ErrorData> {
        if self.1 {
            return Err(ErrorData::method_not_found::<ListResourcesRequestMethod>());
        }
        let mut r = self.0.resources[apps(&ctx, self.0.http)].clone();
        for (uri, name, body) in self.0.store.lock().await.iter() {
            r.resources.push(typed(json!({"uri":uri,"name":format!("{name} result"),"description":"Stored Appwrite tool result. Read this resource to inspect the full output.","mimeType":"application/json","size":body.len()}))?);
        }
        if modern(&ctx) {
            r.result_type = Some(ResultType::COMPLETE);
            r.meta = Some(self.server_meta());
        }
        Ok(r)
    }
    async fn list_resource_templates(
        &self,
        _: Option<PaginatedRequestParams>,
        ctx: Ctx,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        if self.1 {
            return Err(ErrorData::method_not_found::<
                ListResourceTemplatesRequestMethod,
            >());
        }
        let mut r = json!(self.0.templates);
        self.stamp(&ctx, &mut r);
        typed(r)
    }
    async fn read_resource(
        &self,
        p: ReadResourceRequestParams,
        ctx: Ctx,
    ) -> Result<ReadResourceResponse, ErrorData> {
        if self.1 {
            return Err(ErrorData::method_not_found::<ReadResourceRequestMethod>());
        }
        let uri = p.uri.as_str();
        if let Some(skill) = self.skills(&ctx).iter().find(|s| s.manifest.uri == uri) {
            let file = ResourceContents::text(skill.markdown, uri).with_mime_type("text/markdown");
            let mut result = ReadResourceResult::new(vec![file])
                .with_ttl_ms(skills::TTL_MS)
                .with_cache_scope(CacheScope::Private);
            result.meta = Some(self.server_meta());
            return Ok(result.into());
        }
        let data = if uri == "ui://appwrite/view" || uri == self.0.view {
            json!({"uri":uri,"text":include_str!("mcp_server_appwrite/assets/view.html"),"mimeType":"text/html;profile=mcp-app","_meta":{"ui":{"csp":{},"prefersBorder":true}}})
        } else {
            let body = if uri == "appwrite://operator/catalog" {
                self.0.index.catalog.clone()
            } else if let Some(id) = uri.strip_prefix("appwrite://operator/results/") {
                self.0
                    .store
                    .lock()
                    .await
                    .iter()
                    .find(|x| x.0 == uri)
                    .map(|x| x.2.clone())
                    .ok_or_else(|| {
                        ErrorData::invalid_params(
                            format!("Stored result {id} was not found."),
                            None,
                        )
                    })?
            } else {
                return Err(ErrorData::invalid_params(
                    format!("Unknown resource URI: {uri}"),
                    None,
                ));
            };
            json!({"uri":uri,"text":body,"mimeType":"application/json"})
        };
        let mut v = json!({"contents":[data]});
        self.stamp(&ctx, &mut v);
        typed::<ReadResourceResult>(v).map(Into::into)
    }
}

#[derive(Parser)]
struct Args {
    #[arg(long,env="MCP_TRANSPORT",default_value="stdio",value_parser=["stdio","http"])]
    transport: String,
    #[arg(long, env = "HOST", default_value = "0.0.0.0")]
    host: String,
    #[arg(long, env = "PORT", default_value = "8000")]
    port: u16,
    #[arg(long, env = "MCP_CONSOLE_URL", default_value = "")]
    console_url: String,
    /// Serve the experimental TablesDB schema skill to compatible MCP clients.
    #[arg(long, env = "MCP_SKILLS")]
    skills: bool,
}
#[tokio::main(worker_threads = 4)]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    if env::var_os("PYTHON_DOTENV_DISABLED").is_none() {
        dotenvy::dotenv().ok();
    }
    let mut data: V = serde_json::from_str(include_str!("../generated/catalog.json"))?;
    data["info"]["version"] = json!(option_env!("PACKAGE_VERSION").unwrap_or("0.0.0+local"));
    let mut flags = Vec::new();
    let args = Args::parse_from(env::args().filter(|s| {
        if let Some(key) = s.strip_prefix("--")
            && data["legacy"]
                .as_array()
                .is_some_and(|keys| keys.iter().any(|k| k == key))
        {
            if !flags.contains(s) {
                flags.push(s.clone());
            }
            return false;
        }
        true
    }));
    let http = args.transport == "http";
    let account = Account::configured(http)?;
    let zero = !http && account.key.is_empty();
    let docs = docs::Docs::load()?;
    let notice =
        (!flags.is_empty()).then(|| string(&data["notice"]).replace("FLAGS", &flags.join(" ")));
    let mode = &mut data[args.transport.as_str()];
    let surface = &mut mode[format!(
        "{}{}surface",
        if zero { "zero" } else { "" },
        if docs.is_some() { "docs" } else { "" }
    )];
    let tools = surface["tools"].take();
    let mut instructions = string(&surface["instructions"]).to_owned();
    if let Some(m) = &notice {
        instructions = format!("{m}\n\n{instructions}");
    }
    let resources = mode["resources"].take();
    let templates = serde_json::from_value(json!({"resourceTemplates":mode["templates"].take()}))?;
    let mut capabilities: ServerCapabilities = serde_json::from_value(json!({
        "resources": {"subscribe": false, "listChanged": false},
        "tools": {"listChanged": false},
        "extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}
    }))?;
    let skills = if args.skills { skills::load()? } else { vec![] };
    if !skills.is_empty() {
        capabilities
            .extensions
            .get_or_insert_default()
            .insert(SKILLS_EXTENSION_ID.into(), Default::default());
    }
    let info = ServerConfig::new(capabilities)
        .with_server_info(serde_json::from_value(data["info"].take())?)
        .with_instructions(instructions);
    let state = State {
        index: Index::load(&mut data, &args.transport)?,
        info,
        tools: serde_json::from_value(json!([{"tools":tools[0]},{"tools":tools[1]}]))?,
        resources: serde_json::from_value(
            json!([{"resources":resources[0]},{"resources":resources[1]}]),
        )?,
        templates,
        skills,
        store: Mutex::default(),
        regions: Default::default(),
        sdk: Mutex::default(),
        http,
        client: reqwest::Client::builder()
            .redirect(reqwest::redirect::Policy::none())
            .timeout(std::time::Duration::from_secs(60))
            .build()?,
        account,
        zero: zero.then(Default::default),
        docs,
        secrets: serde_json::from_value(data["secrets"].take())?,
        view: string(&data["view"]).into(),
        notice,
        docs_instructions: string(&data["docs_instructions"]).into(),
    };
    drop(data);
    let server = Server(Arc::new(state), false);
    if http {
        let _sentry = telemetry::init_sentry(&server.0.info.server_info.version);
        auth::serve(server, args).await?;
    } else {
        if !zero {
            server.0.validate().await?;
        }
        server
            .serve(rmcp::transport::stdio())
            .await?
            .waiting()
            .await?;
    }
    Ok(())
}
