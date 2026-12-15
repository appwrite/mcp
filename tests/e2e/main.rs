//! Exercise the packaged server entry point using loopback fixtures, except for the ignored live smoke test.
mod hosted;
mod stdio;

use serde_json::{Value as V, json};
use tokio::process::Command;
use wiremock::ResponseTemplate;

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
