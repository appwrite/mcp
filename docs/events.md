# Events

> [mcp.appwrite.io](https://mcp.appwrite.io/) supports webhook and push
> delivery. For self-hosted HTTP, see [Configuration](#configuration).
> Events are unavailable over `stdio`.

[MCP Events](https://developers.openai.com/plugins/build/mcp-events) let an MCP
client subscribe to things that happen in an Appwrite project and hear about
them when they occur, for example "when a function execution fails in project
X, read the logs and open a fix".

The HTTP transport supports two delivery modes.

| Mode | Method | For |
| --- | --- | --- |
| `webhook` | `events/subscribe` | Clients with a public HTTPS endpoint, such as ChatGPT: a signed POST per event. |
| `push` | `events/stream` | Clients on a user's machine, such as Codex CLI or [`pi-mcp-events`](https://github.com/mikekelly/pi-mcp-events): events arrive on a request the client holds open. Needs Redis; see [Push delivery](#push-delivery). |

Each subscription is backed by one Appwrite webhook in the subscriber's
project, so the MCP server keeps no subscription store.

## Configuration

Set `MCP_EVENTS_SEALING_KEYS` to enable Events on the HTTP server. For push
delivery, also set `MCP_EVENTS_REDIS_URL`. Invalid sealing keys stop startup.
Without keys the server omits the Events capabilities and methods, and the
ingress route returns `404`.

```bash
MCP_PUBLIC_URL=http://localhost:8000 \
MCP_EVENTS_SEALING_KEYS="k1:$(openssl rand -base64 32)" \
MCP_EVENTS_REDIS_URL=redis://localhost:6379/0 \
  cargo run --locked --release -- --transport http
```

The [Events middleware](../src/events/mod.rs) adds both capability entries
to successful `server/discover` and `initialize` responses.

| Where | Read by |
| --- | --- |
| `capabilities.events: {}` | ChatGPT |
| `capabilities.extensions["io.modelcontextprotocol/events"]: {"listChanged": false}` | SEP-3415 clients |

## Catalog

`events/list` returns the descriptors in the [event catalog](../generated/events.json).
Every event requires `project_id`. IDs start with a letter or digit and can
contain up to 36 letters, digits, underscores or hyphens. Payloads carry IDs
and metadata. Use `appwrite_call_tool` to fetch details.

| Event | Arguments | Appwrite events | Delivered when | Payload |
| --- | --- | --- | --- | --- |
| `functions.execution.failed` | `function_id` | `functions.{function_id}.executions.*.update`, `functions.{function_id}.executions.*.create` | status is `failed` | `function_id`, `execution_id`, `status`, `trigger`, `response_status_code`, `created_at` |
| `functions.deployment.completed` | `function_id`, `status?` (`ready` \| `failed`) | `functions.{function_id}.deployments.*.update` | status is `ready` or `failed` (or the requested one) | `function_id`, `deployment_id`, `status`, `updated_at` |
| `sites.deployment.completed` | `site_id`, `status?` (`ready` \| `failed`) | `sites.{site_id}.deployments.*.update` | status is `ready` or `failed` (or the requested one) | `site_id`, `deployment_id`, `status`, `updated_at` |
| `tablesdb.row.created` | `database_id`, `table_id` | `tablesdb.{database_id}.tables.{table_id}.rows.*.create` | always | `database_id`, `table_id`, `row_id`, `created_at` |
| `storage.file.created` | `bucket_id` | `buckets.{bucket_id}.files.*.create` | always | `bucket_id`, `file_id`, `mime_type`, `size`, `created_at` |
| `users.user.created` | none | `users.*.create` | always | `user_id`, `created_at` |

Synchronous function executions fire only `.create`, after they finish, which
is why `functions.execution.failed` listens to both. Executions served through
function domains fire no Appwrite event and are not covered.

The [payload mapping](../src/events/projection.rs) normalizes timestamps to
ISO 8601 strings. A missing or invalid timestamp becomes `null`.

## Errors

The [Events middleware](../src/events/mod.rs) returns JSON-RPC errors with
a `code` and a `message`. The [subscription handlers](../src/events/subscriptions.rs)
map validation failures and Appwrite responses to these codes.

| Code | Meaning |
| --- | --- |
| `-32601` | Push requested without a configured Redis connection |
| `-32602` | Invalid arguments, cursor, lease duration or delivery secret |
| `-32603` | Internal failure, including upstream errors and lease renewal failures |
| `-32011` | Unknown event, missing resource or missing subscription |
| `-32012` | Insufficient access or an unmanaged webhook |
| `-32013` | Too many open streams |
| `-32014` | Unsupported delivery mode for `events/subscribe` |
| `-32015` | Invalid callback destination or failed callback verification |

## Subscribe and unsubscribe

```
events/subscribe   {name, arguments, delivery: {mode: "webhook", url, secret}, cursor, ttlMs?, maxAgeMs?}
                -> {id, refreshBefore, cursor: null, truncated: false}
events/unsubscribe {name, arguments, delivery: {url}}
                -> {}
```

The server stores each subscription in an Appwrite webhook in the
subscriber's project, written with the subscriber's own OAuth token, and the
subscription id is that webhook's `$id`: `sub_` + 32 hex characters of a
SHA-256 over the principal (OAuth `iss`, `sub`, `client_id`), the callback URL,
the event name and the arguments. Subscribing again with the same values is a
refresh of the same webhook, and two users subscribing the same URL get two
subscriptions.

`events/subscribe`, in order:

1. Checks the event name, arguments, delivery mode and secret. Use `webhook`
   for `delivery.mode` and `whsec_` followed by the base64 encoding of 24 to
   64 bytes for `delivery.secret`. For push, open an
   [`events/stream`](#push-delivery) request.
2. Checks the callback destination and the caller's identity. The URL must
   use HTTPS, omit credentials and resolve to public addresses.
3. Grants a [lease](#ttl) and seals the [subscription envelope](#envelope).
4. Reads the event's resource in the project with the caller's token:

   | Event | Read | Scope |
   | --- | --- | --- |
   | `functions.execution.failed`, `functions.deployment.completed` | `GET /functions/{function_id}` | `functions.read` |
   | `sites.deployment.completed` | `GET /sites/{site_id}` | `sites.read` |
   | `tablesdb.row.created` | `GET /tablesdb/{database_id}/tables/{table_id}` | `tables.read` |
   | `storage.file.created` | `GET /storage/buckets/{bucket_id}` | `buckets.read` |
   | `users.user.created` | `GET /users` with `limit(1)` | `users.read` |

   Each refresh repeats this read. See [Failure handling](#failure-handling)
   for the corresponding error codes.
5. Lists the project's webhooks and cleans up the caller's expired subscriptions.
6. Runs the verification handshake: a signed
   `{"type":"verification","challenge":…}` that the callback must echo in a
   `2xx` response. The server verifies the callback on every subscribe and
   refresh. A failed verification returns `-32015`.
7. Creates the webhook, or rewrites it on a refresh (which also re-enables a
   webhook Appwrite paused after failed deliveries).

`events/unsubscribe` recomputes the id from the caller and the request and
deletes that webhook if it is a managed one. It returns `{}` when there was
nothing to delete. The caller's identity forms part of the id.

### TTL

| Suggestion (`ttlMs`) | Grant |
| --- | --- |
| absent or `null` | 1 hour. `null` asks for no expiry, which needs durable storage this server does not have. |
| positive and below 5 minutes | 5 minutes (floor) |
| 5 minutes to 24 hours | as suggested |
| above 24 hours | 24 hours (cap) |

The subscription expires when the grant runs out. `refreshBefore` is a tenth of
the grant earlier (6 minutes for the default hour, 30 seconds at the floor), so
a slow refresh never lets deliveries lapse. The cap also bounds how long revoked
access can keep receiving events. `refreshBefore` is never `null`. `cursor` is
always `null` and `truncated` always `false`: Appwrite webhooks cannot replay,
so `maxAgeMs` is accepted and has no effect.

### The managed webhook

| Field | Value |
| --- | --- |
| `$id` | The subscription id |
| `name` | `MCP events \| <event> \| until <expiry, UTC> \| owner <first 8 characters of the principal digest>` (`MCP events push \| …` for a [push stream](#push-delivery)) |
| `url` | `{MCP_PUBLIC_URL}/appwrite/webhooks/{id}` |
| `events` | The event's Appwrite patterns |
| `tls` | `true` |
| `authUsername` | `mcp-events`, a fixed non-secret value. Appwrite sends Basic auth only when both username and password are set. |
| `authPassword` | The sealed envelope, and nothing else |
| `secret` | The derived signing key for `X-Appwrite-Webhook-Signature` |

Appwrite never returns `authPassword`, so the envelope cannot be read back. The
name carries the two facts cleanup needs instead: when the subscription expires
and whose it is. It is ASCII because Appwrite sends it back in the
`X-Appwrite-Webhook-Name` header. A webhook counts as managed only if its id is
a subscription id and its name parses as this label. Anything else in the
project is never changed or deleted, and a webhook that has a subscription's id
but a different name (renamed in the Console) makes subscribe fail with
`-32012` rather than be overwritten.

Before creating or refreshing a subscription, the server lists the project's
webhooks and looks for other managed subscriptions with the caller's owner
tag. It attempts to remove webhook subscriptions that expired more than
10 minutes ago and push subscriptions that expired more than a minute ago.
If the caller never returns, expired webhooks can remain in the project
until someone deletes them in the Console.

### Secret rotation

A refresh with a new `delivery.secret` replaces the secret. The previous one
cannot be kept for dual signing, because it exists only in the old envelope,
which Appwrite never returns. Deliveries already in flight were opened from the
old envelope, so their retries keep signing with the old secret. Receivers
should accept both secrets for a short while after rotating, as Standard
Webhooks receivers do.

### Failure handling

When reading the resource, listing webhooks or saving a subscription, the
server maps Appwrite's `401` and `403` responses to `-32012`, `404` to
`-32011` and other unsuccessful responses to `-32603`. Unsubscribing is
idempotent. If the webhook lookup returns `404`, the server returns `{}`.

Creating a webhook is a single call. A refresh sets the signing key first,
because the update endpoint does not take it, and then rewrites the webhook
with the new envelope. If that second call fails, the webhook keeps its previous
envelope with the new signing key. The ingress accepts the signing key of every
ring key, and the previous envelope's sealing key stays in the ring until that
envelope expires, so deliveries continue; the error (`-32603`) tells the client
to retry. In the other order, a failure could leave a new envelope with a
signing key derived from a sealing key that is retired while the envelope is
still live, and deliveries would be rejected until the next refresh.

### Webhook limits

Each subscription uses one webhook in its project. If the project reaches
its plan's webhook limit, remove unused subscriptions before trying again.

### OAuth scopes

| Scope | For |
| --- | --- |
| `project:webhooks.read` | Listing the project's webhooks (refresh, cleanup, unsubscribe) |
| `project:webhooks.write` | Creating, rewriting and deleting the subscription's webhook |
| `project:functions.read`, `project:sites.read`, `project:tables.read`, `project:buckets.read`, `project:users.read` | The authorization read for each event (see above) |

A user can narrow the requested scopes at consent.

## Push delivery

```
events/stream {name, arguments, cursor, maxAgeMs?}
  -> notifications/events/active    {cursor: null, truncated: false}
     notifications/events/event     {eventId, name, timestamp, data, cursor: null}
     notifications/events/heartbeat {cursor: null}             every 25 s
     notifications/events/error     {error}                    the stream stays open
     notifications/events/terminated {error}                   the stream ends
```

A push subscription is one long-lived `events/stream` request. On Streamable
HTTP it is a POST whose SSE response carries only that subscription's
notifications, each with the request id in
`params._meta["io.modelcontextprotocol/subscriptionId"]`. Heartbeats are SSE
`data:` frames. The client cancels by aborting the request. When a stream
ends while the client is still connected, the server sends the empty result
`{"_meta": {}}` as the final frame.

Set `MCP_EVENTS_REDIS_URL` to a Redis-compatible server to enable push.
With push configured, `events/list` advertises `"delivery": ["webhook", "push"]`.
Otherwise it advertises `["webhook"]` and `events/stream` returns `-32601`.

### Lifecycle

1. **Validate.** The server checks the event, arguments, caller, stream limits
   and optional `cursor` and `maxAgeMs`. It returns a JSON-RPC error if the
   stream cannot open.
2. **Listen.** Each stream gets a random subscription id (`sub_` followed
   by 32 hex characters). The replica subscribes to its Redis channel before
   creating the webhook.
3. **Create the webhook.** The server creates a [managed webhook](#the-managed-webhook)
   with a five-minute lease and `delivery: {"mode": "push"}`. The resource
   read, webhook listing and cleanup use the caller's token. The server
   allows up to 30 seconds to connect to Redis and save the subscription.
4. **Serve.** `active` first, then every event from the bus, a heartbeat every
   25 seconds, and a lease renewal every 2 minutes: the authorization read
   again, then the signing key and the webhook rewritten with a new envelope,
   as on a refresh, all with the token of the `events/stream` request.
5. **Close.** On disconnect, termination or token expiry, the replica stops
   listening and tries to delete the webhook within 10 seconds.

A stream renews with the token it was opened with and closes a minute
before that token expires. Reconnect with a fresh token. This case ends
with the final result and no `terminated` notification.

| Renewal answer | Result |
| --- | --- |
| Forbidden (`401`/`403`: access or a scope was revoked) | `terminated` with `-32012` |
| NotFound: the resource is gone (`data.kind = "resource"`) or the webhook was deleted in the Console (`data.kind = "subscription"`) | `terminated` with `-32011` |
| Anything else (`5xx`, no answer within 30 seconds) | `error`, retried after 15 seconds; `terminated` with `-32603` only once the lease has run out |

If the Redis subscription disconnects, the server sends `error` and retries
after 15 seconds. On reconnection, `active` with `truncated: true` marks the
gap. Events have no replay. The returned `cursor` is always `null` and
`maxAgeMs` has no effect on delivery.

If a replica stops before cleanup, its webhooks remain until their leases
expire and a later subscription triggers cleanup. Clients must reconnect
after a rolling deployment.

### Routing between replicas

Appwrite can deliver a webhook to any replica. The
[ingress handler](../src/events/ingress.rs) publishes the projected event
on the Redis channel `mcp:events:<subscription id>`. The
[stream handler](../src/events/subscriptions.rs) on the replica holding the
connection subscribes to that channel and forwards the event to the client.

The ingress allows two seconds to connect and publish. It records
`no_listener` if no replica is subscribed and `bus_error` if Redis fails
or times out. Both cases acknowledge the webhook and drop the event.

### Limits

Each replica allows 25 open streams per principal and 1,000 in total.
Exceeding either limit returns `-32013`. Each stream uses one Redis
connection and one [project webhook](#webhook-limits).

Heartbeats every 25 seconds keep idle streams alive through proxies with a
30-second or longer idle timeout.

## Ingress

Each subscription is one Appwrite webhook in the subscriber's project. It points
at `{MCP_PUBLIC_URL}/appwrite/webhooks/{subscription id}` and carries the sealed
subscription envelope as its Basic auth password, so Appwrite hands the
subscription back with every delivery and the server keeps no store. The route
is mounted only when Events are configured on the HTTP transport, and it is not
behind the bearer-token gate: the Appwrite signature is its authentication.

The [ingress handler](../src/events/ingress.rs) processes each delivery in order.

1. Opens the [envelope](#envelope) for the configured server, the project in
   `X-Appwrite-Webhook-Project-Id` and the subscription id in the path.
2. Reads up to 2 MiB within 10 seconds, including the wait for a read slot.
3. Checks `X-Appwrite-Webhook-Signature` against the registered URL and body,
   then checks the lease expiry and project.
4. Matches `X-Appwrite-Webhook-Events` against the subscription's patterns
   and [selects the declared payload fields](../src/events/projection.rs).
5. For webhooks, starts [signed delivery](../src/events/delivery.rs) in a
   background task and answers `200` without waiting for the callback. For
   push, [publishes the event to Redis](#routing-between-replicas).

### Envelope

The [Rust envelope implementation](../src/events/envelope.rs) seals a
[Subscription Record v1](https://github.com/ChiragAgg5k/mcp-event-subscriptions/blob/main/SPEC.md)
as JWE Compact using the
[`mcp-subscription+jwe` profile](https://github.com/ChiragAgg5k/mcp-event-subscriptions/blob/main/profiles/encrypted-envelope.md)
(`alg` `dir`, `enc` `A256GCM`, a random 96-bit IV).

- **Record.** `version` 1, `id` (the subscription id), `principal` (a digest of
  the OAuth `iss`, `sub` and `client_id`, never a token), `event.name` and
  `event.arguments`, `delivery` (`mode` `webhook` with the callback `url` and its
  one `whsec_` `secret`, or `mode` `push` alone), `lease` (`expiresAt` and
  `refreshBefore` in UTC RFC 3339 with `Z`) and empty `extensions`.
- **Context binding.** Every envelope is sealed for a context of `server`
  (`MCP_PUBLIC_URL`), `tenant` (the project id) and `resource` (the
  subscription id, which is also the webhook id). The ingress takes the expected
  context only from its configuration, the routed webhook id and
  `X-Appwrite-Webhook-Project-Id`, never from the envelope, so an envelope
  copied to another webhook, project or deployment does not open.
- **Keys.** Each key in `MCP_EVENTS_SEALING_KEYS` is 32 random bytes (keys that
  are short, long or obviously not random stop the server at startup) and is
  the JWE key directly. The webhook signing secret is derived from it with
  HKDF-SHA256 under its own label, so the two never share a key.
- **Size.** The sealed envelope must fit the 2,048-character limit on
  Appwrite's `authPassword` field.

### Delivery backlog

The [ingress handler](../src/events/ingress.rs) allows up to 1,024 webhook
deliveries in flight per process and 64 per subscription. A delivery holds
its slot through retries. At either limit the server returns `200`, drops
the event and records `backlog_full` in `mcp.events.ingress`.

The [delivery task](../src/events/delivery.rs) tries the callback immediately.
A successful response, an invalid destination, `410` or `413` ends delivery.
Other failures allow up to three retries with delays of roughly 30 seconds,
2 minutes and 8 minutes. Retries run in memory and stop if the process exits.

`eventId` is `evt_` + a SHA-256 over `X-Appwrite-Webhook-Delivery-Id` and the
subscription id. Appwrite keeps the delivery id across its own retries, so a
retried webhook produces the same `eventId` and receivers can dedupe it. The
event `timestamp` is when the event happened according to the body (completion
for executions and deployments, creation otherwise), or the receive time when
the body has none.

### Mapping Appwrite bodies

| Event | Appwrite body | Forwarded when |
| --- | --- | --- |
| `functions.execution.failed` | Execution: `resourceType` must be `functions` and `resourceId` the subscribed function | `status` is `failed`. Synchronous runs fire only `.create`, already finished. Asynchronous runs fire `.create` while `waiting` (dropped) and `.update` when done. |
| `functions.deployment.completed`, `sites.deployment.completed` | Deployment: `resourceType` `functions` / `sites`, `resourceId` the subscribed resource | `status` is `ready` or `failed` (or the requested one). Activating a deployment fires the same event with the function or site model, which has no `resourceType` and is dropped. A duplicated deployment is still `waiting` and is dropped. |
| `tablesdb.row.created` | Row: `$databaseId` and `$tableId`, when present, must match | always |
| `storage.file.created` | File: `bucketId`, when present, must match | always |
| `users.user.created` | User | always; only `user_id` and `created_at` are forwarded |

Timestamps arrive either in the response-model format or as raw database values
without a zone (`2026-10-09 09:38:26.634`, which is UTC), and are sometimes
missing (asynchronous execution updates have no `$createdAt`). They are
normalized to ISO 8601 UTC with milliseconds (`2026-10-09T09:38:26.634Z`) or
`null`.

### Always answer 2xx

The ingress returns `200` for both accepted and dropped events so Appwrite
can keep the webhook active. Check the response body for the outcome.
An accepted callback can still fail during delivery. Authentication failures
return `401`.

| Case | Response | Accepted |
| --- | --- | --- |
| Valid, matching event | `200` `{"status":"accepted","eventId":…}` | yes |
| Subscription expired | `200` dropped `expired` | no |
| Event name not in the catalog | `200` dropped `unknown_event` | no |
| Appwrite event outside the subscription's patterns | `200` dropped `event_mismatch` | no |
| Body names another resource or lacks the expected resource type | `200` dropped `resource_mismatch` | no |
| Status filter does not match (`waiting`, `ready` for a `failed` filter) | `200` dropped `status` | no |
| Invalid JSON or missing or empty `$id` | `200` dropped `malformed` | no |
| Body exceeds 2 MiB, cannot be read or exceeds the 10-second deadline | `200` dropped `unread` | no |
| Delivery backlog full (process or subscription) | `200` dropped `backlog_full` | no |
| Push subscription whose stream is not open on any replica | `200` dropped `no_listener` | no |
| Push event, but the bus (Redis) is unreachable | `200` dropped `bus_error` | no |
| Missing or malformed Basic credentials | `401` `credentials` | no |
| Signature missing or wrong | `401` `signature` | no |
| Envelope invalid, sealed with a retired key or for another server, webhook or project | `401` `envelope` | no |

Keep webhook configuration consistent across replicas to avoid rejected deliveries.

- **Key rotation.** Rotate in three deploys, each rolled out to every replica
  before the next:
  1. Add the new key *after* the current one (`k1:…,k2:…`). Every replica can
     now open `k2` envelopes, but `k1` still seals.
  2. Move the new key first (`k2:…,k1:…`). Refreshes now seal with `k2`.
     Both keys remain available to every replica.
  3. Once 25 hours have passed since step 2 reached every replica, remove the
     old key (`k2:…`).

  The overlap covers the longest lease (24 hours) plus time for refreshes
  in flight. Once a key is retired, the server can no longer open envelopes
  sealed with it, even if the subscription already expired.
- **Public URL.** The signature covers the registered URL, and every envelope
  is bound to `MCP_PUBLIC_URL`. Changing it breaks every subscription until it
  refreshes, so keep it fixed while subscriptions exist.
- **Edited webhooks.** Changing the webhook's password, secret or URL in the
  Console does produce `401`s. The subscription is broken either way, and
  Appwrite pausing it is the right result.

### Metrics

| Metric | Attributes |
| --- | --- |
| `mcp.events.ingress` | `outcome` (`accepted`, `dropped`, `rejected`), `reason`, `event` |
| `mcp.events.deliveries` | `mode` (`webhook`, `push`), `event`, `outcome` (`delivered`, `rejected`, `abandoned`, `too_large`), `reason` |
| `mcp.events.subscriptions` | `operation` (`subscribe`, `unsubscribe`, `cleanup`, `stream`), `outcome` (`created`, `refreshed`, `removed`, `absent`, `opened`, `closed`, `terminated`, `expired`, `error`), `event`, `reason` (the JSON-RPC code of an error) |

The [telemetry implementation](../src/telemetry.rs) also counts Events
requests in `mcp.messages.received` and JSON-RPC errors in `mcp.jsonrpc.errors`.

## Testing

Install `redis-server` on PATH and run the [hosted Events tests](../tests/e2e/hosted/events.rs).

```bash
cargo test --locked --test e2e hosted::events
```

The tests run the HTTP server and Redis on loopback. A local issuer signs
short-lived tokens and serves its public key. An Appwrite fixture stores the
managed webhook. The tests sign deliveries, read SSE notifications, cancel a
stream and check the final response on token expiry. They also verify the
HTTP response and OTLP drop reasons after disconnecting the listener and
stopping Redis. No cloud credentials are needed.
