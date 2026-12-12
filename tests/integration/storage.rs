//! Live operator smoke test. Use a dedicated test project with storage permissions.
use super::*;
use futures_util::FutureExt;
use std::{env, panic::AssertUnwindSafe};

async fn write(session: &mut Session, tool: &str, arguments: V) -> V {
    session
        .call(
            "call_write_tool",
            json!({
                "tool_name":tool, "arguments":arguments, "confirm_write":true,
                "reason":"Run Appwrite MCP storage integration test"
            }),
        )
        .await
}

#[tokio::test]
#[ignore = "creates and deletes a unique bucket in the configured integration project"]
async fn live_storage() {
    let endpoint = env::var("APPWRITE_ENDPOINT").expect("APPWRITE_ENDPOINT");
    let project = env::var("APPWRITE_PROJECT_ID").expect("APPWRITE_PROJECT_ID");
    let key = env::var("APPWRITE_API_KEY").expect("APPWRITE_API_KEY");
    assert!(!project.is_empty() && !key.is_empty() && !endpoint.is_empty());
    exercise(&endpoint, &project, &key).await;
}

async fn exercise(endpoint: &str, project: &str, key: &str) {
    let mut cmd = server(endpoint);
    cmd.env("APPWRITE_PROJECT_ID", project)
        .env("APPWRITE_API_KEY", key);
    let mut session = Session::start(cmd).await;
    let bucket = format!("mcp-{}", uuid::Uuid::new_v4().simple());
    let file = json!({"bucket_id":bucket,"file_id":"fixture"});
    let created = write(
        &mut session,
        "storage_create_bucket",
        json!({"bucket_id":bucket,"name":"MCP storage smoke test"}),
    )
    .await;
    assert_ne!(created["isError"], true, "bucket creation failed");
    // Cleanup must still work when the server exits or an assertion fails.
    let outcome = AssertUnwindSafe(async {
        let doc = session
            .read("storage_get_bucket", json!({"bucket_id":bucket}), false)
            .await;
        assert_eq!(doc["$id"], bucket);
        let mut upload = file.clone();
        upload["file"] = json!({"filename":"sample.txt","content":"hello from MCP"});
        let created = write(&mut session, "storage_create_file", upload).await;
        assert_ne!(created["isError"], true, "file upload failed");
        let doc = session.read("storage_get_file", file.clone(), false).await;
        assert_eq!(doc["sizeOriginal"], 14);
        let deleted = write(&mut session, "storage_delete_file", file).await;
        assert_ne!(deleted["isError"], true, "file deletion failed");
    })
    .catch_unwind()
    .await;
    let client = appwrite_console::Client::new()
        .set_endpoint(endpoint)
        .set_project(project)
        .set_key(key);
    let storage = appwrite_console::services::Storage::new(&client);
    if outcome.is_err() {
        let _ = storage.delete_file(&bucket, "fixture").await;
    }
    assert!(
        storage.delete_bucket(&bucket).await.is_ok(),
        "failed to clean up bucket {bucket}"
    );
    if let Err(panic) = outcome {
        std::panic::resume_unwind(panic);
    }
    session.finish().await;
}

// Keep the full smoke flow runnable in pull requests without live credentials.
#[tokio::test]
async fn multipart_storage_fixture() {
    let api = MockServer::start().await;
    Mock::given(any())
        .respond_with(|r: &Request| {
            let path = r.url.path();
            if path == "/v1/tablesdb" {
                return ok(json!({}));
            }
            if r.method == "DELETE" {
                return ResponseTemplate::new(204);
            }
            if path.ends_with("/files") || path.ends_with("/files/fixture") {
                return ok(json!({"$id":"fixture","sizeOriginal":14}));
            }
            let id = if r.method == "POST" {
                r.body_json::<V>().unwrap()["bucketId"].clone()
            } else {
                json!(path.rsplit('/').next())
            };
            ok(json!({"$id":id,"name":"MCP storage smoke test"}))
        })
        .mount(&api)
        .await;
    exercise(&format!("{}/v1", api.uri()), "fixture-project", "fixture").await;
    let requests = authenticated_requests(&api).await;
    let upload = requests
        .iter()
        .find(|r| r.method == "POST" && r.url.path().ends_with("/files"))
        .unwrap();
    let body = String::from_utf8_lossy(&upload.body);
    assert!(
        body.contains("name=\"file\"")
            && body.contains("sample.txt")
            && body.contains("hello from MCP")
    );
    assert_eq!(requests.iter().filter(|r| r.method == "DELETE").count(), 2);
}
