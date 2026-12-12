//! Exercise the packaged server entry point using only loopback services.
mod hosted;
mod stdio;

use serde_json::{Value as V, json};
use tokio::process::Command;
use wiremock::ResponseTemplate;

fn server(endpoint: &str) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_mcp-server-appwrite"));
    cmd.env_clear()
        .env("PYTHON_DOTENV_DISABLED", "1")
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
