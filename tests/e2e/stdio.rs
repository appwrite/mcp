use super::*;
use std::process::Stdio;
use tokio::{
    io::{AsyncBufReadExt, AsyncWriteExt, BufReader, Lines},
    process::{Child, ChildStdout},
    time::{Duration, timeout},
};
use wiremock::{
    Mock, MockServer, Request,
    matchers::{any, method, path},
};

struct Session {
    child: Child,
    lines: Lines<BufReader<ChildStdout>>,
    id: u32,
    instructions: String,
}

impl Session {
    async fn start(cmd: Command) -> Self {
        Self::start_with_capabilities(cmd, json!({})).await
    }

    fn spawn(mut cmd: Command) -> Self {
        let mut child = cmd
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let lines = BufReader::new(child.stdout.take().unwrap()).lines();
        Self {
            child,
            lines,
            id: 0,
            instructions: String::new(),
        }
    }

    async fn start_with_capabilities(cmd: Command, capabilities: V) -> Self {
        let mut session = Self::spawn(cmd);
        let initialized = session
            .request(
                "initialize",
                json!({
                    "protocolVersion":"2025-11-25","capabilities":capabilities,
                    "clientInfo":{"name":"e2e","version":"1"}
                }),
            )
            .await;
        assert!(initialized["capabilities"]["extensions"][SKILLS].is_null());
        session.instructions = initialized["instructions"].as_str().unwrap().to_owned();
        session
            .send(json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}))
            .await;
        session
    }

    async fn send(&mut self, msg: V) {
        self.child
            .stdin
            .as_mut()
            .unwrap()
            .write_all(format!("{msg}\n").as_bytes())
            .await
            .unwrap();
    }

    async fn exchange(&mut self, method: &str, params: V) -> V {
        self.id += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.id,"method":method,"params":params}))
            .await;
        let line = timeout(Duration::from_secs(20), self.lines.next_line())
            .await
            .expect("stdio timeout")
            .unwrap()
            .expect("server exited early");
        let msg: V = serde_json::from_str(&line).unwrap();
        assert_eq!(msg["id"], self.id);
        msg
    }

    async fn request(&mut self, method: &str, params: V) -> V {
        let msg = self.exchange(method, params).await;
        assert!(msg["result"].is_object(), "{}", msg["error"]);
        msg["result"].clone()
    }

    async fn check_skill(&mut self) {
        let meta = request_meta(json!({}));
        let discovery = self.request("server/discover", json!({"_meta":meta})).await;
        if !self.instructions.is_empty() {
            assert_eq!(discovery["instructions"], self.instructions);
        }
        check_skills(&discovery, async |method, mut params: V| {
            params["_meta"] = meta.clone();
            self.request(method, params).await
        })
        .await;
    }

    async fn check_no_skill(&mut self, mut params: V) {
        if params.get("_meta").is_some() {
            let discovery = self.request("server/discover", params.clone()).await;
            assert!(discovery["capabilities"]["extensions"][SKILLS].is_null());
        }
        let list = self.exchange("skills/list", params.clone()).await;
        assert_eq!(list["error"]["code"], -32601, "{list}");
        params["uri"] = json!(SKILL_URI);
        let get = self.exchange("skills/get", params.clone()).await;
        assert_eq!(get["error"]["code"], -32601, "{get}");
        let read = self.exchange("resources/read", params).await;
        assert_eq!(read["error"]["code"], -32602, "{read}");
    }

    async fn call(&mut self, name: &str, args: V) -> V {
        self.request(
            "tools/call",
            json!({"name":format!("appwrite_{name}"),"arguments":args}),
        )
        .await
    }

    async fn read(&mut self, tool: &str, args: V, reveal: bool) -> V {
        let result = self
            .call(
                "call_tool",
                json!({"tool_name":tool,"arguments":args,"reveal_secrets":reveal}),
            )
            .await;
        assert_ne!(result["isError"], true, "{}", text(&result));
        serde_json::from_str(text(&result)).unwrap()
    }

    async fn buckets_error(&mut self) -> String {
        let result = self
            .call("call_tool", json!({"tool_name":"storage_list_buckets"}))
            .await;
        assert_eq!(result["isError"], true);
        text(&result).to_owned()
    }

    async fn finish(mut self) {
        drop(self.child.stdin.take());
        let status = timeout(Duration::from_secs(5), self.child.wait())
            .await
            .expect("server did not stop on EOF")
            .unwrap();
        assert!(status.success(), "{status}");
    }
}

async fn with_key(api: &MockServer) -> Session {
    let mut cmd = server(&format!("{}/v1", api.uri()));
    cmd.env("APPWRITE_PROJECT_ID", "fixture-project")
        .env("APPWRITE_API_KEY", "fixture");
    Session::start(cmd).await
}

async fn authenticated_requests(api: &MockServer) -> Vec<Request> {
    let requests = api.received_requests().await.unwrap();
    assert!(!requests.is_empty());
    for r in &requests {
        assert_eq!(r.headers["x-appwrite-project"], "fixture-project");
        assert_eq!(r.headers["x-appwrite-key"], "fixture");
    }
    requests
}

#[tokio::test]
async fn large_result_and_accepted_writes() {
    let api = MockServer::start().await;
    let item = json!({"$id":"example","$createdAt":"2026-01-01","$updatedAt":"2026-01-01","$permissions":[],
        "fileSecurity":false,"name":"Example","enabled":true,"maximumFileSize":5000000,
        "allowedFileExtensions":["jpg","png","pdf"],"compression":"none","encryption":true,
        "antivirus":true,"transformations":true,"totalSize":0,"description":"x".repeat(400),"stripMetadata":false});
    Mock::given(method("GET"))
        .and(path("/v1/storage/buckets"))
        .respond_with(ok(json!({"total":80,"buckets":vec![item.clone();80]})))
        .mount(&api)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/storage/buckets"))
        .respond_with(move |r: &Request| {
            if r.body_json::<V>().unwrap()["bucketId"] == "schema-drift" {
                ok(json!({"$id":"created","name":["unexpected"],"secret":"mask-this-value"}))
            } else {
                ok(item.clone())
            }
        })
        .expect(2)
        .mount(&api)
        .await;
    let mut session = with_key(&api).await;
    let tools = session.request("tools/list", json!({})).await;
    check_instructions(&session.instructions, &tools, false);
    assert!(session.instructions.contains("APPWRITE_PROJECT_ID"));
    assert!(session.instructions.contains("APPWRITE_ENVIRONMENT_ID"));
    let read = session
        .call("call_tool", json!({"tool_name":"storage_list_buckets"}))
        .await;
    let uri = text(&read)
        .split_once("stored at ")
        .unwrap()
        .1
        .split_once(". Use")
        .unwrap()
        .0;
    let stored = session.request("resources/read", json!({"uri":uri})).await;
    let content: V = serde_json::from_str(stored["contents"][0]["text"].as_str().unwrap()).unwrap();
    let data: V = serde_json::from_str(content[0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(data["buckets"].as_array().unwrap().len(), 80);
    // A second large result from the same tool must not reuse the first
    // resource's name: clients that derive tool names from resource names
    // drop both entries when two resources share a name.
    let second = session
        .call("call_tool", json!({"tool_name":"storage_list_buckets"}))
        .await;
    assert!(text(&second).contains("stored at "), "{}", text(&second));
    let listed = session.request("resources/list", json!({})).await;
    let stored_names: Vec<&str> = listed["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| {
            r["uri"]
                .as_str()
                .is_some_and(|u| u.starts_with("appwrite://operator/results/"))
        })
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(stored_names.len(), 2, "{listed}");
    let unique: std::collections::HashSet<&str> = stored_names.iter().copied().collect();
    assert_eq!(
        unique.len(),
        stored_names.len(),
        "stored result names collide: {stored_names:?}"
    );

    let create = |id: &str| {
        json!({"tool_name":"storage_create_bucket","confirm_write":true,
        "reason":"Exercise local fixture","arguments":{"bucket_id":id,"name":"Example"}})
    };
    let created = session.call("call_write_tool", create("example")).await;
    assert_ne!(created["isError"], true, "{}", text(&created));
    let refused = session
        .call("call_tool", json!({"tool_name":"storage_create_bucket"}))
        .await;
    assert_eq!(refused["isError"], true);
    let drift = session
        .call("call_write_tool", create("schema-drift"))
        .await;
    assert_ne!(drift["isError"], true);
    let warning = text(&drift);
    for marker in ["Do not retry", "created", "secretFingerprint"] {
        assert!(warning.contains(marker), "{warning}");
    }
    assert!(!warning.contains("mask-this-value"));
    session.finish().await;
    let requests = authenticated_requests(&api).await;
    let writes: Vec<_> = requests.iter().filter(|r| r.method == "POST").collect();
    assert_eq!(writes.len(), 2);
    for (r, id) in writes.iter().zip(["example", "schema-drift"]) {
        assert_eq!(r.headers["x-appwrite-reason"], "Exercise%20local%20fixture");
        assert_eq!(
            r.body_json::<V>().unwrap(),
            json!({"bucketId":id,"name":"Example"})
        );
    }
}

#[tokio::test]
async fn projections_and_model_scoped_redaction() {
    let api = MockServer::start().await;
    let selected = json!({"code":"product-code","uri":"catalog://item","secret":"ordinary-column"});
    let row = selected.clone();
    let user = json!({"$id":"a","password":"fixture-only","prefs":{"code":"visible"},
        "unmodelled":{"kept":1,"apiSecret":"fixture-only"}});
    let respond = move |r: &Request| match r.url.path() {
        "/v1/users" => ok(json!({"total":1,"users":[user]})),
        "/v1/tablesdb/db/tables/table/rows"
            if r.url.query().unwrap_or_default().contains("select") =>
        {
            ok(json!({"rows":[row]}))
        }
        "/v1/tablesdb/db/tables/table/rows/one" => {
            let mut data = row.clone();
            if !r.url.query().unwrap_or_default().contains("select") {
                data["$id"] = json!("one");
            }
            ok(data)
        }
        _ => ResponseTemplate::new(404),
    };
    Mock::given(any()).respond_with(respond).mount(&api).await;
    let mut session = with_key(&api).await;
    let select = json!({"method":"select","values":["code","uri","secret"]});
    let mut args = json!({"database_id":"db","table_id":"table","row_id":"one"});
    args["queries"] = json!([select.to_string()]);
    assert_eq!(
        session.read("tables_db_get_row", args.clone(), false).await,
        selected
    );
    args.as_object_mut().unwrap().remove("queries");
    let full = session.read("tables_db_get_row", args, false).await;
    for (key, value) in selected.as_object().unwrap() {
        assert_eq!(full[key], *value);
    }
    let list = json!({"database_id":"db","table_id":"table","queries":[select]});
    assert_eq!(
        session.read("tables_db_list_rows", list, false).await,
        json!({"rows":[selected]})
    );
    let users = session.read("users_list", json!({}), false).await;
    let user = &users["users"][0];
    assert_eq!(user["password"], "[redacted]");
    assert!(
        regex::Regex::new("^sha256:[a-f0-9]{12}$")
            .unwrap()
            .is_match(user["passwordFingerprint"].as_str().unwrap())
    );
    assert_eq!(user["prefs"]["code"], "visible");
    assert_eq!(
        user["unmodelled"],
        json!({"kept":1,"apiSecret":"[redacted]","apiSecretFingerprint":user["unmodelled"]["apiSecretFingerprint"]})
    );
    let revealed = session.read("users_list", json!({}), true).await;
    assert_eq!(revealed["users"][0]["password"], "fixture-only");
    assert_eq!(
        revealed["users"][0]["unmodelled"],
        json!({"kept":1,"apiSecret":"fixture-only"})
    );
    session.finish().await;
    authenticated_requests(&api).await;
}

#[tokio::test]
async fn zero_expiry_claim_and_confirmed_removal() {
    use std::sync::{Arc, Mutex};
    let api = MockServer::start().await;
    let endpoint = format!("{}/v1", api.uri());
    let mut empty = Session::start(server(&endpoint)).await;
    let tools = empty.request("tools/list", json!({})).await;
    check_instructions(&empty.instructions, &tools, false);
    empty.check_no_skill(json!({})).await;
    let (setup, _) = empty
        .instructions
        .split_once("appwrite_get_context")
        .unwrap();
    assert!(setup.contains("appwrite_create_zero_project"));
    for required in [
        "claimLink",
        "previewLink",
        "appwrite_extend_zero_project",
        "appwrite_delete_zero_project",
        "confirm=true",
    ] {
        assert!(empty.instructions.contains(required), "missing {required}");
    }
    empty.finish().await;

    // Modern stdio starts with discovery. Loading the skill needs no Zero project.
    let mut modern = Session::spawn(server(&endpoint));
    modern.check_skill().await;
    let listed = modern
        .request("tools/list", json!({"_meta":request_meta(json!({}))}))
        .await;
    assert_eq!(listed["tools"], tools["tools"]);
    modern.finish().await;
    assert!(api.received_requests().await.unwrap().is_empty());

    // The longest combination includes docs search and all deprecated flags.
    let flags = "--tablesdb --users --teams --storage --functions --messaging --locale --avatars --sites --databases --all";
    let mut cmd = server(&endpoint);
    cmd.args(flags.split_whitespace())
        .env("OPENAI_API_KEY", "fixture")
        .env("OPENAI_BASE_URL", &endpoint);
    let error = Arc::new(Mutex::new("project_key_expired"));
    let current = error.clone();
    let create = |remaining: u8| {
        ResponseTemplate::new(201).set_body_json(json!({
        "$id":"example","projectId":"demo","secret":"fixture","apiKey":"fixture-key",
        "endpoint":endpoint,"extensionsRemaining":remaining,"expiresAt":"2030-01-01","claimBy":"2030-01-02"
    }))
    };
    for remaining in [1, 0] {
        Mock::given(method("POST"))
            .and(path("/v1/zero"))
            .respond_with(create(remaining))
            .up_to_n_times(1)
            .expect(1)
            .mount(&api)
            .await;
    }
    Mock::given(path("/v1/zero/example"))
        .and(wiremock::matchers::query_param("secret", "fixture"))
        .respond_with(ok(json!({"status":"active"})))
        .up_to_n_times(2)
        .expect(2)
        .mount(&api)
        .await;
    Mock::given(path("/v1/zero/example"))
        .and(wiremock::matchers::query_param("secret", "fixture"))
        .respond_with(ResponseTemplate::new(404).set_body_json(json!({"type":"zero_not_found"})))
        .expect(1)
        .mount(&api)
        .await;
    let failure = move |_: &Request| {
        let kind = *current.lock().unwrap();
        let code = if kind == "general_unknown" { 500 } else { 401 };
        ResponseTemplate::new(code)
            .set_body_json(json!({"code":code,"type":kind,"message":"request failed"}))
    };
    for (route, count) in [
        ("/v1/storage/buckets", 6),
        ("/v1/storage/buckets/album/files/image/download", 3),
        ("/v1/storage/buckets/album/files/image/preview", 2),
    ] {
        Mock::given(path(route))
            .and(wiremock::matchers::header("x-appwrite-project", "demo"))
            .respond_with(failure.clone())
            .expect(count)
            .mount(&api)
            .await;
    }
    Mock::given(path("/v1/storage/buckets/album"))
        .respond_with(ok(
            json!({"$id":"album","name":"Photos","transformations":true}),
        ))
        .mount(&api)
        .await;
    let image = json!({"$id":"image","name":"photo.webp","mimeType":"image/webp"});
    let slow = json!({"$id":"slow","name":"slow.webp","mimeType":"image/webp"});
    // The first view must return recovery guidance without waiting for its other preview.
    Mock::given(path("/v1/storage/buckets/album/files"))
        .respond_with(ok(json!({"total":2,"files":[slow, image]})))
        .up_to_n_times(1)
        .mount(&api)
        .await;
    Mock::given(path("/v1/storage/buckets/album/files/slow/preview"))
        .respond_with(ResponseTemplate::new(404).set_delay(Duration::from_secs(30)))
        .mount(&api)
        .await;
    Mock::given(path("/v1/storage/buckets/album/files"))
        .respond_with(ok(json!({"total":1,"files":[image]})))
        .mount(&api)
        .await;
    let caps = json!({"extensions":{"io.modelcontextprotocol/ui":{}}});
    let mut session = Session::start_with_capabilities(cmd, caps).await;
    let tools = session.request("tools/list", json!({})).await;
    assert!(session.instructions.chars().count() <= 4096);
    let (notice, instructions) = session.instructions.split_once("\n\n").unwrap();
    assert!(notice.contains(flags));
    check_instructions(instructions, &tools, true);
    assert_ne!(
        session.call("create_zero_project", json!({})).await["isError"],
        true
    );
    let download = json!({"tool_name":"storage_get_file_download","arguments":{"bucket_id":"album","file_id":"image"}});
    let view = json!({"view":"files","bucket_id":"album","thumbnails":true});
    let guidance = session.buckets_error().await;
    assert!(guidance.contains("appwrite_extend_zero_project"));
    let write = json!({"tool_name":"storage_create_bucket","confirm_write":true,
        "reason":"Exercise local fixture","arguments":{"bucket_id":"example","name":"Example"}});
    for (name, args) in [
        ("call_tool", download.clone()),
        ("call_write_tool", write),
        ("show", view.clone()),
    ] {
        let result = session.call(name, args).await;
        assert_eq!(result["isError"], true, "{result}");
        assert_eq!(text(&result), guidance, "{name}");
    }
    *error.lock().unwrap() = "file_not_found";
    let files = session.call("show", view).await;
    assert_ne!(files["isError"], true, "{files}");
    let file = &files["structuredContent"]["files"][0];
    assert_eq!(file["id"], "image");
    assert_eq!(file.get("thumbnail"), Some(&V::Null));
    *error.lock().unwrap() = "zero_expired";
    assert!(session.buckets_error().await.contains("claimLink"));
    *error.lock().unwrap() = "general_unknown";
    let sdk_error = session.buckets_error().await;
    let ordinary = session.call("call_tool", download.clone()).await;
    assert_eq!(text(&ordinary), sdk_error);
    assert_eq!(ordinary["isError"], true);
    assert_eq!(
        text(&ordinary),
        "Appwrite request failed (code=500, type=general_unknown): request failed"
    );
    *error.lock().unwrap() = "project_not_found";
    assert!(
        session
            .buckets_error()
            .await
            .contains("APPWRITE_PROJECT_ID and APPWRITE_API_KEY")
    );
    assert!(
        session
            .buckets_error()
            .await
            .contains("appwrite_create_zero_project")
    );
    assert_ne!(
        session.call("create_zero_project", json!({})).await["isError"],
        true
    );
    *error.lock().unwrap() = "zero_expired";
    let claim = session.buckets_error().await;
    assert!(claim.contains("cannot be extended again"));
    let result = session.call("call_tool", download).await;
    assert_eq!(result["isError"], true);
    assert_eq!(text(&result), claim);
    session.finish().await;
}

#[tokio::test]
async fn argument_aliases_integer_precision_and_archive_types() {
    let api = MockServer::start().await;
    Mock::given(path("/v1/tablesdb"))
        .respond_with(ok(json!({})))
        .mount(&api)
        .await;
    Mock::given(path("/v1/storage/buckets/album"))
        .respond_with(ok(json!({"$id":"album"})))
        .expect(2)
        .mount(&api)
        .await;
    let size = 9_007_199_254_740_993_u64;
    Mock::given(path("/v1/storage/buckets/album/files/file"))
        .respond_with(ok(
            json!({"$id":"file","sizeOriginal":size,"chunksTotal":3}),
        ))
        .mount(&api)
        .await;
    let mut cmd = server(&format!("{}/v1", api.uri()));
    cmd.env("APPWRITE_PROJECT_ID", "fixture-project")
        .env("APPWRITE_API_KEY", "fixture")
        .env("OPENAI_API_KEY", "fixture")
        .env("OPENAI_BASE_URL", api.uri())
        .env("APPWRITE_ENVIRONMENT_ID", "qa");
    let mut session = Session::start(cmd).await;
    session.check_no_skill(json!({})).await;
    let mut legacy = request_meta(json!({}));
    legacy["io.modelcontextprotocol/protocolVersion"] = json!("2025-11-25");
    session.check_no_skill(json!({"_meta":legacy})).await;
    session.check_skill().await;
    sites::check(&api, &mut session).await;
    let mut deletion = json!({
        "_meta":request_meta(json!({"elicitation":{"form":{}}})),
        "name":"appwrite_call_write_tool",
        "arguments":{
            "tool_name":"tables_db_delete_index","confirm_write":true,
            "reason":"Remove the obsolete index",
            "arguments":{"database_id":"shop","table_id":"orders","key":"by_customer"}
        }
    });
    let approval = session.request("tools/call", deletion.clone()).await;
    assert_eq!(approval["resultType"], "input_required");
    assert_eq!(
        approval["inputRequests"]["confirm"]["params"]["mode"],
        "form"
    );
    deletion["inputResponses"] = json!({"confirm":{"action":"decline"}});
    let refused = session.request("tools/call", deletion).await;
    assert_eq!(refused["isError"], true);
    assert!(
        api.received_requests()
            .await
            .unwrap()
            .iter()
            .all(|r| r.method != "DELETE")
    );
    let tools = session.request("tools/list", json!({})).await;
    check_instructions(&session.instructions, &tools, true);
    for args in [
        json!({"bucketID":"album"}),
        json!({"bucketId":"album","bucket_id":"album"}),
    ] {
        assert_eq!(
            session.read("storage_get_bucket", args, false).await["$id"],
            "album"
        );
    }
    let conflict = session
        .call(
            "call_tool",
            json!({"tool_name":"storage_get_bucket",
        "arguments":{"bucketId":"album","bucket_id":"other"}}),
        )
        .await;
    assert_eq!(conflict["isError"], true);
    assert!(text(&conflict).contains("Conflicting"));
    let file = session
        .read(
            "storage_get_file",
            json!({"bucket_id":"album","file_id":"file"}),
            false,
        )
        .await;
    assert_eq!(file["sizeOriginal"].as_u64(), Some(size));
    assert_eq!(file["chunksTotal"].as_u64(), Some(3));

    for (id, magic) in [
        ("zip", b"PK\x03\x04".as_slice()),
        ("gzip", b"\x1f\x8b".as_slice()),
    ] {
        Mock::given(path(format!(
            "/v1/storage/buckets/album/files/{id}/download"
        )))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(magic))
        .expect(1)
        .mount(&api)
        .await;
        let result = session
            .call(
                "call_tool",
                json!({"tool_name":"storage_get_file_download",
            "arguments":{"bucket_id":"album","file_id":id}}),
            )
            .await;
        let uri = text(&result)
            .split_once("stored at ")
            .unwrap()
            .1
            .split_once(". Content")
            .unwrap()
            .0;
        let stored = session.request("resources/read", json!({"uri":uri})).await;
        let content: V =
            serde_json::from_str(stored["contents"][0]["text"].as_str().unwrap()).unwrap();
        assert_eq!(
            content[0]["resource"]["mimeType"],
            format!("application/{id}")
        );
    }
    session.finish().await;
    for request in authenticated_requests(&api).await {
        assert_eq!(request.headers["x-appwrite-environment"], "qa");
    }
}

mod sites;

#[path = "../integration/storage.rs"]
mod storage;
