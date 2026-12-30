# Documentation search

`appwrite_search_docs` searches the Appwrite documentation without a
`project_id`. The server embeds each query with OpenAI's `text-embedding-3-small`
model, ranks chunks locally by cosine similarity and returns the full content
of matching pages.

The [search implementation](../src/docs.rs) uses the committed index
(`src/mcp_server_appwrite/data/docs_index.npz`). The Docker image and default
Cargo builds embed it. The PyPI wheels leave it out to stay small: the first
search downloads the index of the same release from `raw.githubusercontent.com`
(about 42 MB) and keeps it in memory until the server stops. Set `OPENAI_API_KEY` at startup to enable search. Without it, the server
omits the tool and both HTTP routes below.

## Runtime configuration

| Variable | Required | Default | Purpose |
| --- | --- | --- | --- |
| `OPENAI_API_KEY` | Yes | — | Embeds each incoming query (one OpenAI call per search). |
| `DOCS_SEARCH_MIN_SCORE` | No | `0.25` | Minimum cosine score for a match. |
| `DOCS_SEARCH_LIMIT` | No | `5` (max `10`) | Default max pages returned. |

## Search route

To search without an MCP client or sign-in, send a JSON query to `/docs/search`.

```bash
curl -X POST https://mcp.appwrite.io/docs/search \
  -H 'content-type: application/json' \
  -d '{"query": "create a row"}'
```

The response contains a `results` array with up to five pages. Each page has
`path`, `title`, `description`, `score` and `content`. The route returns `400`
for an invalid query, `413` for a body over 16 KiB and `502` if the embedding
request fails. Queries must contain at least three characters after trimming
and at most 500 characters before trimming.

## Public docs MCP server

Connect to `https://mcp.appwrite.io/docs/mcp` to use `appwrite_search_docs`
without signing in. The [HTTP server](../src/auth.rs) exposes only that tool
on this endpoint.

## Rebuilding the index

With `OPENAI_API_KEY` exported in your shell, run the same command as the
[daily refresh](../.github/workflows/update-docs-index.yml) from the repository root.

```bash
cargo run --release --locked --bin build-docs-index
```

The [index builder](../scripts/index.rs) reads `/docs/llms.txt` and downloads
each page's Markdown export. It skips missing pages, reuses cached vectors
for unchanged chunks and sends only new or edited chunks to OpenAI. It replaces
the index atomically when the content changes. Rebuild the server to use the
updated index.

The command prints page, chunk and embedding totals. Set `DOCS_REPORT_FILE`
to see which pages were added, changed or removed.

| Variable | Default | Purpose |
| --- | --- | --- |
| `DOCS_ORIGIN` | `https://appwrite.io` | Site to fetch the docs from (for example a staging deployment). |
| `DOCS_EMBED_BATCH` | `100` | Embedding batch size. |
| `DOCS_REPORT_FILE` | — | Write the JSON build report (page changes, chunks embedded vs reused) here. |
| `DOCS_MIN_PAGES` | `400` | Abort when fewer pages are fetched, so a broken site or export cannot ship a gutted index. |

## Daily refresh

The workflow runs daily at midnight UTC. If the index is unchanged, it skips
the release. Otherwise it renders the report with
[`scripts/docs-release-notes.mjs`](../scripts/docs-release-notes.mjs), commits
the index to `main`, creates a patch release and deploys that tag to production.
The daily refresh skips PyPI publishing.
