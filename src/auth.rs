//! Stateless Streamable HTTP. Only the authenticated router can attach Verified.
use super::*;
use axum::{
    Json, Router,
    body::Body,
    extract::{DefaultBodyLimit, Request, State as ExtensionState},
    http::{HeaderValue, StatusCode, Uri, header},
    middleware::{Next, from_fn_with_state},
    response::{IntoResponse, Redirect},
    routing::{get, post},
};
use jsonwebtoken::{Algorithm, DecodingKey, Validation, decode, decode_header, jwk::JwkSet};
use rmcp::transport::streamable_http_server::{
    StreamableHttpServerConfig, StreamableHttpService, session::local::LocalSessionManager,
};
use std::time::{Duration, Instant};

#[derive(Clone)]
pub struct Verified(pub String, pub V);
struct Provider {
    client: reqwest::Client,
    issuer: String,
    public: String,
    endpoint: String,
    console: String,
    deprecated: Mutex<std::collections::HashMap<String, (Instant, HashSet<String>)>>,
    metadata: Mutex<Option<(Instant, V)>>,
    keys: Mutex<Option<(Instant, String, JwkSet)>>,
}
impl Provider {
    async fn discovery(&self) -> Option<V> {
        let mut cache = self.metadata.lock().await;
        if let Some((t, v)) = &*cache
            && t.elapsed() < Duration::from_secs(300)
        {
            return Some(v.clone());
        }
        let url = format!("{}/.well-known/openid-configuration", self.issuer);
        let fresh = self
            .fetch::<V>(&url)
            .await
            .filter(|doc| self.regional(string(&doc["issuer"])) && doc["jwks_uri"].is_string());
        // An issuer outage must not reject every caller: keep serving the last
        // good document, and wait a full interval before asking again.
        let doc = fresh.or_else(|| cache.take().map(|(_, doc)| doc))?;
        *cache = Some((Instant::now(), doc.clone()));
        Some(doc)
    }
    /// Appwrite Cloud answers discovery with the issuer of the region that
    /// served it, so the host may be a subdomain of the configured endpoint's.
    fn regional(&self, issuer: &str) -> bool {
        let parse = |url: &str| reqwest::Url::parse(url).ok();
        parse(issuer)
            .zip(parse(&self.issuer))
            .is_some_and(|(a, b)| {
                let (host, base) = (a.host_str().unwrap_or(""), b.host_str().unwrap_or(""));
                a.scheme() == b.scheme()
                    && a.port() == b.port()
                    && a.path().trim_end_matches('/') == b.path()
                    && (host == base || host.ends_with(&format!(".{base}")))
            })
    }
    async fn fetch<T: DeserializeOwned>(&self, url: &str) -> Option<T> {
        self.client
            .get(url)
            .send()
            .await
            .ok()?
            .error_for_status()
            .ok()?
            .json()
            .await
            .ok()
    }
    async fn verify(&self, token: &str) -> Option<Verified> {
        let header = decode_header(token).ok()?;
        if header.alg != Algorithm::RS256 {
            return None;
        }
        let kid = header.kid?;
        let doc = self.discovery().await?;
        let url = doc["jwks_uri"].as_str()?;
        let mut keys = self.keys.lock().await;
        if keys.as_ref().is_none_or(|(t, u, keys)| {
            url != u
                || t.elapsed() > Duration::from_secs(300)
                || (t.elapsed() > Duration::from_secs(3) && keys.find(&kid).is_none())
        }) {
            let fresh = self.fetch::<JwkSet>(url).await;
            let set = fresh.or_else(|| keys.take().map(|(_, _, set)| set))?;
            *keys = Some((Instant::now(), url.into(), set));
        }
        let key = DecodingKey::from_jwk(keys.as_ref()?.2.find(&kid)?).ok()?;
        drop(keys);
        let mut validation = Validation::new(Algorithm::RS256);
        validation.leeway = 0;
        validation.validate_nbf = true;
        validation.set_required_spec_claims(&["exp", "aud", "iss"]);
        validation.set_issuer(&[string(&doc["issuer"])]);
        validation.set_audience(&[
            self.public.clone(),
            format!("{}/", self.public),
            format!("{}/mcp", self.public),
        ]);
        let claims = decode::<V>(token, &key, &validation).ok()?.claims;
        let now = chrono::Utc::now().timestamp();
        if claims["exp"].as_i64()? <= now || claims["iat"].as_i64().is_some_and(|t| t > now) {
            return None;
        }
        Some(Verified(token.into(), claims))
    }
    async fn deprecated(&self, kind: &str) -> Option<HashSet<String>> {
        let mut cache = self.deprecated.lock().await;
        if let Some((t, scopes)) = cache.get(kind)
            && t.elapsed() < Duration::from_secs(300)
        {
            return Some(scopes.clone());
        }
        let doc = self
            .fetch::<V>(&format!("{}/console/scopes/{kind}", self.endpoint))
            .await?;
        let ids = doc["scopes"]
            .as_array()?
            .iter()
            .filter(|s| s["deprecated"] == true)
            .filter_map(|s| s["$id"].as_str().map(str::to_owned))
            .collect::<HashSet<_>>();
        cache.insert(kind.into(), (Instant::now(), ids.clone()));
        Some(ids)
    }
    async fn authorize(&self, uri: Uri) -> Result<axum::response::Response, StatusCode> {
        if self.console.is_empty() {
            return Err(StatusCode::NOT_FOUND);
        }
        let err = StatusCode::BAD_GATEWAY;
        let metadata = self.discovery().await.ok_or(err)?;
        let mut url =
            reqwest::Url::parse(string(&metadata["authorization_endpoint"])).map_err(|_| err)?;
        url.set_query(uri.query());
        let reply = self.client.get(url.clone()).send().await.map_err(|_| err)?;
        let status = reply.status();
        if matches!(status.as_u16(), 301 | 302 | 303 | 307 | 308)
            && let Some(location) = reply.headers().get(header::LOCATION)
        {
            let mut value = location.to_str().map_err(|_| err)?.to_owned();
            let dest = url.join(&value).map_err(|_| err)?;
            if dest
                .path()
                .trim_end_matches('/')
                .ends_with("/oauth2/consent")
            {
                let mut target = reqwest::Url::parse(&format!("{}/oauth2/consent", self.console))
                    .map_err(|_| err)?;
                target.set_query(dest.query());
                value = target.into();
            }
            return Ok((StatusCode::SEE_OTHER, [(header::LOCATION, value)]).into_response());
        }
        let mime = reply
            .headers()
            .get(header::CONTENT_TYPE)
            .cloned()
            .unwrap_or_else(|| header::HeaderValue::from_static("text/plain"));
        Ok((
            status,
            [(header::CONTENT_TYPE, mime)],
            reply.bytes().await.map_err(|_| err)?,
        )
            .into_response())
    }
    async fn scopes(&self) -> Vec<String> {
        let Some(doc) = self.discovery().await else {
            return vec![];
        };
        let preferred = env::var("MCP_OAUTH_SCOPES").unwrap_or_default();
        let scopes = doc["scopes_supported"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(V::as_str)
            .filter(|s| {
                !s.is_empty() && s.bytes().all(|b| matches!(b,0x21|0x23..=0x5b|0x5d..=0x7e))
            })
            .map(String::from)
            .collect::<Vec<_>>();
        let subset = preferred
            .split_whitespace()
            .filter(|s| scopes.iter().any(|k| k == s))
            .map(String::from)
            .collect::<Vec<_>>();
        let advertised = if subset.is_empty() { scopes } else { subset };
        let mut filtered = advertised.clone();
        for kind in ["project", "organization"] {
            let prefix = format!("{kind}:");
            if advertised
                .iter()
                .any(|k| k.strip_prefix(&prefix).is_some_and(|id| id != "all"))
            {
                let Some(ids) = self.deprecated(kind).await else {
                    return advertised;
                };
                filtered.retain(|k| {
                    k.strip_prefix(&prefix)
                        .is_none_or(|id| id == "all" || !ids.contains(id))
                });
            }
        }
        filtered
    }
}
async fn require(
    ExtensionState(provider): ExtensionState<Arc<Provider>>,
    mut req: Request,
    next: Next,
) -> axum::response::Response {
    let token = req
        .headers()
        .get(header::AUTHORIZATION)
        .and_then(|h| h.to_str().ok())
        .and_then(|s| s.split_once(' '))
        .filter(|(k, _)| k.eq_ignore_ascii_case("bearer"))
        .map(|(_, v)| v);
    if let Some(t) = token
        && let Some(identity) = provider.verify(t).await
    {
        req.extensions_mut().insert(identity);
        return next.run(req).await;
    }
    if token.is_some() {
        telemetry::rejected();
    }
    let suffix = if req.uri().path() == "/mcp" {
        "/mcp"
    } else {
        ""
    };
    let mut challenge = format!(
        "Bearer error=\"invalid_token\", error_description=\"Authentication required\", resource_metadata=\"{}/.well-known/oauth-protected-resource{suffix}\"",
        provider.public
    );
    let scopes = provider.scopes().await;
    if !scopes.is_empty() {
        challenge.push_str(&format!(", scope=\"{}\"", scopes.join(" ")))
    }
    (
        StatusCode::UNAUTHORIZED,
        [(header::WWW_AUTHENTICATE, challenge)],
        Json(json!({"error":"invalid_token","error_description":"Authentication required"})),
    )
        .into_response()
}
// A reply sent before the request body was read, such as the 401 challenge or a
// 404, makes hyper drop the connection without saying so. The gateway pools its
// connections, so another caller's request then fails on the dead one. Read the
// rest of the body first, and say so when the connection will close anyway.
async fn settle(req: Request, next: Next) -> axum::response::Response {
    use futures_util::{StreamExt, stream};
    let (parts, body) = req.into_parts();
    let rest = Arc::new(Mutex::new(body.into_data_stream()));
    let body = Body::from_stream(stream::unfold(rest.clone(), |rest| async move {
        let chunk = rest.lock().await.next().await;
        chunk.map(|chunk| (chunk, rest))
    }));
    let mut response = next.run(Request::from_parts(parts, body)).await;
    let drain = async {
        let mut rest = rest.lock().await;
        let mut size = 0;
        while let Some(Ok(chunk)) = rest.next().await {
            size += chunk.len();
            if size > telemetry::REQUEST_LIMIT {
                return false;
            }
        }
        true
    };
    if !matches!(
        tokio::time::timeout(Duration::from_secs(5), drain).await,
        Ok(true)
    ) {
        response
            .headers_mut()
            .insert(header::CONNECTION, HeaderValue::from_static("close"));
    }
    response
}
// Browser MCP clients preflight every request and must be able to read the
// 401 challenge, so answer OPTIONS before authentication.
async fn cors(req: Request, next: Next) -> axum::response::Response {
    let mut response = if req.method() == axum::http::Method::OPTIONS {
        StatusCode::NO_CONTENT.into_response()
    } else {
        next.run(req).await
    };
    for (name, value) in [
        (header::ACCESS_CONTROL_ALLOW_ORIGIN, "*"),
        (
            header::ACCESS_CONTROL_ALLOW_METHODS,
            "GET, POST, DELETE, OPTIONS",
        ),
        (
            header::ACCESS_CONTROL_ALLOW_HEADERS,
            "Authorization, Content-Type, Mcp-Session-Id, Mcp-Protocol-Version, Mcp-Method, Mcp-Name",
        ),
        (
            header::ACCESS_CONTROL_EXPOSE_HEADERS,
            "Mcp-Session-Id, WWW-Authenticate, Link",
        ),
    ] {
        response
            .headers_mut()
            .insert(name, header::HeaderValue::from_static(value));
    }
    response
}
// Kubernetes stops a pod with SIGTERM, which a process running as PID 1
// ignores unless it installs a handler.
async fn shutdown() {
    let interrupt = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    if let Ok(mut terminate) =
        tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
    {
        tokio::select! {
            _ = interrupt => {}
            _ = terminate.recv() => {}
        }
        return;
    }
    interrupt.await;
}
pub async fn serve(server: Server, args: Args) -> Result<(), Box<dyn std::error::Error>> {
    telemetry::init(server.0.info.server_info.version.clone()).await;
    let public = env::var("MCP_PUBLIC_URL")
        .unwrap_or_else(|_| "http://localhost:8000".into())
        .trim_end_matches('/')
        .to_owned();
    let host = reqwest::Url::parse(&public)?
        .host_str()
        .ok_or("Missing public hostname")?
        .to_owned();
    let provider = Arc::new(Provider {
        client: reqwest::Client::builder()
            .timeout(Duration::from_secs(10))
            .redirect(reqwest::redirect::Policy::none())
            .build()?,
        issuer: format!(
            "{}/oauth2/{}",
            server.0.account.endpoint,
            api::segment(&server.0.account.project)?
        ),
        public: public.clone(),
        console: args.console_url.trim().trim_end_matches('/').into(),
        endpoint: server.0.account.endpoint.clone(),
        deprecated: Mutex::default(),
        metadata: Mutex::default(),
        keys: Mutex::default(),
    });
    let config = StreamableHttpServerConfig::default()
        .with_legacy_session_mode(false)
        .with_json_response(true)
        .with_allowed_hosts([host, "localhost".into(), "127.0.0.1".into(), "[::1]".into()]);
    let service = |app: Server| {
        StreamableHttpService::new(
            move || Ok(app.clone()),
            Arc::new(LocalSessionManager::default()),
            config.clone(),
        )
    };
    let router = Router::new()
        .route_service("/", service(server.clone()))
        .route_service("/mcp", service(server.clone()));
    let (router, ingress) = events::install(router, server.clone(), public.clone())?;
    let mut router = router
        .route_layer(axum::middleware::from_fn(telemetry::message))
        .route_layer(from_fn_with_state(provider.clone(), require))
        .merge(ingress);
    if server.0.docs.is_some() {
        let state = server.0.clone();
        router = router
            .route_service("/docs/mcp", service(Server(state.clone(), true)))
            .route(
                "/docs/search",
                post(move |Json(a): Json<V>| async move {
                    match state
                        .docs
                        .as_ref()
                        .unwrap()
                        .find(&json!({"query":a["query"],"limit":5}))
                        .await
                    {
                        Ok(v) => (StatusCode::OK, Json(json!({"results":v["results"]}))),
                        Err(e) => (
                            if e.starts_with("query") {
                                StatusCode::BAD_REQUEST
                            } else {
                                StatusCode::BAD_GATEWAY
                            },
                            Json(json!({"error":e})),
                        ),
                    }
                })
                .layer(DefaultBodyLimit::max(16384)),
            );
    }
    let authorize = provider.clone();
    let router = router.route(
        "/oauth2/authorize",
        get(move |uri: Uri| async move { authorize.authorize(uri).await }),
    );
    let p = provider.clone();
    let metadata = get(move |uri: Uri| async move {
        let suffix = if uri.path().ends_with("/mcp") {
            "/mcp"
        } else {
            "/"
        };
        let issuer = match p.discovery().await {
            Some(doc) if p.console.is_empty() => string(&doc["issuer"]).to_owned(),
            Some(_) => p.public.clone(),
            None => return Err(StatusCode::BAD_GATEWAY),
        };
        Ok(Json(
            json!({"resource":format!("{}{suffix}",p.public),"authorization_servers":[issuer],"scopes_supported":p.scopes().await,"bearer_methods_supported":["header"]}),
        ))
    });
    let discovery = get(move || async move {
        provider
            .discovery()
            .await
            .map(|mut doc| {
                if !provider.console.is_empty() {
                    doc["issuer"] = json!(provider.public);
                    doc["authorization_endpoint"] =
                        json!(format!("{}/oauth2/authorize", provider.public));
                }
                Json(doc)
            })
            .ok_or(StatusCode::BAD_GATEWAY)
    });
    let info = server.0.info.server_info.clone();
    let card = json!({"$schema":"https://static.modelcontextprotocol.io/schemas/v1/server-card.schema.json","name":"io.github.appwrite/mcp","title":"Appwrite","description":"Build and deploy backends: auth, Postgres/MySQL/vector databases, storage, functions, hosting, CDN","version":info.version,"websiteUrl":info.website_url,"repository":{"url":info.website_url,"source":"github"},"icons":[{"src":format!("{public}/favicon.svg"),"mimeType":"image/svg+xml","sizes":["any"]}],"remotes":[{"type":"streamable-http","url":format!("{public}/"),"supportedProtocolVersions":ProtocolVersion::KNOWN_VERSIONS}]});
    let card = get(move || async move { Json(card) });
    let app = router
        .route(
            "/healthz",
            get(move || async move { format!("appwrite-mcp {} ok", info.version) }),
        )
        .route("/.well-known/oauth-protected-resource", metadata.clone())
        .route("/.well-known/oauth-protected-resource/mcp", metadata)
        .route("/.well-known/oauth-authorization-server", discovery.clone())
        .route("/.well-known/openid-configuration", discovery)
        .route("/server-card", card.clone())
        .route("/.well-known/mcp/server-card.json", card)
        .route(
            "/favicon.ico",
            get(|| async { Redirect::temporary("/favicon.svg") }),
        )
        .route(
            "/favicon.svg",
            get(|| async {
                (
                    [(header::CONTENT_TYPE, "image/svg+xml")],
                    include_str!("mcp_server_appwrite/assets/favicon.svg"),
                )
            }),
        )
        .route(
            "/.well-known/openai-apps-challenge",
            get(|| async { "Fv03Eal-vV7p7oIpvL3y2bRKrxVBJrSmscrDOdsVRuk" }),
        )
        .layer(axum::middleware::from_fn(cors))
        .layer(axum::middleware::from_fn(settle));
    let listener = tokio::net::TcpListener::bind((args.host.as_str(), args.port)).await?;
    eprintln!("Appwrite MCP ready on {}", listener.local_addr()?);
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown())
        .await?;
    Ok(())
}
