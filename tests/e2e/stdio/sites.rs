//! Exercise the Site choice and inspect every request made by each operator call.
use super::*;

fn respond(req: &Request) -> ResponseTemplate {
    let site = |id: &str, enabled: bool| {
        json!({
            "$id":id, "adapter":"", "fallbackFile":"", "analyticsEnabled":enabled,
            "analyticsPropertyId":"linked"
        })
    };
    let failure =
        |code, message: &str| ResponseTemplate::new(code).set_body_json(json!({"message":message}));
    match (req.method.as_str(), req.url.path()) {
        ("POST", "/v1/sites") => {
            let body = req.body_json::<V>().unwrap();
            let id = body["siteId"].as_str().unwrap();
            let created = match id {
                "taken" => return failure(409, "Site exists"),
                "mismatch" => site("another-site", false),
                _ => site(id, id == "already"),
            };
            ResponseTemplate::new(201).set_body_json(created)
        }
        ("PATCH", "/v1/sites/on/analytics") => ok(site("on", true)),
        ("PATCH", "/v1/sites/off-response/analytics") => ok(site("off-response", false)),
        ("PATCH", "/v1/sites/limit/analytics") => failure(402, "Property limit"),
        ("PATCH", "/v1/sites/denied/analytics") => failure(403, "Missing analytics.write"),
        ("PATCH", "/v1/sites/unsupported/analytics") => failure(404, "Unsupported"),
        ("PATCH", _) => ResponseTemplate::new(502),
        ("GET", "/v1/sites/timeout") => ok(site("timeout", true)),
        ("GET", "/v1/sites/still-off") => ok(site("still-off", false)),
        _ => ResponseTemplate::new(404),
    }
}

fn create(id: &str) -> V {
    json!({
        "name":"appwrite_call_write_tool", "arguments":{
            "tool_name":"sites_create","confirm_write":true,"reason":"Create Site",
            "arguments":{"site_id":id,"name":"Shop","framework":"other","build_runtime":"node-22"}
        }
    })
}

pub(super) async fn check(api: &MockServer, session: &mut Session) {
    Mock::given(wiremock::matchers::path_regex("^/v1/sites(/|$)"))
        .respond_with(respond)
        .mount(api)
        .await;

    let mut call = async |params: V, expected: &[&str]| {
        let start = api.received_requests().await.unwrap().len();
        let reply = session.request("tools/call", params).await;
        let requests = api.received_requests().await.unwrap();
        let mut methods = vec![];
        for req in &requests[start..] {
            methods.push(req.method.as_str());
            match req.method.as_str() {
                "POST" => assert!(req.body_json::<V>().unwrap().get("analytics").is_none()),
                "PATCH" => assert_eq!(req.body_json::<V>().unwrap(), json!({"enabled":true})),
                "GET" => assert!(!req.headers.contains_key("x-appwrite-reason")),
                _ => panic!("unexpected Site operation"),
            }
        }
        assert_eq!(methods, expected, "{reply}");
        reply
    };

    let mut form = create("on");
    form["_meta"] = request_meta(json!({"elicitation":{"form":{}}}));
    let offer = call(form.clone(), &[]).await;
    assert_eq!(offer["resultType"], "input_required");
    let prompt = &offer["inputRequests"]["confirm"]["params"];
    let schema = &prompt["requestedSchema"];
    assert_eq!(schema["properties"]["analytics"]["default"], true);
    assert_eq!(schema["required"], json!(["analytics"]));
    let message = prompt["message"].as_str().unwrap();
    assert!(message.contains("billable") && message.contains("fixture-project / qa"));

    for response in [
        json!({"action":"decline"}),
        json!({"action":"cancel"}),
        json!({"action":"accept","content":{}}),
        json!({"action":"accept","content":{"analytics":false}}),
    ] {
        let mut invalid = form.clone();
        if response["content"]["analytics"] == false || response["action"] == "cancel" {
            invalid["arguments"]["arguments"]["analytics"] = json!(true);
        }
        invalid["inputResponses"] = json!({"confirm":response});
        assert_eq!(call(invalid, &[]).await["isError"], true);
    }
    for (field, value) in [
        ("analytics", json!("false")),
        ("confirm_write", json!(false)),
        ("reason", json!("")),
    ] {
        let mut invalid = create("invalid");
        invalid["arguments"][field] = value;
        assert_eq!(call(invalid, &[]).await["isError"], true);
    }

    let create_only: &[&str] = &["POST"];
    let enable: &[&str] = &["POST", "PATCH"];
    let verify: &[&str] = &["POST", "PATCH", "GET"];
    for (id, choice, requests) in [("on", true, enable), ("off", false, create_only)] {
        let mut params = form.clone();
        params["arguments"]["arguments"]["site_id"] = json!(id);
        assert_eq!(
            call(params.clone(), &[]).await["resultType"],
            "input_required"
        );
        params["inputResponses"] =
            json!({"confirm":{"action":"accept","content":{"analytics":choice}}});
        let reply = call(params, requests).await;
        assert_eq!(
            serde_json::from_str::<V>(text(&reply)).unwrap()["analyticsEnabled"],
            choice
        );
    }

    for (id, requests, enabled, warning) in [
        ("legacy", create_only, false, ""),
        ("no-form", create_only, false, ""),
        ("url-only", create_only, false, ""),
        ("skip", create_only, false, ""),
        ("already", create_only, true, ""),
        ("taken", create_only, false, "409"),
        ("mismatch", create_only, false, "ID could not be verified"),
        ("limit", enable, false, "Property limit"),
        ("denied", enable, false, "analytics.write"),
        ("unsupported", enable, false, "404"),
        ("off-response", enable, false, "still off"),
        ("timeout", verify, true, ""),
        ("still-off", verify, false, "still off"),
        ("unknown", verify, false, "status is unknown"),
    ] {
        let mut params = create(id);
        match id {
            "legacy" => {}
            "no-form" => params["_meta"] = request_meta(json!({})),
            "url-only" => params["_meta"] = request_meta(json!({"elicitation":{"url":{}}})),
            "skip" => {
                params["_meta"] = request_meta(json!({"elicitation":{"form":{}}}));
                params["arguments"]["arguments"]["analytics"] = json!(false);
            }
            _ => params["arguments"]["arguments"]["analytics"] = json!(true),
        }
        let reply = call(params, requests).await;
        assert_eq!(reply["isError"], id == "taken", "{reply}");
        if id == "taken" {
            assert!(text(&reply).contains(warning));
            continue;
        }
        let site: V = serde_json::from_str(text(&reply)).unwrap();
        assert_eq!(
            site["$id"],
            if id == "mismatch" { "another-site" } else { id }
        );
        assert_eq!(site["analyticsEnabled"], enabled);
        let note = &reply["content"][1]["text"];
        if warning.is_empty() {
            assert!(note.is_null(), "{reply}");
        } else {
            let note = note.as_str().unwrap();
            assert!(
                note.contains(warning) && note.contains("Do not retry sites_create"),
                "{note}"
            );
        }
    }
}
