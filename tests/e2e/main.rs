//! Exercise the packaged server entry point using loopback fixtures, except for the ignored live smoke test.
mod hosted;
mod stdio;

use serde_json::{Value as V, json};
use tokio::process::Command;
use wiremock::ResponseTemplate;

const VERSION: &str = "2026-07-28";
const SKILLS: &str = "io.modelcontextprotocol/skills";
const SKILL_URI: &str = "skill://tablesdb-schema/SKILL.md";

fn request_meta(capabilities: V) -> V {
    json!({
        "io.modelcontextprotocol/protocolVersion":VERSION,
        "io.modelcontextprotocol/clientInfo":{"name":"fixture","version":"1"},
        "io.modelcontextprotocol/clientCapabilities":capabilities
    })
}

async fn check_skills(discovery: &V, mut rpc: impl AsyncFnMut(&'static str, V) -> V) {
    let caps = &discovery["capabilities"];
    assert!(caps["resources"].is_object());
    assert!(caps["extensions"]["io.modelcontextprotocol/ui"].is_object());
    assert_eq!(caps["extensions"][SKILLS], json!({}));

    let expected = [
        (
            "tablesdb-schema",
            include_str!("../../src/mcp_server_appwrite/assets/skills/tablesdb-schema/SKILL.md"),
        ),
        (
            "create-site",
            include_str!("../../src/mcp_server_appwrite/assets/skills/create-site/SKILL.md"),
        ),
    ];
    let list = rpc("skills/list", json!({})).await;
    assert!(list.get("nextCursor").is_none());
    let skills = list["skills"].as_array().unwrap();
    assert_eq!(skills.len(), expected.len());

    let catalog = rpc(
        "resources/read",
        json!({"uri":"appwrite://operator/catalog"}),
    )
    .await;
    let entries: Vec<V> =
        serde_json::from_str(catalog["contents"][0]["text"].as_str().unwrap()).unwrap();
    let create = entries
        .iter()
        .find(|entry| entry["tool_name"] == "sites_create")
        .unwrap();
    assert_eq!(create["parameters"]["analytics"], "boolean");
    assert!(
        !create["required"]
            .as_array()
            .unwrap()
            .iter()
            .any(|key| key == "analytics")
    );

    let operations = regex::Regex::new(r"\b(tables_db|sites)_\w+\b").unwrap();
    for (name, markdown) in expected {
        let skill = skills
            .iter()
            .find(|s| s["frontmatter"]["name"] == name)
            .unwrap();
        let uri = &skill["uri"];
        assert_eq!(uri, &format!("skill://{name}/SKILL.md"));
        // A client can read the resource straight from the listed manifest.
        let read = rpc("resources/read", json!({"uri":uri})).await;
        let get = rpc("skills/get", json!({"uri":uri})).await;
        assert_eq!(&get["skill"], skill);
        for reply in [&list, &get, &read] {
            assert_eq!(reply["resultType"], "complete");
            assert_eq!(reply["ttlMs"], 300_000);
            assert_eq!(reply["cacheScope"], "private");
            assert_eq!(
                reply["_meta"]["io.modelcontextprotocol/serverInfo"],
                discovery["_meta"]["io.modelcontextprotocol/serverInfo"]
            );
        }
        let description = skill["frontmatter"]["description"].as_str().unwrap();
        assert!(!description.is_empty());
        assert!(
            markdown
                .lines()
                .any(|line| line == format!("description: {description}"))
        );
        assert_eq!(
            read["contents"],
            json!([{"uri":uri, "mimeType":"text/markdown", "text":markdown}])
        );
        assert_eq!(
            skill["resources"],
            json!([{
                "uri":uri, "size":markdown.len(),
                "digest":rmcp::model::sha256_digest(markdown.as_bytes())
            }])
        );

        // Resolve every operation in the skill against this transport's catalog.
        for operation in operations.captures_iter(markdown) {
            let name = &operation[0];
            let result = rpc("tools/call", json!({
                "name":"appwrite_search_tools", "arguments":{
                    "query":name, "service_hints":[&operation[1]], "limit":1, "include_mutating":true
                }
            })).await;
            assert!(
                text(&result).contains(&format!("tool={name} ")),
                "skill operation {name} did not resolve: {}",
                text(&result)
            );
            if name == "sites_create" {
                assert!(text(&result).contains("analytics (boolean, optional)"));
            }
        }
    }
}

fn server(endpoint: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mcp-server-appwrite"));
    cmd.env_clear();
    // cargo-llvm-cov also instruments the child server.
    if let Some(profile) = std::env::var_os("LLVM_PROFILE_FILE") {
        cmd.env("LLVM_PROFILE_FILE", profile);
    }
    cmd.env("PYTHON_DOTENV_DISABLED", "1")
        .env("APPWRITE_ENDPOINT", endpoint)
        .kill_on_drop(true);
    cmd
}

fn ok(body: V) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_json(body)
}

fn text(result: &V) -> &str {
    result["content"][0]["text"]
        .as_str()
        .expect("text response")
}

fn check_instructions(instructions: &str, list: &V, docs: bool) {
    let tools = list["tools"].as_array().unwrap();
    let offers = |name: &str| tools.iter().any(|tool| tool["name"] == name);
    assert_eq!(offers("appwrite_search_docs"), docs);
    assert_eq!(instructions.contains("appwrite_search_docs"), docs);
    for name in regex::Regex::new(r"\bappwrite_\w+\b")
        .unwrap()
        .find_iter(instructions)
    {
        assert!(offers(name.as_str()), "unavailable tool {}", name.as_str());
    }

    let prefix: String = instructions.chars().take(1024).collect();
    for required in [
        "appwrite_get_context",
        "appwrite_search_tools",
        "appwrite_call_tool",
        "appwrite_call_write_tool",
        "confirm_write=true",
        "reason",
    ] {
        assert!(
            prefix.contains(required),
            "missing {required} in first 1,024 characters"
        );
    }
}
