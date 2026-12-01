# Self-hosted Appwrite

Running your own Appwrite instance? Run the MCP server locally over `stdio` and
authenticate with a project API key instead of OAuth.

The local API-key catalog is intentionally smaller than the hosted OAuth catalog:
it exposes 740 project-key-compatible methods across 29 services. DocumentsDB,
VectorsDB, and text embeddings are available, but console control-plane services
such as organizations, domains, projects, billing, migrations, dedicated
databases, usage administration, VCS administration, and WAF administration are
hidden because project API keys cannot authenticate those routes.

## Setup

1. In your Appwrite Console, create a project API key with the scopes you want the
   server to use.
2. Add the server to your client using the config below, replacing the
   placeholders:
   - `<YOUR_PROJECT_ID>` — your Appwrite project ID.
   - `<YOUR_API_KEY>` — the API key you just created.
   - `<YOUR_APPWRITE_DOMAIN>` — your instance domain, e.g. `localhost:9501` for a
     local Docker setup.

Self-hosted runs use `uvx`, so make sure [`uv`](https://docs.astral.sh/uv/) is
installed and on your `PATH`. `stdio` is the default transport for the package
command. The server validates the endpoint, project ID, API key, and at least one
supported service at startup, and fails before accepting tool calls if anything is
wrong.

If your MCP client reports a reconnect failure such as Cursor `-32000`, the stdio
process exited before the handshake — usually bad credentials, a wrong endpoint, or
an API key missing every readable scope the startup probe tries (`tables_db`,
`users`, `teams`, …). Run the same command in a terminal to see the real error:

```bash
APPWRITE_PROJECT_ID=<YOUR_PROJECT_ID> \
APPWRITE_API_KEY=<YOUR_API_KEY> \
APPWRITE_ENDPOINT=http://localhost:9501/v1 \
uvx mcp-server-appwrite
```

For a local Docker Appwrite instance the endpoint is typically
`http://localhost:9501/v1` (HTTP, not HTTPS). The value must be the API base
(`…/v1`), not the Console URL.

## No account: Appwrite Zero

Start the server with neither `APPWRITE_PROJECT_ID` nor `APPWRITE_API_KEY` and
it boots in Zero mode. The agent calls `appwrite_create_zero_project` to get a
temporary project (endpoint, project ID and an API key valid for 60 minutes),
and the other tools then operate on it. Open the returned `claimLink` and sign in
to keep the project; an unclaimed one is deleted.
Until then its Sites and function domains are public under a "Powered by
Appwrite Zero" banner. Deployment preview domains open through the returned
`previewLink`, with `<domain>` replaced by the preview domain.

The claim code and the preview access token never reach the agent: anyone with
the claim code can claim the project. `claimLink` and `previewLink` point at a
server on `127.0.0.1` that this MCP server starts, which redirects them to the
claim page and the preview with the access token. They work only on this
machine, while the MCP server runs; `appwrite_get_zero_project` returns
`claimLink` again.

The project is created in the nearest Appwrite Cloud region; pass `region`
(`fra`, `nyc`, `sfo`, `sgp`, `syd`, `tor`) to pick one. `region` needs the
default endpoint, so it is refused when `APPWRITE_ENDPOINT` points elsewhere.

```bash
claude mcp add appwrite -- uvx mcp-server-appwrite
```

## Project environments

On Appwrite Cloud, a project can have environments (for example `staging`).
To point a local server at one, keep `APPWRITE_PROJECT_ID` set to the ID of
the project it belongs to and add the environment's ID:

```bash
APPWRITE_PROJECT_ID=<YOUR_PROJECT_ID> \
APPWRITE_ENVIRONMENT_ID=staging \
APPWRITE_API_KEY=<YOUR_API_KEY> \
uvx mcp-server-appwrite
```

Every request then carries `X-Appwrite-Environment: staging` next to the
project's ID. The environment is fixed for the server's lifetime: a tool call
that names another `environment_id` is refused rather than run in this one.
Run one server per environment you want the agent to reach.

## Reasons on writes

Every write the agent makes through `appwrite_call_write_tool` carries a
one-line `reason`, which Appwrite records on the project's audit log
(`X-Appwrite-Reason`). Self-hosted Appwrite versions that predate the header
ignore it.

## Connect your client

<details open>
<summary><b>Claude Code</b></summary>

```bash
claude mcp add appwrite \
  --env APPWRITE_PROJECT_ID=<YOUR_PROJECT_ID> \
  --env APPWRITE_API_KEY=<YOUR_API_KEY> \
  --env APPWRITE_ENDPOINT=https://<YOUR_APPWRITE_DOMAIN>/v1 \
  -- uvx mcp-server-appwrite
```

</details>

<details>
<summary><b>Claude Desktop</b></summary>

Edit your config via **Settings → Developer → Edit Config**
(`~/Library/Application Support/Claude/claude_desktop_config.json` on macOS,
`%APPDATA%\Claude\claude_desktop_config.json` on Windows), then fully restart the
app.

```json
{
  "mcpServers": {
    "appwrite": {
      "command": "uvx",
      "args": ["mcp-server-appwrite"],
      "env": {
        "APPWRITE_PROJECT_ID": "<YOUR_PROJECT_ID>",
        "APPWRITE_API_KEY": "<YOUR_API_KEY>",
        "APPWRITE_ENDPOINT": "https://<YOUR_APPWRITE_DOMAIN>/v1"
      }
    }
  }
}
```

</details>

<details>
<summary><b>Cursor</b></summary>

Edit `~/.cursor/mcp.json` (global) or `.cursor/mcp.json` (project).

```json
{
  "mcpServers": {
    "appwrite": {
      "command": "uvx",
      "args": ["mcp-server-appwrite"],
      "env": {
        "APPWRITE_PROJECT_ID": "<YOUR_PROJECT_ID>",
        "APPWRITE_API_KEY": "<YOUR_API_KEY>",
        "APPWRITE_ENDPOINT": "https://<YOUR_APPWRITE_DOMAIN>/v1"
      }
    }
  }
}
```

</details>

<details>
<summary><b>VS Code</b> (GitHub Copilot)</summary>

Edit `.vscode/mcp.json` (workspace) or your user configuration via the Command
Palette → **MCP: Open User Configuration**.

```json
{
  "servers": {
    "appwrite": {
      "type": "stdio",
      "command": "uvx",
      "args": ["mcp-server-appwrite"],
      "env": {
        "APPWRITE_PROJECT_ID": "<YOUR_PROJECT_ID>",
        "APPWRITE_API_KEY": "<YOUR_API_KEY>",
        "APPWRITE_ENDPOINT": "https://<YOUR_APPWRITE_DOMAIN>/v1"
      }
    }
  }
}
```

</details>

<details>
<summary><b>Codex</b></summary>

Edit `~/.codex/config.toml`.

```toml
[mcp_servers.appwrite]
command = "uvx"
args = ["mcp-server-appwrite"]

[mcp_servers.appwrite.env]
APPWRITE_PROJECT_ID = "<YOUR_PROJECT_ID>"
APPWRITE_API_KEY = "<YOUR_API_KEY>"
APPWRITE_ENDPOINT = "https://<YOUR_APPWRITE_DOMAIN>/v1"
```

</details>

<details>
<summary><b>OpenCode</b></summary>

Edit `opencode.json` (project) or `~/.config/opencode/opencode.json` (global).

```json
{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "appwrite": {
      "type": "local",
      "command": ["uvx", "mcp-server-appwrite"],
      "enabled": true,
      "environment": {
        "APPWRITE_PROJECT_ID": "<YOUR_PROJECT_ID>",
        "APPWRITE_API_KEY": "<YOUR_API_KEY>",
        "APPWRITE_ENDPOINT": "https://<YOUR_APPWRITE_DOMAIN>/v1"
      }
    }
  }
}
```

</details>

<details>
<summary><b>Windsurf</b></summary>

Edit `~/.codeium/windsurf/mcp_config.json`.

```json
{
  "mcpServers": {
    "appwrite": {
      "command": "uvx",
      "args": ["mcp-server-appwrite"],
      "env": {
        "APPWRITE_PROJECT_ID": "<YOUR_PROJECT_ID>",
        "APPWRITE_API_KEY": "<YOUR_API_KEY>",
        "APPWRITE_ENDPOINT": "https://<YOUR_APPWRITE_DOMAIN>/v1"
      }
    }
  }
}
```

</details>
