mod events;
mod fixture;

use super::*;
use fixture::Fixture;
use reqwest::{Client, RequestBuilder, Response};
use std::net::TcpListener;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    process::Child,
    time::{Duration, sleep, timeout},
};

fn port() -> u16 {
    TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port()
}

struct Hosted {
    fixture: Fixture,
    http: Client,
    url: String,
    token: String,
    child: Child,
}

impl Hosted {
    async fn start(redis: Option<&str>) -> Self {
        Self::start_with_docs(redis, true).await
    }

    async fn start_with_docs(redis: Option<&str>, docs: bool) -> Self {
        Self::start_with_options(redis, docs, false).await
    }

    async fn start_with_options(redis: Option<&str>, docs: bool, regional: bool) -> Self {
        let fixture = Fixture::new(regional).await;
        let port = port();
        let base = format!("http://127.0.0.1:{port}");
        let url = format!("{base}/");
        let token = fixture.token("a", &url, 120);
        let mut cmd = server(&fixture.endpoint);
        if regional {
            // Route regional hosts to wiremock even on systems without wildcard localhost DNS.
            cmd.env("http_proxy", fixture.endpoint.strip_suffix("/v1").unwrap());
        }
        cmd.args(["--transport", "http"])
            .env("HOST", "127.0.0.1")
            .env("PORT", port.to_string())
            .env("MCP_PUBLIC_URL", &base)
            .env("OPENAI_BASE_URL", &fixture.endpoint)
            .env("DOCS_SEARCH_MIN_SCORE", "-1")
            .env(
                "OTEL_EXPORTER_OTLP_ENDPOINT",
                fixture.endpoint.strip_suffix("/v1").unwrap(),
            )
            .env("OTEL_METRIC_EXPORT_INTERVAL", "250");
        let receiver = fixture
            .endpoint
            .strip_suffix("/v1")
            .unwrap()
            .strip_prefix("http://")
            .unwrap();
        cmd.env("SENTRY_DSN", format!("http://fixture@{receiver}/1"))
            .env("SENTRY_ENVIRONMENT", "test");
        if docs {
            cmd.env("OPENAI_API_KEY", "fixture");
        }
        if let Some(redis) = redis {
            events::configure(&mut cmd, redis);
        }
        let mut child = cmd.spawn().unwrap();
        let http = Client::builder()
            .no_proxy()
            .timeout(Duration::from_secs(15))
            .build()
            .unwrap();
        timeout(Duration::from_secs(30), async {
            loop {
                assert!(child.try_wait().unwrap().is_none(), "hosted process exited");
                if http
                    .get(format!("{base}/healthz"))
                    .send()
                    .await
                    .is_ok_and(|r| r.status().is_success())
                {
                    break;
                }
                sleep(Duration::from_millis(100)).await;
            }
        })
        .await
        .expect("hosted server startup");
        Self {
            fixture,
            http,
            url,
            token,
            child,
        }
    }

    async fn stop(&mut self) {
        // Allow the instrumented child to flush its LLVM profile before it exits.
        #[cfg(unix)]
        {
            let status = Command::new("kill")
                .args(["-TERM", &self.child.id().unwrap().to_string()])
                .status()
                .await
                .unwrap();
            assert!(status.success());
            let exit = timeout(Duration::from_secs(10), self.child.wait())
                .await
                .expect("hosted server shutdown")
                .unwrap();
            assert!(exit.success());
        }
        #[cfg(not(unix))]
        self.child.kill().await.unwrap();
    }

    fn post(&self, path: &str, token: &str, method: &str) -> RequestBuilder {
        let req = self
            .http
            .post(format!("{}{path}", self.url))
            .header("accept", "application/json, text/event-stream")
            .header("mcp-method", method)
            .header("mcp-protocol-version", VERSION);
        if token.is_empty() {
            req
        } else {
            req.bearer_auth(token)
        }
    }

    async fn rpc(&self, path: &str, token: &str, method: &str, mut params: V) -> Response {
        let mut req = self.post(path, token, method);
        let name_key = if method == "resources/read" {
            "uri"
        } else {
            "name"
        };
        if let Some(name) = params[name_key].as_str() {
            req = req.header("mcp-name", name);
        }
        let caps = if params["name"] == "appwrite_show" {
            json!({"extensions":{"io.modelcontextprotocol/ui":{}}})
        } else {
            json!({})
        };
        params["_meta"] = request_meta(caps);
        req.json(&json!({"id":1,"jsonrpc":"2.0","method":method,"params":params}))
            .send()
            .await
            .unwrap()
    }

    async fn check_discovery(&self, docs: bool) -> V {
        let discovery = result(
            self.rpc("", &self.token, "server/discover", json!({}))
                .await,
        )
        .await;
        let tools = result(self.rpc("mcp", &self.token, "tools/list", json!({})).await).await;
        let instructions = discovery["instructions"].as_str().unwrap();
        check_instructions(instructions, &tools, docs);
        for field in ["project_id", "organization_id", "environment_id"] {
            assert!(instructions.contains(field), "missing {field}");
        }
        discovery
    }

    async fn call(&self, token: &str, name: &str, args: V) -> V {
        result(
            self.rpc(
                "",
                token,
                "tools/call",
                json!({"name":name,"arguments":args}),
            )
            .await,
        )
        .await
    }

    async fn show(&self, mut args: V) -> V {
        args["project_id"] = json!("a");
        args["environment_id"] = json!("qa-a");
        self.call(&self.token, "appwrite_show", args).await["structuredContent"].clone()
    }
}

async fn result(response: Response) -> V {
    assert_eq!(response.status(), 200);
    let msg: V = response.json().await.unwrap();
    assert_eq!(msg["id"], 1);
    assert!(msg["result"].is_object(), "{msg}");
    assert_ne!(msg["result"]["isError"], true, "{msg}");
    msg["result"].clone()
}

#[tokio::test]
async fn oauth_docs_and_concurrent_project_isolation() {
    let mut host = Hosted::start(None).await;
    check_oauth(&host).await;
    host.stop().await;
}

async fn check_oauth(host: &Hosted) {
    let nbf = |value: V| {
        let mut claims = host.fixture.claims("a", &host.url, 120);
        claims["nbf"] = value;
        host.fixture.sign(&claims)
    };
    let now = chrono::Utc::now().timestamp();
    let valid = nbf(json!(now - 60));
    assert_eq!(
        host.rpc("", &valid, "tools/list", json!({})).await.status(),
        200
    );
    for bearer in [
        String::new(),
        host.fixture.token("a", "different", 120),
        host.fixture.token("a", &host.url, -120),
        nbf(json!(now + 3600)),
        // jsonwebtoken before 10.3 skipped a not-before claim of the wrong type.
        nbf(json!((now + 3600).to_string())),
    ] {
        assert_eq!(
            host.rpc("", &bearer, "tools/list", json!({}))
                .await
                .status(),
            401
        );
    }
    let metadata: V = host
        .http
        .get(format!("{}.well-known/oauth-protected-resource", host.url))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        metadata["authorization_servers"],
        json!([host.fixture.issuer])
    );
    assert_eq!(metadata["scopes_supported"], json!(["project:users.read"]));
    // A browser preflights without credentials and must be able to read the challenge.
    let preflight = host
        .http
        .request(reqwest::Method::OPTIONS, &host.url)
        .header("origin", "https://client.example")
        .header("access-control-request-method", "POST")
        .send()
        .await
        .unwrap();
    assert_eq!(preflight.status(), 204);
    assert_eq!(preflight.headers()["access-control-allow-origin"], "*");
    assert!(
        preflight.headers()["access-control-allow-headers"]
            .to_str()
            .unwrap()
            .contains("Mcp-Method")
    );
    let challenge = host.rpc("", "", "tools/list", json!({})).await;
    assert_eq!(challenge.headers()["access-control-allow-origin"], "*");
    assert!(
        challenge.headers()["access-control-expose-headers"]
            .to_str()
            .unwrap()
            .contains("WWW-Authenticate")
    );
    // The gateway reuses a connection for the next caller, so a challenge sent
    // before the body arrived must not cost the connection.
    let address = host.url.trim_start_matches("http://").trim_end_matches('/');
    let mut pooled = tokio::net::TcpStream::connect(address).await.unwrap();
    for _ in 0..2 {
        let head = format!("POST / HTTP/1.1\r\nHost: {address}\r\nContent-Length: 2\r\n\r\n");
        pooled.write_all(head.as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        pooled.write_all(b"{}").await.unwrap();
        // One read may return part of a reply: take the whole of it, so the
        // next round starts on its own.
        let mut reply = Vec::new();
        let length = loop {
            let mut chunk = [0; 4096];
            let size = pooled.read(&mut chunk).await.unwrap();
            assert_ne!(size, 0, "connection closed");
            reply.extend_from_slice(&chunk[..size]);
            let text = String::from_utf8_lossy(&reply).to_lowercase();
            if let Some((head, body)) = text.split_once("\r\n\r\n") {
                let length = head.split_once("content-length: ").unwrap().1;
                let length: usize = length.split("\r\n").next().unwrap().parse().unwrap();
                if body.len() >= length {
                    break body.len() - length;
                }
            }
        };
        assert_eq!(length, 0);
        assert!(reply.starts_with(b"HTTP/1.1 401"));
    }
    // An older client names the method only in the body.
    let legacy = host
        .http
        .post(&host.url)
        .bearer_auth(&host.token)
        .header("accept", "application/json, text/event-stream")
        .header("origin", "https://client.example")
        .json(
            &json!({"id":1,"jsonrpc":"2.0","method":"initialize","params":{
            "protocolVersion":"2025-06-18","capabilities":{},
            "clientInfo":{"name":"fixture","version":"1"}}}),
        )
        .send()
        .await
        .unwrap();
    assert_eq!(legacy.status(), 200);
    assert_eq!(legacy.headers()["access-control-allow-origin"], "*");
    let initialized = result(legacy).await;
    assert!(initialized["capabilities"]["extensions"][SKILLS].is_null());
    // It cannot say what it renders on a later request, so the views are offered.
    let listed = host
        .http
        .post(&host.url)
        .bearer_auth(&host.token)
        .header("accept", "application/json, text/event-stream")
        .header("mcp-protocol-version", "2025-06-18")
        .json(&json!({"id":1,"jsonrpc":"2.0","method":"tools/list","params":{}}))
        .send()
        .await
        .unwrap();
    let listed = result(listed).await.to_string();
    assert!(listed.contains("appwrite_show"), "{listed}");
    let unknown = json!({"name":"appwrite_call_tool","arguments":{"tool_name":"storage_teleport"}});
    let reply: V = host
        .rpc("", &host.token, "tools/call", unknown)
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(reply["result"]["isError"], true, "{reply}");
    let typo = json!({"name":"appwrite_call_tool","arguments":{"tool_name":"storage_list_bucket"}});
    let reply: V = host
        .rpc("", &host.token, "tools/call", typo)
        .await
        .json()
        .await
        .unwrap();
    let hint = text(&reply["result"]);
    assert!(
        hint.contains("Closest matches: storage_list_buckets"),
        "{hint}"
    );
    let missing = "appwrite://operator/results/none";
    let reply: V = host
        .rpc("", &host.token, "resources/read", json!({"uri":missing}))
        .await
        .json()
        .await
        .unwrap();
    assert_eq!(reply["error"]["code"], -32602, "{reply}");
    let discovery = host.check_discovery(true).await;
    assert_eq!(initialized["instructions"], discovery["instructions"]);
    check_hosted_skill(host, &discovery).await;
    let docs = result(host.rpc("docs/mcp", "", "tools/list", json!({})).await).await;
    assert_eq!(docs["tools"].as_array().unwrap().len(), 1);
    assert_eq!(docs["tools"][0]["name"], "appwrite_search_docs");
    let public = result(host.rpc("docs/mcp", "", "server/discover", json!({})).await).await;
    assert!(public["capabilities"]["extensions"][SKILLS].is_null());
    for (method, params) in [
        ("skills/list", json!({})),
        ("skills/get", json!({"uri":SKILL_URI})),
        ("resources/read", json!({"uri":SKILL_URI})),
    ] {
        assert_eq!(host.rpc("", "", method, params.clone()).await.status(), 401);
        let reply: V = host
            .rpc("docs/mcp", "", method, params)
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(reply["error"]["code"], -32601, "{reply}");
    }
    let guidance = public["instructions"].as_str().unwrap();
    assert!(guidance.contains("appwrite_search_docs"));
    assert!(!guidance.contains("appwrite_call"));

    let account = host
        .call(
            &host.token,
            "appwrite_call_tool",
            json!({"tool_name":"account_get"}),
        )
        .await;
    let account = text(&account);
    assert!(
        account.contains("card") && account.contains("[redacted]"),
        "{account}"
    );
    assert!(!account.contains("fixture-only"), "{account}");

    let other = host.fixture.token("b", &host.url, 120);
    futures_util::future::join_all((0..16).map(|i| {
        let (id, token) = if i % 2 == 0 {
            ("a", &host.token)
        } else {
            ("b", &other)
        };
        host.call(
            token,
            "appwrite_call_tool",
            json!({"tool_name":"storage_list_buckets",
            "project_id":id,"environment_id":format!("qa-{id}")}),
        )
    }))
    .await;
    let requests = host.fixture.requests().await;
    let mut counts = [0; 2];
    for r in requests
        .iter()
        .filter(|r| r.url.path() == "/v1/storage/buckets")
    {
        let id = r.headers["x-appwrite-project"].to_str().unwrap();
        let (index, token) = match id {
            "a" => (0, &host.token),
            "b" => (1, &other),
            _ => panic!("unexpected project"),
        };
        counts[index] += 1;
        assert!(r.headers["authorization"] == format!("Bearer {token}"));
        assert_eq!(r.headers["x-appwrite-environment"], format!("qa-{id}"));
        assert_eq!(r.headers["x-appwrite-mode"], "admin");
        assert!(!r.headers.contains_key("x-appwrite-key"));
    }
    assert_eq!(counts, [8, 8]);
    check_skill_metrics(host).await;
    host.fixture
        .check_metrics(
            &[
                "mcp.tool.duration",
                "mcp.messages.received",
                "mcp.tool.calls",
                "client_id",
                "tool_name",
                "initialize",
                "mcp.tool.hallucination",
                "input_validation",
                "mcp.jsonrpc.errors",
                "mcp.active_sessions",
                "mcp.protocol.version.count",
                "InvalidParams",
            ],
            &host.token,
        )
        .await;
    // Keep raw client names, resource URIs and invented names out of all exports.
    for r in host.fixture.requests().await {
        if r.url.path() == "/v1/metrics" {
            for value in [
                "storage_teleport",
                "unregistered-skill",
                "private-profile",
                "private-agent",
                "skill://",
            ] {
                assert!(
                    !r.body.windows(value.len()).any(|w| w == value.as_bytes()),
                    "unexpected {value} in OTLP"
                );
            }
        }
    }
}

async fn check_hosted_skill(host: &Hosted, discovery: &V) {
    check_skills(discovery, async |method, params| {
        let path = if method == "skills/list" { "" } else { "mcp" };
        result(host.rpc(path, &host.token, method, params).await).await
    })
    .await;
    for (method, params) in [
        ("skills/list", json!({"cursor":"unknown"})),
        (
            "skills/get",
            json!({"uri":"skill://unregistered-skill/SKILL.md"}),
        ),
        (
            "resources/read",
            json!({"uri":"skill://tablesdb-schema/other.md"}),
        ),
    ] {
        let reply: V = host
            .rpc("", &host.token, method, params)
            .await
            .json()
            .await
            .unwrap();
        assert_eq!(reply["error"]["code"], -32602, "{reply}");
    }
}

async fn check_skill_metrics(host: &Hosted) {
    // A repeat read counts again, even without another manifest request.
    let read = json!({"uri":SKILL_URI});
    result(host.rpc("mcp", &host.token, "resources/read", read).await).await;

    // The SDK name is generic, but the HTTP client is recognizable.
    let agent = "Claude-User/1.0 private-agent";
    let response = host
        .post("mcp", &host.token, "skills/list")
        .header("user-agent", agent)
        .json(&json!({
            "id": 1, "jsonrpc": "2.0", "method": "skills/list",
            "params": {"_meta": request_meta(json!({}))}
        }))
        .send()
        .await
        .unwrap();
    result(response).await;

    // A recognized MCP name takes priority over that same HTTP client.
    let mut meta = request_meta(json!({}));
    meta["io.modelcontextprotocol/clientInfo"]["name"] = json!("claude-code/private-profile");
    let response = host
        .post("mcp", &host.token, "resources/read")
        .header("user-agent", agent)
        .header("mcp-name", SKILL_URI)
        .json(&json!({
            "id": 1, "jsonrpc": "2.0", "method": "resources/read",
            "params": {"uri": SKILL_URI, "_meta": meta}
        }))
        .send()
        .await
        .unwrap();
    result(response).await;

    host.fixture
        .check_metrics(&["mcp.skills.served", "claude-code"], &host.token)
        .await;
    let messages = host.fixture.counter("mcp.messages.received").await;
    for method in ["skills/list", "skills/get"] {
        for (outcome, count) in [("success", 2), ("error", 1)] {
            let total = messages
                .iter()
                .filter(|(labels, _)| labels["msg_type"] == method && labels["outcome"] == outcome)
                .map(|(_, n)| n)
                .sum::<i64>();
            assert_eq!(total, count, "{method} {outcome}");
        }
    }

    let points = host.fixture.counter("mcp.skills.served").await;
    // Only successful responses contribute. Listing two skills counts once.
    let expected = [
        (json!({"client_id":"other","operation":"list"}), 1),
        (json!({"client_id":"claude-ai","operation":"list"}), 1),
        (
            json!({"client_id":"other","operation":"get","skill_name":"tablesdb-schema"}),
            1,
        ),
        (
            json!({"client_id":"other","operation":"get","skill_name":"create-site"}),
            1,
        ),
        (
            json!({"client_id":"other","operation":"read","skill_name":"tablesdb-schema"}),
            2,
        ),
        (
            json!({"client_id":"other","operation":"read","skill_name":"create-site"}),
            1,
        ),
        (
            json!({"client_id":"claude-code","operation":"read","skill_name":"tablesdb-schema"}),
            1,
        ),
    ];
    assert_eq!(points.len(), expected.len(), "{points:?}");
    for point in expected {
        assert!(points.contains(&point), "missing {point:?} in {points:?}");
    }
}

async fn context_and_views(host: &Hosted) {
    let args = json!({
        "project_id": "a", "environment_id": "qa-a",
        "service_detail": "samples", "sample_limit": 25
    });
    let context = host.call(&host.token, "appwrite_get_context", args).await;
    let data: V = serde_json::from_str(text(&context)).unwrap();
    let project = &data["projects"][0];
    assert_eq!(project["name"], "QA only");
    assert_eq!(project["environmentId"], "qa-a");
    assert_eq!(project["environments"][0]["$id"], "qa-a");
    assert_eq!(
        project["services"]["teams"]["items"]
            .as_array()
            .unwrap()
            .len(),
        25
    );

    check_site_creation(host).await;
    check_panels(host).await;
    check_previews(host).await;
}

async fn check_site_creation(host: &Hosted) {
    let before = host.fixture.requests().await.len();
    let args = json!({
        "project_id":"a", "environment_id":"qa-a", "tool_name":"sites_create",
        "confirm_write":true, "reason":"Create with Analytics",
        "arguments":{"site_id":"unique()","name":"Shop","framework":"other",
            "build_runtime":"node-22","analytics":true}
    });
    let reply = host
        .call(&host.token, "appwrite_call_write_tool", args)
        .await;
    let site: V = serde_json::from_str(text(&reply)).unwrap();
    assert_eq!(site["$id"], "generated");
    assert_eq!(site["analyticsEnabled"], true);
    assert_eq!(site["analyticsPropertyId"], "property");
    let requests: Vec<_> = host
        .fixture
        .requests()
        .await
        .into_iter()
        .skip(before)
        .filter(|r| r.url.path().starts_with("/v1/sites"))
        .collect();
    assert_eq!(requests.len(), 2);
    assert_eq!(
        requests[0].body_json::<V>().unwrap(),
        json!({
            "siteId":"unique()", "name":"Shop","framework":"other","buildRuntime":"node-22"
        })
    );
    assert_eq!(
        requests[1].body_json::<V>().unwrap(),
        json!({"enabled":true})
    );
    for r in requests {
        assert_eq!(r.headers["x-appwrite-project"], "a");
        assert_eq!(r.headers["x-appwrite-environment"], "qa-a");
        assert_eq!(r.headers["x-appwrite-reason"], "Create%20with%20Analytics");
        assert!(r.headers["authorization"] == format!("Bearer {}", host.token));
    }
}

async fn check_panels(host: &Hosted) {
    let panel =
        |name: &str| host.show(json!({"view":"analytics","property_id":"web","panel":name}));
    let overview = panel("overview").await;
    assert_eq!(overview["totals"]["visitors"], 5);
    assert_eq!(overview["series"]["visitors"].as_array().unwrap().len(), 7);
    assert_eq!(overview["series"]["visitors"][6], 5);
    assert_eq!(overview["change"]["visitors"].as_f64(), Some(0.0));
    let filtered = host
        .show(
            json!({"view":"analytics","property_id":"web","dimension":"entryPage",
        "filters":[{"attribute":"page","value":"/"}]}),
        )
        .await;
    assert_eq!(filtered["dimension"], "page");
    assert_eq!(filtered["totals"].get("visits"), Some(&V::Null));
    assert_eq!(filtered["totals"]["pageviews"], 4);
    let bots = panel("agents").await;
    assert_eq!(bots["split"]["bot"]["visitors"], 5);
    assert_eq!(bots["agents"]["rows"][0]["share"].as_f64(), Some(100.0));
    let event = panel("events").await;
    assert_eq!(event["event"], "purchase");
    assert_eq!(event["prop"], "plan");
    assert_eq!(event["totals"]["events"], 8);
}

async fn check_previews(host: &Hosted) {
    let files = host
        .show(json!({"view":"files","bucket_id":"album","file_id":"image","thumbnails":true}))
        .await;
    for image in [&files["files"][0]["thumbnail"], &files["file"]["preview"]] {
        assert!(
            image
                .as_str()
                .unwrap()
                .starts_with("data:image/webp;base64,")
        );
    }
    assert_eq!(files["files"][1].get("thumbnail"), Some(&V::Null));
    // The model's own call reads the text, which has to carry the data.
    let args = json!({"view":"files","bucket_id":"album","project_id":"a","environment_id":"qa-a"});
    let shown = host.call(&host.token, "appwrite_show", args).await;
    let (heading, data) = text(&shown).split_once('\n').unwrap();
    assert!(heading.starts_with("Showing files"), "{heading}");
    assert_eq!(
        serde_json::from_str::<V>(data).unwrap(),
        shown["structuredContent"]
    );
    for r in host.fixture.requests().await {
        match r.url.path() {
            "/v1/project/environments" => {
                assert!(!r.headers.contains_key("x-appwrite-environment"))
            }
            "/v1/project" | "/v1/teams" => {
                assert_eq!(r.headers["x-appwrite-environment"], "qa-a");
                if r.url.path() == "/v1/teams" {
                    let (_, query) = r
                        .url
                        .query_pairs()
                        .find(|(k, _)| k == "queries[0]")
                        .unwrap();
                    assert_eq!(serde_json::from_str::<V>(&query).unwrap()["values"][0], 25);
                }
            }
            p if p.starts_with("/v1/analytics/properties/")
                || p.starts_with("/v1/storage/buckets/album") =>
            {
                assert_eq!(r.headers["x-appwrite-environment"], "qa-a");
                assert!(r.headers["authorization"] == format!("Bearer {}", host.token));
                if p.ends_with("/image/preview") {
                    assert!(
                        r.url
                            .query_pairs()
                            .any(|(k, v)| k == "width" && matches!(v.as_ref(), "240" | "960"))
                    );
                }
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn scoped_context_analytics_and_thumbnails() {
    let mut host = Hosted::start(None).await;
    context_and_views(&host).await;
    host.stop().await;
}

#[tokio::test]
async fn focused_project_fallback_and_hosted_error_reporting() {
    let mut host = Hosted::start_with_docs(None, false).await;
    let discovery = host.check_discovery(false).await;
    check_hosted_skill(&host, &discovery).await;
    // Without sealing keys the server starts and offers no Events.
    let events: V = host
        .rpc("", &host.token, "events/list", json!({}))
        .await
        .json()
        .await
        .unwrap();
    assert!(events["error"].is_object(), "{events}");
    let ingress = host
        .http
        .post(format!("{}appwrite/webhooks/sub_0", host.url))
        .send()
        .await
        .unwrap();
    assert_eq!(ingress.status(), 404);
    let args = json!({"project_id":"unlisted","include_services":false});
    let context = host.call(&host.token, "appwrite_get_context", args).await;
    let data: V = serde_json::from_str(text(&context)).unwrap();
    assert_eq!(data["projects"][0]["name"], "Direct lookup");

    let args = json!({"project_id":"a","environment_id":"unavailable","include_services":false});
    let context = host.call(&host.token, "appwrite_get_context", args).await;
    let data: V = serde_json::from_str(text(&context)).unwrap();
    let project = &data["projects"][0];
    assert_eq!(project["$id"], "a");
    assert_eq!(project["environmentId"], "unavailable");
    assert!(project["error"].as_str().unwrap().contains("503"));
    assert_eq!(project["environments"][0]["$id"], "qa-a");

    for bucket in ["missing", "offline"] {
        let response = host
            .rpc(
                "",
                &host.token,
                "tools/call",
                json!({
                    "name":"appwrite_call_tool","arguments":{"tool_name":"storage_get_bucket",
                        "project_id":"a","arguments":{"bucket_id":bucket}}
                }),
            )
            .await;
        let msg: V = response.json().await.unwrap();
        assert_eq!(msg["result"]["isError"], true, "{msg}");
    }
    timeout(Duration::from_secs(8), async {
        loop {
            if let Some(req) = host
                .fixture
                .requests()
                .await
                .iter()
                .find(|r| r.url.path() == "/api/1/envelope/")
            {
                let body = String::from_utf8_lossy(&req.body);
                assert!(
                    body.contains("appwrite_5xx") && body.contains("503"),
                    "{body}"
                );
                assert!(!body.contains("fixture-private-detail") && !body.contains(&host.token));
                break;
            }
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("hosted Sentry event");
    host.fixture
        .check_metrics(&["appwrite_4xx", "appwrite_5xx"], &host.token)
        .await;
    host.stop().await;
}

#[tokio::test]
async fn regional_context() {
    let mut host = Hosted::start_with_options(None, false, true).await;
    for id in ["north", "west", "late"] {
        let reply = host
            .call(
                &host.token,
                "appwrite_get_context",
                json!({"project_id":id}),
            )
            .await;
        let data: V = serde_json::from_str(text(&reply)).unwrap();
        assert_eq!(data["connection"]["endpoint"], host.fixture.endpoint);
        assert!(
            data["account"]["error"]
                .as_str()
                .unwrap()
                .contains("general_unauthorized_scope")
        );
        let project = &data["projects"][0];
        assert_eq!(project["$id"], id);
        let services = project["services"].as_object().unwrap();
        assert_eq!(services.len(), 8);
        for (service, value) in services {
            assert_eq!(value["total"], 0, "{id} {service}: {value}");
        }
    }
    let requests = host.fixture.requests().await;
    for id in ["north", "west", "late"] {
        let scoped: Vec<_> = requests
            .iter()
            .filter(|r| {
                r.headers.get("x-appwrite-project").is_some_and(|p| p == id)
                    && r.url.path() != "/v1/project"
            })
            .collect();
        let mut paths: Vec<_> = scoped.iter().map(|r| r.url.path()).collect();
        paths.sort();
        assert_eq!(
            paths,
            [
                "/v1/analytics/properties",
                "/v1/functions",
                "/v1/messaging/messages",
                "/v1/project/environments",
                "/v1/sites",
                "/v1/storage/buckets",
                "/v1/tablesdb",
                "/v1/teams",
                "/v1/users"
            ]
        );
        for r in scoped {
            assert!(
                r.headers["host"]
                    .to_str()
                    .unwrap()
                    .starts_with("nyc.localhost:")
            );
            assert_eq!(r.headers["x-appwrite-mode"], "admin");
            assert!(r.headers["authorization"] == format!("Bearer {}", host.token));
        }
    }
    assert!(
        !requests
            .iter()
            .any(|r| matches!(r.url.path(), "/v1/projects/north" | "/v1/projects/west"))
    );
    host.stop().await;
}

#[tokio::test]
async fn regional_direct_calls() {
    let mut host = Hosted::start_with_options(None, false, true).await;
    let other = host.fixture.token("b", &host.url, 120);
    let read = |id: &str| json!({"tool_name":"storage_list_buckets","project_id":id,"environment_id":"qa"});
    let (nyc, fra) = tokio::join!(
        host.call(&host.token, "appwrite_call_tool", read("north")),
        host.call(&other, "appwrite_call_tool", read("east"))
    );
    for reply in [nyc, fra] {
        assert_eq!(serde_json::from_str::<V>(text(&reply)).unwrap()["total"], 0);
    }
    // A different caller reuses the region, never the first caller's identity.
    let write = json!({
        "tool_name":"sites_create","project_id":"north","environment_id":"qa",
        "confirm_write":true,"reason":"Create test site",
        "arguments":{"site_id":"unique()","name":"Shop","framework":"other",
            "build_runtime":"node-22","analytics":false}
    });
    host.call(&other, "appwrite_call_write_tool", write).await;
    let requests = host.fixture.requests().await;
    let mut calls = Vec::new();
    let mut pages = 0;
    for r in &requests {
        let hostname = r.headers["host"]
            .to_str()
            .unwrap()
            .split(':')
            .next()
            .unwrap();
        match r.url.path() {
            "/v1/oauth2/console/projects" => {
                pages += 1;
                assert_eq!(hostname, "localhost");
                assert_eq!(r.headers["x-appwrite-project"], "console");
                assert!(!r.headers.contains_key("x-appwrite-environment"));
            }
            "/v1/storage/buckets" | "/v1/sites" => {
                let project = r.headers["x-appwrite-project"].to_str().unwrap();
                let write = r.method == "POST";
                let token = if project == "east" || write {
                    &other
                } else {
                    &host.token
                };
                assert!(r.headers["authorization"] == format!("Bearer {token}"));
                assert_eq!(r.headers["x-appwrite-mode"], "admin");
                assert_eq!(r.headers["x-appwrite-environment"], "qa");
                calls.push((project, hostname, write));
            }
            _ => {}
        }
    }
    calls.sort();
    assert_eq!(
        calls,
        [
            ("east", "fra.localhost", false),
            ("north", "nyc.localhost", false),
            ("north", "nyc.localhost", true)
        ]
    );
    assert_eq!(pages, 3); // NYC on page one, FRA on page two, no lookup on the write.
    for id in ["base", "invalid"] {
        host.call(&other, "appwrite_call_tool", read(id)).await;
        let requests = host.fixture.requests().await;
        let request = requests
            .iter()
            .find(|r| {
                r.url.path() == "/v1/storage/buckets" && r.headers["x-appwrite-project"] == id
            })
            .unwrap();
        assert!(
            request.headers["host"]
                .to_str()
                .unwrap()
                .starts_with("localhost:")
        );
    }
    host.stop().await;
}

#[tokio::test]
async fn console_identity_with_active_project() {
    let mut host = Hosted::start_with_options(None, false, true).await;
    for (name, path) in [
        ("organizations_list", "/v1/organizations"),
        ("domains_list", "/v1/domains"),
        ("organization_list_projects", "/v1/organization/projects"),
        ("projects_list_addons", "/v1/projects/resource/addons"),
        ("oauth2_list_projects", "/v1/oauth2/console/projects"),
        (
            "oauth2_list_organizations",
            "/v1/oauth2/console/organizations",
        ),
    ] {
        let mut args = json!({"tool_name":name});
        let organization = matches!(name, "domains_list" | "organization_list_projects");
        if organization {
            args["organization_id"] = json!("org");
        }
        if name == "projects_list_addons" {
            args["arguments"] = json!({"project_id":"resource"});
        }
        for id in ["", "north", "east"] {
            if !id.is_empty() {
                args["project_id"] = json!(id);
            }
            let start = host.fixture.requests().await.len();
            host.call(&host.token, "appwrite_call_tool", args.clone())
                .await;
            let requests = host.fixture.requests().await;
            let sent: Vec<_> = requests[start..]
                .iter()
                .filter(|r| r.headers.contains_key("authorization"))
                .collect();
            assert_eq!(sent.len(), 1, "{name} must not look up the active project");
            let r = sent[0];
            assert_eq!(r.url.path(), path);
            assert_eq!(r.headers["x-appwrite-project"], "console");
            assert!(
                r.headers["host"]
                    .to_str()
                    .unwrap()
                    .starts_with("localhost:")
            );
            assert!(!r.headers.contains_key("x-appwrite-mode"));
            assert!(!r.headers.contains_key("x-appwrite-environment"));
            assert!(r.headers["authorization"] == format!("Bearer {}", host.token));
            if organization {
                assert_eq!(r.headers["x-appwrite-organization"], "org");
            }
        }
    }
    // Apps also support project context despite their console catalog scope.
    host.call(
        &host.token,
        "appwrite_call_tool",
        json!({"tool_name":"apps_list","project_id":"north"}),
    )
    .await;
    let requests = host.fixture.requests().await;
    let app = requests
        .iter()
        .find(|r| r.url.path() == "/v1/apps")
        .unwrap();
    assert_eq!(app.headers["x-appwrite-project"], "north");
    assert!(
        app.headers["host"]
            .to_str()
            .unwrap()
            .starts_with("nyc.localhost:")
    );
    host.stop().await;
}

#[tokio::test]
async fn console_identity_write_approval() {
    let mut host = Hosted::start_with_options(None, false, true).await;
    let mut params = json!({
        "_meta":request_meta(json!({"elicitation":{"form":{}}})),
        "name":"appwrite_call_write_tool",
        "arguments":{
            "tool_name":"organization_delete_project","confirm_write":true,
            "reason":"Remove the fixture project","organization_id":"org","project_id":"north",
            "arguments":{"project_id":"resource"}
        }
    });
    let send = |params: V| {
        host.post("", &host.token, "tools/call")
            .header("mcp-name", "appwrite_call_write_tool")
            .json(&json!({"id":1,"jsonrpc":"2.0","method":"tools/call","params":params}))
            .send()
    };
    let mut invalid = params.clone();
    invalid["arguments"]["environment_id"] = json!("qa");
    let refused: V = send(invalid).await.unwrap().json().await.unwrap();
    assert_eq!(refused["result"]["isError"], true, "{refused}");
    assert!(text(&refused["result"]).contains("environment_id"));
    let offer = result(send(params.clone()).await.unwrap()).await;
    let message = offer["inputRequests"]["confirm"]["params"]["message"]
        .as_str()
        .unwrap();
    assert!(message.contains("Organization: org") && message.contains("resource"));
    assert!(!message.contains("north"));
    assert!(
        !host
            .fixture
            .requests()
            .await
            .iter()
            .any(|r| r.headers.contains_key("authorization"))
    );
    params["inputResponses"] = json!({"confirm":{"action":"accept","content":{}}});
    result(send(params).await.unwrap()).await;
    let requests = host.fixture.requests().await;
    let sent: Vec<_> = requests
        .iter()
        .filter(|r| r.headers.contains_key("authorization"))
        .collect();
    assert_eq!(sent.len(), 1);
    let r = sent[0];
    assert_eq!(r.method, "DELETE");
    assert_eq!(r.url.path(), "/v1/organization/projects/resource");
    assert_eq!(r.headers["x-appwrite-project"], "console");
    assert_eq!(r.headers["x-appwrite-organization"], "org");
    host.stop().await;
}
