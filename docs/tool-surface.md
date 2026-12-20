# Tool surface

Use `tools/list` to see the tools available to your MCP client. To find an
Appwrite method, call `appwrite_search_tools` or read the full catalog for
your connection with `resources/read` at `appwrite://operator/catalog`.

```mermaid
flowchart LR
    M[Model] -->|calls| E

    subgraph E[Core tools]
        ST[appwrite_search_tools]
        C[appwrite_get_context]
        CT[appwrite_call_tool]
        WT[appwrite_call_write_tool]
    end

    ST -->|searches| CAT[Method catalog for this connection]
    C -->|requests context| API[Appwrite API]
    CT -->|reads| API
    WT -->|writes| API
```

## Exposed tools

| Tool | What it does |
| --- | --- |
| `appwrite_get_context` | Workspace summary. API key → project + readable service totals/samples. OAuth → also account, organization, discovered projects. A project in focus lists its environments; `environment_id` summarizes one of them instead. |
| `appwrite_search_tools` | Searches the internal catalog at runtime. |
| `appwrite_call_tool` | Runs a read catalog tool (`list`, `get`). |
| `appwrite_call_write_tool` | Runs every other catalog tool (create, update, delete, upsert, unknown verbs). Requires `confirm_write=true` and a `reason`. |
| `appwrite_search_docs` | Searches the [documentation](documentation-search.md) when `OPENAI_API_KEY` is set. |
| `appwrite_send_feedback` | Sends feedback about the MCP server to Appwrite over the hosted HTTP transport. |
| `appwrite_show` | Opens an interactive [MCP Apps view](apps.md) in a supported client. |
| `appwrite_view_write` | Lets the view perform a supported action with `confirm_write=true`. The reason is optional. |

## Zero mode

Leave both `APPWRITE_PROJECT_ID` and `APPWRITE_API_KEY` unset when starting
`stdio` to enable [Appwrite Zero](self-hosted.md#no-account-appwrite-zero).
You can search the catalog immediately. Create a project before requesting
context, calling project methods or opening a view.

| Tool | What it does |
| --- | --- |
| `appwrite_create_zero_project` | Creates a temporary project and selects it for this session. |
| `appwrite_get_zero_project` | Returns the project's status, `expiresAt`, `claimBy`, `claimLink` and `extensionsRemaining`. |
| `appwrite_extend_zero_project` | Adds an hour to the build window, up to `claimBy`. An expired window can resume with its data intact. |
| `appwrite_delete_zero_project` | Permanently deletes the project and its data. Requires `confirm=true`. |

## Behavior

- **Large outputs** are stored as an MCP resource and returned as preview text
  plus a resource URI.
- **Secrets** are redacted from results by default: every response field
  Appwrite's API spec marks `format: password` (API key and token secrets,
  webhook signing keys, password hashes, OAuth client secrets, MFA recovery
  codes, database passwords). A redacted string becomes `[redacted]` with a
  sibling `<field>Fingerprint` (a SHA-256 prefix) to tell secrets apart or check
  a stored copy, and a note names the redacted fields. `reveal_secrets=true` on
  `appwrite_call_tool` or `appwrite_call_write_tool` returns them in full, for
  when the user asks to see a secret.
- **Reads and writes** go through separate tools so each tool's annotations
  match every call it accepts: `appwrite_call_tool` is read-only and
  idempotent, `appwrite_call_write_tool` is destructive. Each search result
  names its `call_tool`, and calling a tool through the other one returns an
  error naming the right one.
- **Operator writes** through `appwrite_call_write_tool` require
  `confirm_write=true` and a one-line `reason` of at most 256 characters.
  The server sends the reason as `X-Appwrite-Reason`
  (percent-encoded like `encodeURIComponent`), and Appwrite records it on the
  project's audit log, shown in the Activity tab next to the change. A reason
  Appwrite would refuse (blank, too long, or with line breaks or other control
  characters) is refused before any request is made. Reads send no reason.
- **Environments**: `appwrite_call_tool`, `appwrite_call_write_tool`,
  `appwrite_get_context` and `appwrite_show` take an optional `environment_id`
  to act in one of a project's environments (Appwrite Cloud). It is sent as
  `X-Appwrite-Environment` together with the project's own ID in
  `X-Appwrite-Project`, since an environment's project ID is internal, and
  needs `project_id` on the hosted server. `appwrite_get_context` with
  `project_id` lists the project's environments (with the `project.read` scope;
  self-hosted Appwrite has none). Over stdio the environment is fixed by
  `APPWRITE_ENVIRONMENT_ID`, and a call naming another one is refused.
- **Annotations**: every exposed tool sets a `title` and all four hints
  (`readOnlyHint`, `destructiveHint`, `idempotentHint`, `openWorldHint`)
  explicitly, as the Anthropic and OpenAI connector directories require.
- **Target context** is included in search results as `context=console`,
  `context=organization`, or `context=project`. Hosted calls enforce the required
  top-level `organization_id` or `project_id` before making a request.
  Organization-scoped tools, organization and project management under
  `/organizations` and `/projects`, and OAuth project and organization discovery
  use the console project. They ignore an active top-level `project_id` and
  reject `environment_id`. To identify a project resource, pass its ID in
  `arguments.project_id`, for example with `projects_list_addons`.
- **Access** is still gated per-route by the scopes granted to the OAuth token.
- **Catalog selection** depends on the transport. Hosted OAuth includes
  console methods such as creating projects and managing domains.
  [API-key stdio](self-hosted.md) uses the project-key subset. Run the
  [catalog check](catalog.md) to see the method totals for both transports
  in your checkout.

### Web Analytics for new Sites

`sites_create` accepts an optional `analytics` boolean inside `arguments`. Offer Web Analytics when creating a Site. Tracked production pageviews and events count toward [Analytics usage](https://appwrite.io/docs/products/analytics/limits). Preview deployments are excluded.

| Choice | What MCP does |
| --- | --- |
| `true` for Console defaults or an explicit opt-in | Creates the Site and enables Analytics with the returned Site ID. Enabling also requires `analytics.write`. |
| `false` | Creates the Site and skips Analytics setup. |
| Omitted on a client supporting MCP form elicitation with protocol 2026-07-28 or later | Offers a checked Analytics box before creation. Uncheck it to create without Analytics. Cancel to stop creation. |
| Omitted on other clients | Creates the Site as before. Ask in chat first if the user hasn't chosen. |

Both writes use the same project, environment and audit reason. Appwrite [links the property and adds the tracker](https://appwrite.io/docs/products/analytics/properties). The separate `enabled` argument controls access to the Site.

If Analytics fails, the result contains the created Site and a warning. A plan limit or missing scope leaves the Site intact. After an uncertain update MCP checks `sites_get` once. If that check also fails, the Site data describes creation and the current Analytics status is unknown. Never retry `sites_create` to fix Analytics. For an existing Site, use `sites_update_analytics` with the user's approval.
