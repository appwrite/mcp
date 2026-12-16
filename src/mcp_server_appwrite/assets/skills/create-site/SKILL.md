---
name: create-site
description: Create a new Appwrite Site in a connected project with the Console's Web Analytics choice. Skip redeployments, existing Sites, SDK examples and client-side tracking code.
---

# Create an Appwrite Site

## Choose Web Analytics

- For “use Console defaults” or an explicit opt-in, set `analytics=true`. An explicit opt-out overrides any default. Set `analytics=false` if tracking is unwanted, unavailable or already at the property limit.
- Otherwise, ask before creating the Site. “Create with Web Analytics on (Console default) or off? Production pageviews and events count toward billable usage. Previews are excluded.” Wait for the choice. Requesting this skill alone leaves the choice open.

## Create once

1. Check the target with the context tool using `include_services=false`. Stdio fixes the target. On hosted MCP keep the parent `project_id` and selected `environment_id` at the top level. If Zero has no project, follow the server's setup instructions only when the user wants a new backend.
2. Search for `sites_create` with `service_hints=["sites"]`, `include_mutating=true` and `limit=1`. Use the returned write tool with `confirm_write=true` and a one-line `reason` covering the choice. Pass `site_id`, `name`, `framework`, `build_runtime` and `analytics` in `arguments`. The separate `enabled` flag controls access to the Site.
3. MCP handles the Analytics update. Appwrite links the property and injects the tracker. Leave existing Sites alone on conflict. Never repeat creation or upgrade a plan to fix Analytics.
4. Report the returned Site ID, `analyticsEnabled` and any warning. If the outcome is uncertain, read `sites_get` using the returned ID before considering another write. A property ID alone does not mean tracking is on. Only describe a Site as deployed when it has an active deployment.
