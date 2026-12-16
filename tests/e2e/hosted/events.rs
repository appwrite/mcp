use super::*;
use base64::{Engine, engine::general_purpose::STANDARD};
use ring::{
    hmac,
    rand::{SecureRandom, SystemRandom},
};
use std::process::Stdio;

pub(super) fn configure(cmd: &mut Command, redis: &str) {
    let mut key = [0u8; 32];
    SystemRandom::new().fill(&mut key).unwrap();
    cmd.env("MCP_EVENTS_REDIS_URL", redis).env(
        "MCP_EVENTS_SEALING_KEYS",
        format!("fixture:{}", STANDARD.encode(key)),
    );
}

#[tokio::test]
async fn rejects_invalid_sealing_keys() {
    let api = wiremock::MockServer::start().await;
    for keys in ["fixture:invalid", "fixture"] {
        let mut cmd = server(&format!("{}/v1", api.uri()));
        cmd.args(["--transport", "http"])
            .env("HOST", "127.0.0.1")
            .env("PORT", "0")
            .env("MCP_PUBLIC_URL", "http://127.0.0.1")
            .env("MCP_EVENTS_SEALING_KEYS", keys);
        let output = timeout(Duration::from_secs(15), cmd.output())
            .await
            .unwrap()
            .unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(String::from_utf8_lossy(&output.stderr).contains("MCP_EVENTS_SEALING_KEYS"));
    }
}

async fn redis() -> (Child, String) {
    let port = port();
    let mut child = Command::new("redis-server")
        .args([
            "--bind",
            "127.0.0.1",
            "--port",
            &port.to_string(),
            "--save",
            "",
            "--appendonly",
            "no",
        ])
        .stdout(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .expect("install redis-server for the push test");
    timeout(Duration::from_secs(5), async {
        loop {
            assert!(child.try_wait().unwrap().is_none(), "Redis exited early");
            if tokio::net::TcpStream::connect(("127.0.0.1", port))
                .await
                .is_ok()
            {
                break;
            }
            sleep(Duration::from_millis(25)).await;
        }
    })
    .await
    .expect("Redis startup");
    (child, format!("redis://127.0.0.1:{port}"))
}

// An HTTP chunk may contain part of a line or several notifications.
struct Stream {
    response: Response,
    buffer: Vec<u8>,
}
impl Stream {
    async fn subscribe(host: &Hosted, token: &str) -> Self {
        let response = host
            .post("", token, "events/stream")
            .json(&json!({"id":42,"jsonrpc":"2.0","method":"events/stream",
                "params":{"name":"users.user.created","arguments":{"project_id":"a"}}}))
            .send()
            .await
            .unwrap();
        assert_eq!(response.status(), 200);
        let mut stream = Self {
            response,
            buffer: vec![],
        };
        assert_eq!(
            stream.next().await.unwrap()["method"],
            "notifications/events/active"
        );
        stream
    }
    async fn next(&mut self) -> Option<V> {
        loop {
            while let Some(i) = self.buffer.iter().position(|&b| b == b'\n') {
                let line = self.buffer.drain(..=i).collect::<Vec<_>>();
                if let Some(data) = line.strip_prefix(b"data:") {
                    return Some(serde_json::from_slice(data).unwrap());
                }
            }
            let Some(bytes) = self.response.chunk().await.unwrap() else {
                assert!(self.buffer.is_empty(), "incomplete SSE frame");
                return None;
            };
            self.buffer.extend_from_slice(&bytes);
        }
    }
}

async fn cleanup(fixture: &Fixture) {
    timeout(Duration::from_secs(5), async {
        while fixture.hook().is_some() {
            sleep(Duration::from_millis(50)).await;
        }
    })
    .await
    .expect("webhook still present after stream closed");
}

#[tokio::test]
async fn signed_push_cancellation_expiry_and_redis_outage() {
    let (mut redis, url) = redis().await;
    let mut host = Hosted::start(Some(&url), true, true).await;
    let discovery = host.check_discovery(true).await;
    assert!(discovery["capabilities"]["extensions"]["io.modelcontextprotocol/events"].is_object());
    assert_eq!(discovery["capabilities"]["extensions"][SKILLS], json!({}));
    assert_eq!(
        host.rpc("", "", "events/list", json!({})).await.status(),
        401
    );
    let list = result(host.rpc("", &host.token, "events/list", json!({})).await).await;
    assert_eq!(list["events"].as_array().unwrap().len(), 6);
    assert_eq!(list["events"][0]["delivery"], json!(["webhook", "push"]));

    let mut stream = Stream::subscribe(&host, &host.token).await;
    let hook = host.fixture.hook().unwrap();
    let url = hook["url"].as_str().unwrap();
    assert!(url.starts_with(&host.url));
    let body = json!({"$id":"user","email":"private@example.invalid"}).to_string();
    let key = hmac::Key::new(
        hmac::HMAC_SHA1_FOR_LEGACY_USE_ONLY,
        hook["secret"].as_str().unwrap().as_bytes(),
    );
    let signature = STANDARD.encode(hmac::sign(&key, format!("{url}{body}").as_bytes()));
    let deliver = |sig: &str| {
        host.http
            .post(url)
            .basic_auth(
                hook["authUsername"].as_str().unwrap(),
                hook["authPassword"].as_str(),
            )
            .header("x-appwrite-webhook-signature", sig)
            .header("x-appwrite-webhook-project-id", "a")
            .header("x-appwrite-webhook-events", "users.*.create")
            .body(body.clone())
            .send()
    };

    assert_eq!(deliver("invalid").await.unwrap().status(), 401);
    let delivered = deliver(&signature).await.unwrap();
    assert_eq!(delivered.status(), 200);
    let event = stream.next().await.unwrap();
    assert_eq!(event["method"], "notifications/events/event");
    let params = &event["params"];
    assert!(params["eventId"].is_string());
    assert_eq!(
        delivered.json::<V>().await.unwrap(),
        json!({"status":"accepted","eventId":params["eventId"]})
    );
    assert_eq!(params["data"], json!({"user_id":"user","created_at":null}));
    assert_eq!(
        params["_meta"]["io.modelcontextprotocol/subscriptionId"],
        42
    );
    drop(stream);
    cleanup(&host.fixture).await;

    let expiring = host.fixture.token("a", &host.url, 58);
    let mut stream = Stream::subscribe(&host, &expiring).await;
    assert_eq!(
        stream.next().await,
        Some(json!({"jsonrpc":"2.0","id":42,"result":{"_meta":{}}}))
    );
    assert_eq!(stream.next().await, None);
    cleanup(&host.fixture).await;

    // Signed deliveries are acknowledged even when the stream is gone.
    for reason in ["no_listener", "bus_error"] {
        if reason == "bus_error" {
            redis.kill().await.unwrap();
        }
        let response = deliver(&signature).await.unwrap();
        assert_eq!(response.status(), 200);
        assert_eq!(
            response.json::<V>().await.unwrap(),
            json!({"status":"dropped","reason":reason})
        );
    }
    host.fixture
        .check_metrics(
            &[
                "mcp.events.ingress",
                "no_listener",
                "bus_error",
                "mcp.events.subscriptions",
                "opened",
                "expired",
                "mcp.events.deliveries",
                "delivered",
            ],
            &host.token,
        )
        .await;
    check_oauth(&host).await;
    context_and_views(&host).await;
    host.stop().await;
}
