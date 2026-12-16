# Testing flags

A testing flag is an opt-in override for testers. It is off by default and is
not part of the supported configuration. Each one can be set as a CLI argument
or as an environment variable.

| CLI | Env | What it does |
| --- | --- | --- |
| `--console-url` | `MCP_CONSOLE_URL` | Send OAuth login/consent to an alternative Appwrite Console (HTTP transport only). |
| `--skills` | `MCP_SKILLS=true` | Offer the TablesDB schema skill over stdio and authenticated HTTP. |

MCP Events are not behind a flag: see [events.md](events.md#configuration).

### `--skills` — try the TablesDB workflow

The server operator can enable the [MCP Skills extension](https://modelcontextprotocol.io/extensions/skills/overview)
for clients using MCP 2026-07-28 or later. This serves one
[`tablesdb-schema` skill](../src/mcp_server_appwrite/assets/skills/tablesdb-schema/SKILL.md).
The client sees a description and can load the Markdown on demand. The
tool list, project permissions and write confirmations stay the same.

For stdio, add `--skills` to the server command. Project keys and Zero both
work. Discovery needs no project or docs search key. For local HTTP, run
`MCP_SKILLS=true docker compose up --build` and connect to `/` or `/mcp`
with OAuth. The public `/docs/mcp` endpoint never serves skills.

Start a new client session. With a connection named `appwrite`, try
`/appwrite:tablesdb-schema` or ask “In Shop staging, check if we need
an index for orders by customer. Show me the plan first.”

- In [Claude Code](https://code.claude.com/docs/en/mcp#use-skills-from-mcp-servers),
  check `/mcp` → **appwrite** → **View skills** in an eligible interactive
  session. Team and Enterprise accounts require admin enablement.
- In [VS Code](https://code.visualstudio.com/docs/agent-customization/agent-skills#_use-skills-from-an-mcp-server),
  use the Copilot harness with `chat.agentHost.mcpSkills.enabled` enabled.
- In [OpenCode](https://opencode.ai/docs/skills/#mcp-skills) 2.5.1, enable
  `experimental.mcp_skills` and look for `appwrite:tablesdb-schema`.

**Pilot review for [#183](https://github.com/appwrite/mcp/issues/183).**
The MCP maintainers will compare planning, repeat requests and target
selection with the flag off and on before enabling it on hosted Appwrite.
To roll back, remove the flag or set `MCP_SKILLS=false`, restart the server
and reconnect. Review the switch after staging trials. Remove it once the
rollout and rollback window end or the pilot is dropped.

### `--console-url` — test OAuth against a pre-release console

By default the Appwrite authorization server redirects users to the production
console (`cloud.appwrite.io/console`) for login and consent. This flag lets
testers run the whole OAuth flow through a different console deployment, for
example the new console at `new.appwrite.io`.

How it works: the MCP server advertises itself as the OAuth authorization
server and mirrors the real server's discovery document with one change — the
`authorization_endpoint` points at a local `/oauth2/authorize` proxy. The proxy
forwards each authorize request to the real Appwrite authorize endpoint
(keeping all upstream validation) and rewrites its consent redirect from the
default console to `<console-url>/oauth2/consent`. Token, registration, and
JWKS endpoints stay on the real authorization server, so token validation is
unchanged.

**Enable it:**

```bash
MCP_PUBLIC_URL=http://localhost:8000 \
  cargo run --locked --release -- --transport http --console-url https://new.appwrite.io
```

**Quick checks (no browser):**

```bash
# Protected resource metadata names this MCP server as the authorization server
curl -s http://localhost:8000/.well-known/oauth-protected-resource | jq .authorization_servers

# Mirrored discovery points the authorize step at the local proxy
curl -s http://localhost:8000/.well-known/oauth-authorization-server | jq .authorization_endpoint

# The authorize proxy rewrites the consent redirect to the override console
curl -sI "http://localhost:8000/oauth2/authorize?client_id=<id>&response_type=code&redirect_uri=<uri>&scope=openid" | grep -i location
```

**Full flow with an MCP client:**

```bash
claude mcp add --transport http appwrite-test http://localhost:8000/
```

Then run `/mcp` in Claude Code and authenticate — the browser should open the
override console's sign-in page, and after consent the client completes the
token exchange against the real authorization server.
