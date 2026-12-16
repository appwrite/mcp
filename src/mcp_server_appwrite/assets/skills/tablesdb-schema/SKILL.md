---
name: tablesdb-schema
description: Plan, apply or verify changes to tables, columns, indexes or row access in a connected Appwrite TablesDB project. Skip SDK-only questions and ordinary row queries.
---

# Change a TablesDB schema

Use the full Appwrite tool names shown by your client, including any server prefix. The `tables_db_*` names below are catalog operations. Put them in `tool_name` without a prefix and pass their parameters in `arguments`.

## Check the target

- If Zero is empty, there is no project to inspect. Follow the server's setup and claim instructions only if the user wants a new backend. Never create a project for a plan.
- Use the context tool with `include_services=false`. On hosted Appwrite, list environments with the parent `project_id`. Pass that ID and the selected `environment_id` at the top level of every project call. Omitting the environment targets the parent. On stdio the target is fixed. Stop if it does not match.
- Search the catalog by exact operation name with `service_hints=["tables_db"]` and `limit=1`. Use the match's `call_tool`. Read `tables_db_get_table` with `database_id` and `table_id`. If inspection is blocked, explain what you could not verify and stop.

## Compare before changing anything

- **Indexes.** Read `tables_db_list_indexes` before proposing a new index. Follow pagination. Compare type, ordered columns, lengths and sort directions against the query. A different key can serve the same query. If the definition matches, report its key and status and skip creation. If the same key has a different definition, flag the conflict.
- **Private rows.** Check both `$permissions` and `rowSecurity`. Row permissions apply only when row security is enabled. A table grant such as `read("any")` still allows everyone to read.
- If the repository manages the schema in `appwrite.config.json`, follow that workflow and flag drift before changing the live project. Explain the smallest change and its impact on data and access. Stop here for a plan or review.

## Apply and verify

1. For authorized changes, search with `include_mutating=true`. Use the write tool with top-level `confirm_write=true` and a one-line `reason` of at most 256 characters. Respect declined or failed approvals. Preserve unrelated data and grants.
2. Only create a missing index. Wait for its columns to be `available`. For `tables_db_create_index`, copy the user's exact index name into `key`. Use `type="key"` for non-unique indexes. Match `columns` and `orders` in sequence. Use `unique` only for a uniqueness requirement.
3. Read back the result. For `tables_db_get_index` pass `database_id`, `table_id` and `key`. Only report the index ready when it is `available`. Check pending work a few times with increasing delays. Stop on failure. After a timeout or conflict, read again before considering a retry.
4. Report the target, what changed, what already matched and anything pending or blocked. For an index rollout, include a one-sentence rerun check using the actual key, such as “Next time, list the indexes first and skip creation if `<key>` still matches.”

## Repeat requests

If the user asks to run index setup again, start with a fresh `tables_db_list_indexes` read. If the definition still matches, report its status and finish without writing. Never use a create request as an existence check.
