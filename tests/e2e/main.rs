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
