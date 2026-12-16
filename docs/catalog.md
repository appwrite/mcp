# Console SDK catalog

Run `node scripts/catalog.mjs --check` from the checkout with Node 22, Cargo
and rustfmt on PATH. The check resolves the exact Console SDK from Cargo.lock,
recomputes the HTTP and stdio bindings and response codecs, and compares them
byte for byte with the committed files. It also checks the server instructions.
No Appwrite credentials are needed.

## Reading the catalog

Each transport has a `routes` array with the schema, policy and SDK binding for
each operation. The `body` lines appear under the search result header. The
`catalog` array is the summary returned by `appwrite://operator/catalog`.
To inspect both entries for one operation, run

```sh
jq '.http | (.routes[] | select(.name == "sites_create")), (.catalog[] | select(.tool_name == "sites_create"))' generated/catalog.json
```

Replace `.http` with `.stdio` to check the project-key catalog. The server
joins the search and instruction lines and serializes the summary for clients.

## Editing server instructions

Edit [instructions.json](../src/mcp_server_appwrite/assets/instructions.json),
run `node scripts/catalog.mjs`, then review the six `instructions` values in
`generated/catalog.json`. The generator combines shared guidance with the
first step and details for hosted HTTP, a project key or Zero. Each has a
variant with and without docs search. The public `/docs/mcp` endpoint uses
the separate `docs_instructions` field.

Keep the read and write tools, `confirm_write=true` and `reason` in the
first 1,024 characters. Each variant has a 2,048-character budget and must
fit [Claude Code's 4,096-character default](https://code.claude.com/docs/en/mcp#change-the-description-length-limits)
even with the longest legacy flag notice.

## Updating the SDK

1. Change the Console dependency in Cargo.toml and update Cargo.lock. Use the
   matching Console OpenAPI export from the Cloud SDK generation job.
2. Run the following locally. Keep the export outside this repository.

   ```sh
   CONSOLE_OPENAPI=/path/to/open-api3-2.8.x-console.json node scripts/catalog.mjs
   node scripts/catalog.mjs --check
   cargo test --locked
   ```

3. Review the diff, including the allowlist for API-key stdio, approval flags,
   redaction and schema changes. Repeat the stdio and hosted fixtures in CI.

The schema, operator vocabulary, scopes, approval policy and profile membership
in generated/catalog.json are inputs. The script updates the method, path,
parameter bindings, call type, upload field and binary and multipart flags
for each entry.
It regenerates generated/models.rs from SDK response types. The decoder preserves
integer fields, including values above the exact range of a JSON consumer
using double precision. Upload routes retain the SDK field name so the
operator can send the correct multipart field without guessing from arguments.
New or removed methods and unmapped parameters fail the check until their contract is reviewed.
The four QR sign-in methods are outside the current operator contract.

The Rust SDK does not expose OpenAPI password annotations. Supplying
CONSOLE_OPENAPI refreshes scripts/secret-fields.json from response property and
array item formats. CI uses that metadata and verifies the fields exist on the
pinned models. The generator follows nested SDK models for typed redaction.
A response field the pinned models do not declare is kept. Such a field, and the
raw fallback after failed model conversion, are redacted by all known secret names.
