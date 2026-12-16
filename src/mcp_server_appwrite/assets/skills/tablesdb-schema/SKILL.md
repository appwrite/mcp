---
name: tablesdb-schema
description: Plan, apply or verify changes to tables, columns, indexes or row access in a connected Appwrite TablesDB project. Skip SDK-only questions and ordinary row queries.
---

# Change a TablesDB schema

## Identify the target

Use `appwrite_get_context` with `include_services=false` to confirm the target.
On hosted Appwrite, list environments with the parent `project_id`. Keep that ID and
the selected `environment_id` at the top level of every project call.
Omitting the environment targets the parent project. On stdio the target
is fixed. Resolve ambiguous or mismatched targets before writing.

An empty Zero session has no project to inspect. Follow the server's Zero
setup and claim instructions only if the user wants a new backend. Never
create a project just to plan a schema. If the repository manages the
schema through `appwrite.config.json`, respect that workflow and flag any
drift before changing the live project directly.

## Compare with the live schema

Use `appwrite_search_tools` with `service_hints=["tables_db"]`. Follow the
match's `call_tool`, use its exact name as `tool_name` and put API parameters
in `arguments`. Read with `appwrite_call_tool`. Check the database and table
IDs, relevant columns, indexes and permissions. Follow pagination before
concluding something is missing.

- Match indexes to the query's filters and ordering. Compare type, ordered
  columns, lengths and sort directions even when names differ. Reuse an
  equivalent index. Use a unique index only for a uniqueness requirement.
- For private rows, check table grants as well as `rowSecurity`. Row grants
  take effect only with row security enabled. They cannot narrow access
  already granted on the table.
- Explain the smallest change and any impact on existing data or access.
  For a plan or review, stop here. If permissions prevent inspection,
  stop and report what could not be verified.

## Apply and verify

For authorized changes, search with `include_mutating=true`. Use
`appwrite_call_write_tool` with top-level `confirm_write=true` and a one-line
`reason` of at most 256 characters. Preserve existing grants and data
unless the user requested a change. Respect declined or failed approvals.

Wait for new columns to reach `available` before indexing them. Re-read
after a timeout or conflict before considering a retry. Check pending
work a few times with increasing delays, then report its status. Stop on
failure. Verify the final definitions and index status. Report the target,
what changed, what already matched and anything still pending or blocked.
