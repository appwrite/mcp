//! Loopback OAuth issuer, Appwrite API and OTLP receiver.
use super::*;
use aws_lc_rs::{
    rand::SystemRandom,
    rsa::KeySize,
    signature::{KeyPair, RSA_PKCS1_SHA256, RsaKeyPair},
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as URL};
use std::sync::{Arc, Mutex};
use wiremock::{Mock, MockServer, Request, ResponseTemplate, matchers::any};

pub struct Fixture {
    api: MockServer,
    key: RsaKeyPair,
    hook: Arc<Mutex<Option<V>>>,
    pub endpoint: String,
    pub issuer: String,
}

impl Fixture {
    pub async fn new(regional: bool) -> Self {
        let api = MockServer::start().await;
        let endpoint = format!("{}/v1", api.uri().replace("127.0.0.1", "localhost"));
        // Appwrite Cloud names the serving region's host as issuer, not the endpoint's.
        let issuer = format!(
            "{}/oauth2/console",
            endpoint.replace("localhost", "region.localhost")
        );
        let key = RsaKeyPair::generate(KeySize::Rsa2048).unwrap();
        let public = key.public_key();
        let keys = json!({"keys":[{"alg":"RS256","kid":"test","use":"sig","kty":"RSA",
            "n":URL.encode(public.modulus().big_endian_without_leading_zero()),
            "e":URL.encode(public.exponent().big_endian_without_leading_zero())}]});
        let discovery = json!({"issuer":issuer,"jwks_uri":format!("{endpoint}/keys"),
            "scopes_supported":["project:users.read"]});
        let hook = Arc::new(Mutex::new(None));
        let stored = hook.clone();
        let teams: Vec<_> = (0..25).map(|id| json!({"$id":id.to_string()})).collect();
        let respond = move |r: &Request| match r.url.path() {
            p if p.ends_with("openid-configuration") => ok(discovery.clone()),
            "/v1/keys" => ok(keys.clone()),
            "/v1/metrics" => ResponseTemplate::new(200),
            "/v1/embeddings" => {
                let mut embedding = vec![0; 1536];
                embedding[0] = 1;
                ok(json!({"data":[{"embedding":embedding}]}))
            }
            p if p.starts_with("/v1/console/scopes/") => ok(json!({"scopes":[]})),
            _ if regional && r.headers.contains_key("authorization") => regional_api(r),
            p if p.starts_with("/v1/projects/") => ok(json!({"region":"default"})),
            "/v1/account" => ok(json!({"$id":"caller",
                "paymentMethods":[{"$id":"card","clientSecret":"fixture-only"}]})),
            "/v1/organizations" => ok(json!({"teams":[{"$id":"org"}]})),
            "/v1/organization/projects" => ok(json!({"projects":[{"$id":"a","name":"Parent"}]})),
            "/v1/project"
                if r.headers
                    .get("x-appwrite-environment")
                    .is_some_and(|v| v == "unavailable") =>
            {
                ResponseTemplate::new(503)
                    .set_body_json(json!({"message":"temporarily unavailable"}))
            }
            "/v1/project" if r.headers["x-appwrite-project"] == "unlisted" => {
                ok(json!({"$id":"unlisted","name":"Direct lookup"}))
            }
            "/v1/storage/buckets/offline" => ResponseTemplate::new(503).set_body_json(
                json!({"code":503,"message":"fixture-private-detail","type":"general_unknown"}),
            ),
            "/api/1/envelope/" => ok(json!({})),
            "/v1/project" => ok(json!({"$id":"a","name":"QA only"})),
            "/v1/project/environments" => ok(json!({"environments":[{"$id":"qa-a","name":"QA"}]})),
            "/v1/teams" => ok(json!({"total":25,"teams":teams})),
            "/v1/storage/buckets" => ok(json!({"total":0,"buckets":[]})),
            "/v1/users" => ok(json!({"total":0,"users":[]})),
            "/v1/sites" if r.method == "POST" => ResponseTemplate::new(201).set_body_json(
                json!({"$id":"generated","adapter":"","fallbackFile":"","analyticsEnabled":false}),
            ),
            "/v1/sites/generated/analytics" if r.method == "PATCH" => ok(json!({
                "$id":"generated","adapter":"","fallbackFile":"","analyticsEnabled":true,
                "analyticsPropertyId":"property"
            })),
            p if p.starts_with("/v1/webhooks") => webhooks(r, &mut stored.lock().unwrap()),
            p if p.starts_with("/v1/analytics/properties/") => analytics(r),
            p if p.starts_with("/v1/storage/buckets/album") => files(p),
            _ => ResponseTemplate::new(404),
        };
        Mock::given(any()).respond_with(respond).mount(&api).await;
        Self {
            api,
            key,
            endpoint,
            issuer,
            hook,
        }
    }

    pub fn token(&self, sub: &str, aud: &str, lifetime: i64) -> String {
        self.sign(&self.claims(sub, aud, lifetime))
    }

    pub fn claims(&self, sub: &str, aud: &str, lifetime: i64) -> V {
        json!({"sub":sub,"aud":aud,"iss":self.issuer,
            "exp":chrono::Utc::now().timestamp()+lifetime})
    }

    pub fn sign(&self, claims: &V) -> String {
        let header = URL.encode(br#"{"alg":"RS256","kid":"test"}"#);
        let message = format!("{header}.{}", URL.encode(claims.to_string()));
        let mut signature = vec![0; self.key.public_key().modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message.as_bytes(),
                &mut signature,
            )
            .unwrap();
        format!("{message}.{}", URL.encode(signature))
    }

    pub fn hook(&self) -> Option<V> {
        self.hook.lock().unwrap().clone()
    }

    pub async fn requests(&self) -> Vec<Request> {
        self.api.received_requests().await.unwrap()
    }

    // OTLP exports cumulative sums. Take one snapshot instead of adding successive exports.
    pub async fn counter(&self, name: &str) -> Vec<(V, i64)> {
        use opentelemetry_proto::tonic::{
            collector::metrics::v1::ExportMetricsServiceRequest,
            common::v1::any_value::Value::StringValue,
            metrics::v1::{metric::Data::Sum, number_data_point::Value::AsInt},
        };
        use prost::Message;

        let packets = self.requests().await;
        let last = packets
            .iter()
            .rev()
            .find(|r| r.url.path() == "/v1/metrics")
            .unwrap();
        let export = ExportMetricsServiceRequest::decode(last.body.as_slice()).unwrap();
        let metric = export
            .resource_metrics
            .into_iter()
            .flat_map(|resource| resource.scope_metrics)
            .flat_map(|scope| scope.metrics)
            .find(|metric| metric.name == name)
            .unwrap();
        let Some(Sum(sum)) = metric.data else {
            panic!("expected a counter for {name}")
        };
        assert!(sum.is_monotonic);
        sum.data_points
            .into_iter()
            .map(|point| {
                let Some(AsInt(count)) = point.value else {
                    panic!("expected integer count")
                };
                let mut labels = json!({});
                for attr in point.attributes {
                    let Some(StringValue(value)) = attr.value.unwrap().value else {
                        panic!("expected string label")
                    };
                    labels[attr.key] = json!(value);
                }
                (labels, count)
            })
            .collect()
    }

    pub async fn check_metrics(&self, labels: &[&str], token: &str) {
        let mut missing = labels.to_vec();
        for _ in 0..50 {
            let packets = self.requests().await;
            let contains = |key: &str| {
                packets
                    .iter()
                    .filter(|r| r.url.path() == "/v1/metrics")
                    .any(|r| r.body.windows(key.len()).any(|w| w == key.as_bytes()))
            };
            assert!(!contains(token), "bearer token in OTLP");
            missing.retain(|label| !contains(label));
            if missing.is_empty() {
                return;
            }
            sleep(Duration::from_millis(100)).await;
        }
        panic!("missing OTLP data for {missing:?}");
    }
}

fn webhooks(r: &Request, hook: &mut Option<V>) -> ResponseTemplate {
    if r.url.path() == "/v1/webhooks" {
        if r.method == "GET" {
            return ok(json!({"webhooks":hook.as_slice()}));
        }
        let mut input = r.body_json::<V>().unwrap();
        input["$id"] = input["webhookId"].clone();
        *hook = Some(input.clone());
        return ok(input);
    }
    if let Some(value) = hook
        && r.url.path().strip_prefix("/v1/webhooks/") == value["$id"].as_str()
    {
        if r.method == "DELETE" {
            *hook = None;
            return ResponseTemplate::new(204);
        }
        return ok(value.clone());
    }
    ResponseTemplate::new(404)
}

fn analytics(r: &Request) -> ResponseTemplate {
    if !r.url.path().ends_with("/metrics") {
        return ok(json!({"$id":"web","name":"Site","firstAccessedAt":"2026-01-02T00:00:00Z"}));
    }
    let dimension = r
        .url
        .query_pairs()
        .find(|(k, _)| k.starts_with("dimensions"))
        .map(|(_, v)| v);
    let value = match dimension.as_deref() {
        Some("eventName") => "purchase",
        Some("trafficType") => "bot",
        Some("props") => "plan",
        _ => "test",
    };
    ok(
        json!({"metrics":[{"date":chrono::Utc::now().to_rfc3339(),"value":value,
        "visitors":5,"events":8,"pageviews":4,"visits":2,"bounceRate":20,"visitDuration":10}]}),
    )
}

fn files(path: &str) -> ResponseTemplate {
    let file = |id: &str| json!({"$id":id,"name":"image.webp","mimeType":"image/webp"});
    match path.strip_prefix("/v1/storage/buckets/album").unwrap() {
        "" => ok(json!({"$id":"album","name":"Photos","transformations":true})),
        "/files" => ok(json!({"total":2,"files":[file("image"),file("missing")]})),
        "/files/image" => ok(file("image")),
        "/files/image/preview" => {
            ResponseTemplate::new(200).set_body_raw(b"RIFF0000WEBP".to_vec(), "image/webp")
        }
        _ => ResponseTemplate::new(404),
    }
}

fn regional_api(r: &Request) -> ResponseTemplate {
    let denied = |scope: &str| {
        ResponseTemplate::new(401).set_body_json(json!({
            "type":"general_unauthorized_scope", "message":scope
        }))
    };
    let project = r.headers["x-appwrite-project"].to_str().unwrap();
    let path = r.url.path();
    let console_only = matches!(
        path,
        "/v1/organizations"
            | "/v1/domains"
            | "/v1/projects/resource/addons"
            | "/v1/organization/projects/resource"
    ) || path.starts_with("/v1/oauth2/");
    if console_only
        && (project != "console"
            || !r.headers["host"]
                .to_str()
                .unwrap()
                .starts_with("localhost:"))
    {
        return ResponseTemplate::new(401).set_body_json(json!({
            "type":"general_access_forbidden","message":"Access to this API is forbidden."
        }));
    }
    match path {
        "/v1/domains" => ok(json!({"total":0,"domains":[]})),
        "/v1/projects/resource/addons" => ok(json!({"total":0,"addons":[]})),
        "/v1/organization/projects/resource" if r.method == "DELETE" => ResponseTemplate::new(204),
        "/v1/oauth2/console/organizations" => ok(json!({"total":0,"organizations":[]})),
        "/v1/account" => denied("account"),
        "/v1/organizations" => ok(json!({"teams":[{"$id":"org"}]})),
        "/v1/organization/projects" => {
            ok(json!({"projects":[{"$id":"west","name":"West","region":"nyc"}]}))
        }
        "/v1/oauth2/console/projects" => {
            let second = r.url.query_pairs().any(|(k, v)| k == "offset" && v == "2");
            let projects = if second {
                json!([{"$id":"east","region":"fra"},{"$id":"invalid","region":"bad.host"},{"$id":"base","region":"default"}])
            } else {
                json!([{"$id":"east-copy","region":"nyc"},{"$id":"north","region":"nyc","endpoint":"https://ignored.invalid/v1"}])
            };
            ok(json!({"total":5,"projects":projects}))
        }
        p if p.starts_with("/v1/projects/") => denied("project.read"),
        "/v1/project" if project == "late" => {
            ok(json!({"$id":"late","name":"Late","region":"nyc"}))
        }
        "/v1/project" => denied("project.read"),
        "/v1/storage/buckets" if matches!(project, "base" | "invalid") => {
            ok(json!({"total":0,"buckets":[]}))
        }
        _ => {
            let region = if project == "east" { "fra" } else { "nyc" };
            if !r.headers["host"]
                .to_str()
                .unwrap()
                .starts_with(&format!("{region}.localhost:"))
            {
                return ResponseTemplate::new(401).set_body_json(json!({
                    "type":"general_access_forbidden","message":"Project is not accessible in this region. Please make sure you are using the correct endpoint"
                }));
            }
            match r.url.path() {
                "/v1/apps" => ok(json!({"total":0,"apps":[]})),
                "/v1/sites" if r.method == "POST" => ok(json!({"$id":"generated","name":"Shop"})),
                "/v1/project/environments" => ok(json!({"environments":[]})),
                "/v1/storage/buckets" => ok(json!({"total":0,"buckets":[]})),
                _ => ok(json!({"total":0})),
            }
        }
    }
}
