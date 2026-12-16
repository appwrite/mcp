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

fn check_skill(discovery: &V, list: &V, get: &V, read: &V) {
    let caps = &discovery["capabilities"];
    assert!(caps["resources"].is_object());
    assert!(caps["extensions"]["io.modelcontextprotocol/ui"].is_object());
    assert_eq!(caps["extensions"][SKILLS], json!({}));
    for reply in [list, get, read] {
        assert_eq!(reply["resultType"], "complete");
        assert_eq!(reply["ttlMs"], 300_000);
        assert_eq!(reply["cacheScope"], "private");
        assert_eq!(
            reply["_meta"]["io.modelcontextprotocol/serverInfo"],
            discovery["_meta"]["io.modelcontextprotocol/serverInfo"]
        );
    }

    let skill = &get["skill"];
    assert_eq!(list["skills"], json!([skill]));
    assert!(list.get("nextCursor").is_none());
    assert_eq!(skill["uri"], SKILL_URI);
    assert_eq!(skill["frontmatter"]["name"], "tablesdb-schema");
    let markdown =
        include_str!("../../src/mcp_server_appwrite/assets/skills/tablesdb-schema/SKILL.md");
    let description = skill["frontmatter"]["description"].as_str().unwrap();
    assert!(!description.is_empty());
    assert!(
        markdown
            .lines()
            .any(|line| line == format!("description: {description}"))
    );
    assert_eq!(
        read["contents"],
        json!([{
            "uri":SKILL_URI, "mimeType":"text/markdown", "text":markdown
        }])
    );
    assert_eq!(
        skill["resources"],
        json!([{
            "uri":SKILL_URI, "size":markdown.len(),
            "digest":rmcp::model::sha256_digest(markdown.as_bytes())
        }])
    );
}

// Follow the skill's exact-name lookup on each transport's own catalog.
async fn check_skill_operations(read: &V, mut search: impl AsyncFnMut(V) -> V) {
    let markdown = read["contents"][0]["text"].as_str().unwrap();
    let operations = regex::Regex::new(r"\btables_db_\w+\b").unwrap();
    for operation in operations.find_iter(markdown) {
        let name = operation.as_str();
        let result = search(json!({
            "query": name, "service_hints": ["tables_db"], "limit": 1, "include_mutating": true
        }))
        .await;
        assert!(
            text(&result).contains(&format!("tool={name} ")),
            "skill operation {name} did not resolve: {}",
            text(&result)
        );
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
