//! rmcp owns stdio and negotiation. Schedule existing SDK handlers on the
//! original asyncio loop so mutable Zero and resource state stay in one place.
use pyo3::{exceptions::PyRuntimeError, prelude::*};
use rmcp::{
    ErrorData, ServerHandler, ServiceExt,
    model::*,
    service::{RequestContext, RoleServer},
    transport::stdio,
};
use serde::{Serialize, de::DeserializeOwned};
use serde_json::{Value, json};
use tokio::sync::oneshot;

struct Appwrite {
    info: ServerConfig,
    tools: [ListToolsResult; 2],
    dispatch: Py<PyAny>,
}

#[pyclass]
struct Reply(Option<oneshot::Sender<String>>);
#[pymethods]
impl Reply {
    fn __call__(&mut self, data: String) {
        if let Some(tx) = self.0.take() {
            let _ = tx.send(data);
        }
    }
}

struct Pending(Py<PyAny>);
impl Drop for Pending {
    fn drop(&mut self) {
        // A dropped request (including cancellation) must cancel its callback.
        Python::attach(|py| {
            let _ = self.0.call_method0(py, "cancel");
        });
    }
}
fn internal() -> ErrorData {
    ErrorData::internal_error("Appwrite handler failed", None)
}
fn decode<T: DeserializeOwned>(v: Value) -> Result<T, ErrorData> {
    serde_json::from_value(v).map_err(|_| internal())
}

const SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

fn modern(ctx: &RequestContext<RoleServer>) -> bool {
    ctx.protocol_version()
        .is_some_and(|version| version.as_str() >= ProtocolVersion::V_2026_07_28.as_str())
}

impl Appwrite {
    async fn invoke<T: DeserializeOwned>(
        &self,
        method: &'static str,
        params: impl Serialize,
        ctx: RequestContext<RoleServer>,
    ) -> Result<T, ErrorData> {
        let request = json!({
            "params":params,"meta":ctx.meta,"id":ctx.id,
            "version":ctx.protocol_version(),
            "client":ctx.peer.peer_info().as_deref(),
        });
        let (tx, rx) = oneshot::channel();
        let pending = Pending(
            Python::attach(|py| {
                self.dispatch
                    .call1(py, (method, request.to_string(), Reply(Some(tx))))
            })
            .map_err(|_| internal())?,
        );
        let response = tokio::select! {
            result=rx=>result.map_err(|_|internal())?,
            _=ctx.ct.cancelled()=>return Err(ErrorData::internal_error("Cancelled",None)),
        };
        drop(pending);
        let mut envelope: Value = serde_json::from_str(&response).map_err(|_| internal())?;
        if let Some(error) = envelope.get_mut("error") {
            return Err(decode(error.take())?);
        }
        let mut result = envelope["result"].take();
        if modern(&ctx) && result["_meta"][SERVER_INFO].is_null() {
            result["_meta"][SERVER_INFO] = json!(self.info.server_info);
        }
        decode(result)
    }
}
impl ServerHandler for Appwrite {
    fn get_info(&self) -> ServerConfig {
        self.info.clone()
    }
    async fn initialize(
        &self,
        request: InitializeRequestParams,
        ctx: RequestContext<RoleServer>,
    ) -> Result<InitializeResult, ErrorData> {
        let mut info = self.negotiate_initialize(&request)?;
        ctx.peer.set_peer_info(request);
        // Legacy Python SDK wire models omit SEP-2133 from InitializeResult.
        if info.protocol_version.as_str() < ProtocolVersion::V_2026_07_28.as_str() {
            info.capabilities.extensions = None;
        }
        Ok(info)
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        ctx: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let apps = ctx.client_capabilities().is_none_or(|caps| {
            caps.extensions
                .as_ref()
                .and_then(|ext| ext.get("io.modelcontextprotocol/ui"))
                .is_some_and(|settings| {
                    settings
                        .get("mimeTypes")
                        .and_then(Value::as_array)
                        .is_none_or(|types| types.iter().any(|t| t == "text/html;profile=mcp-app"))
                })
        });
        let mut result = self.tools[usize::from(apps)].clone();
        if modern(&ctx) {
            result
                .meta
                .get_or_insert_with(Default::default)
                .insert(SERVER_INFO.into(), json!(self.info.server_info));
        }
        Ok(result)
    }
    async fn list_resources(
        &self,
        p: Option<PaginatedRequestParams>,
        c: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        self.invoke("resources/list", p, c).await
    }
    async fn list_resource_templates(
        &self,
        p: Option<PaginatedRequestParams>,
        c: RequestContext<RoleServer>,
    ) -> Result<ListResourceTemplatesResult, ErrorData> {
        self.invoke("resources/templates/list", p, c).await
    }
    async fn read_resource(
        &self,
        p: ReadResourceRequestParams,
        c: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        self.invoke::<ReadResourceResult>("resources/read", p, c)
            .await
            .map(Into::into)
    }
    async fn call_tool(
        &self,
        p: CallToolRequestParams,
        c: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let result: Value = self.invoke("tools/call", p, c).await?;
        if result.get("inputRequests").is_some() {
            decode::<InputRequiredResult>(result).map(Into::into)
        } else {
            decode::<CallToolResult>(result).map(Into::into)
        }
    }
}

#[pyfunction]
pub fn serve_stdio(
    py: Python<'_>,
    config: &str,
    schemas: &str,
    dispatch: Py<PyAny>,
) -> PyResult<()> {
    let info = serde_json::from_str(config).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
    let tools =
        serde_json::from_str(schemas).map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
    py.detach(move || {
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()?
            .block_on(async {
                let service = Appwrite {
                    info,
                    tools,
                    dispatch,
                }
                .serve(stdio())
                .await
                .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
                service
                    .waiting()
                    .await
                    .map_err(|e| PyRuntimeError::new_err(e.to_string()))?;
                Ok(())
            })
    })
}
