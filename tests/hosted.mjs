// Local authorization server and Appwrite fixtures, with a new keypair per run.
import { readFileSync } from "node:fs";
import { execFileSync } from "node:child_process";
import { spawn, spawnSync } from "node:child_process";
import { createServer } from "node:http";
import { once } from "node:events";
import {
  generateKeyPairSync,
  sign,
  createHmac,
  randomBytes,
} from "node:crypto";
import { setTimeout as sleep } from "node:timers/promises";
import assert from "node:assert/strict";
const { privateKey, publicKey } = generateKeyPairSync("rsa", {
  modulusLength: 2048,
});
const load = Number(process.env.BENCH_COUNT || 0);
const delay = Number(process.env.FIXTURE_MS || 0);
const host = "127.0.0.1";
const listener = createServer();
listener.listen(0, host);
await once(listener, "listening");
const port = listener.address().port;
const base = "http://" + host + ":" + port;
listener.close();
const encode = (v) => Buffer.from(JSON.stringify(v)).toString("base64url");
function token(sub, extra = {}) {
  const payload =
    encode({ alg: "RS256", kid: "test" }) +
    "." +
    encode({
      sub,
      iss: issuer,
      aud: base + "/",
      exp: Math.floor(Date.now() / 1000) + 120,
      ...extra,
    });
  return (
    payload +
    "." +
    sign("RSA-SHA256", Buffer.from(payload), privateKey).toString("base64url")
  );
}
let metrics = "",
  reads = 0;
let redis, hook;
const events = process.env.TEST_EVENTS === "1";
const flags = {};
if (events) {
  const probe = createServer();
  probe.listen(0, host);
  await once(probe, "listening");
  const redisPort = probe.address().port;
  await new Promise((resolve) => probe.close(resolve));
  redis = spawn(
    "redis-server",
    [
      "--bind",
      host,
      "--port",
      String(redisPort),
      "--save",
      "",
      "--appendonly",
      "no",
    ],
    { stdio: "ignore" },
  );
  Object.assign(flags, {
    MCP_EVENTS: "true",
    MCP_EVENTS_PUSH: "true",
    MCP_EVENTS_REDIS_URL: "redis://" + host + ":" + redisPort,
    MCP_EVENTS_SEALING_KEYS: "fixture:" + randomBytes(32).toString("base64"),
  });
}
const fixture = createServer(async (req, res) => {
  let bytes = [];
  for await (const part of req) bytes.push(part);
  const send = (data) => {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify(data));
  };
  const path = req.url.split("?")[0];
  if (path === "/v1/metrics") {
    metrics += Buffer.concat(bytes).toString("latin1");
    res.end();
    return;
  }
  if (path.endsWith("openid-configuration"))
    return send({
      issuer,
      jwks_uri: endpoint + "/keys",
      scopes_supported: ["project:users.read"],
    });
  if (path === "/v1/keys")
    return send({
      keys: [
        {
          ...publicKey.export({ format: "jwk" }),
          alg: "RS256",
          kid: "test",
          use: "sig",
        },
      ],
    });
  if (delay) await sleep(delay);
  if (path === "/v1/embeddings")
    return send({ data: [{ embedding: [1, ...Array(1535).fill(0)] }] });
  if (path.startsWith("/v1/console/scopes/")) return send({ scopes: [] });
  if (path.startsWith("/v1/projects/")) return send({ region: "default" });
  if (
    path.startsWith("/v1/analytics/properties/") ||
    path.startsWith("/v1/storage/buckets/album")
  ) {
    assert.equal(req.headers["x-appwrite-environment"], "qa-a");
    assert.equal(req.headers.authorization, "Bearer " + tokens.a);
    const query = new URL(req.url, endpoint).searchParams;
    if (path.endsWith("/metrics")) {
      const dimension = [...query.entries()].find(([k]) =>
        k.startsWith("dimensions"),
      )?.[1];
      const value =
        { eventName: "purchase", trafficType: "bot", props: "plan" }[
          dimension
        ] || "test";
      return send({
        metrics: [
          {
            date: new Date().toISOString(),
            value,
            visitors: 5,
            events: 8,
            pageviews: 4,
            visits: 2,
            bounceRate: 20,
            visitDuration: 10,
          },
        ],
      });
    }
    if (path.includes("/analytics/"))
      return send({
        $id: "web",
        name: "Site",
        firstAccessedAt: "2026-01-02T00:00:00Z",
      });
    const file = { $id: "image", name: "image.webp", mimeType: "image/webp" };
    if (path.endsWith("/album"))
      return send({ $id: "album", name: "Photos", transformations: true });
    if (path.endsWith("/files"))
      return send({ total: 2, files: [file, { ...file, $id: "missing" }] });
    if (path.endsWith("/image")) return send(file);
    if (path.endsWith("/image/preview")) {
      assert.ok(["240", "960"].includes(query.get("width")));
      res.writeHead(200, { "content-type": "image/webp" });
      res.end("RIFF0000WEBP");
      return;
    }
    res.writeHead(404);
    res.end();
    return;
  }
  if (path === "/v1/account") return send({ $id: "caller" });
  if (path === "/v1/organizations") return send({ teams: [{ $id: "org" }] });
  if (path === "/v1/organization/projects")
    return send({ projects: [{ $id: "a", name: "Parent" }] });
  if (path === "/v1/project") {
    assert.equal(req.headers["x-appwrite-environment"], "qa-a");
    return send({ $id: "a", name: "QA only" });
  }
  if (path === "/v1/project/environments") {
    assert.equal(req.headers["x-appwrite-environment"], undefined);
    return send({ environments: [{ $id: "qa-a", name: "QA" }] });
  }
  if (path === "/v1/teams") {
    assert.equal(req.headers["x-appwrite-environment"], "qa-a");
    const query = new URL(req.url, endpoint).searchParams.get("queries[0]");
    assert.equal(JSON.parse(query).values[0], 25);
    return send({
      total: 25,
      teams: Array.from({ length: 25 }, (_, i) => ({ $id: String(i) })),
    });
  }
  if (events && path === "/v1/users") return send({ total: 0, users: [] });
  if (events && path === "/v1/webhooks") {
    if (req.method === "GET") return send({ webhooks: hook ? [hook] : [] });
    const input = JSON.parse(Buffer.concat(bytes));
    hook = { ...input, $id: input.webhookId };
    return send(hook);
  }
  if (events && hook && path === "/v1/webhooks/" + hook.$id) {
    if (req.method === "DELETE") {
      hook = undefined;
      res.writeHead(204);
      res.end();
      return;
    }
    return send(hook);
  }
  if (path === "/v1/storage/buckets") {
    const id = req.headers["x-appwrite-project"];
    assert.ok(
      req.headers.authorization === "Bearer " + tokens[id],
      "wrong caller",
    );
    assert.equal(req.headers["x-appwrite-environment"], "qa-" + id);
    assert.equal(req.headers["x-appwrite-mode"], "admin");
    assert.equal(req.headers["x-appwrite-key"], undefined);
    reads++;
    return send({ total: 0, buckets: [] });
  }
  res.writeHead(404);
  res.end();
});
fixture.listen(0, host);
await once(fixture, "listening");
const endpoint = "http://" + host + ":" + fixture.address().port + "/v1";
const issuer = endpoint + "/oauth2/console";
const tokens = { a: token("a"), b: token("b") };
const binary = process.argv[2] ?? "target/release/mcp-server-appwrite";
const launched = performance.now();
const child = spawn(
  binary,
  ["--transport", "http"],
  {
    stdio: ["ignore", "ignore", load ? "ignore" : "inherit"],
    env: {
      ...flags,
      OPENBLAS_NUM_THREADS: "1",
      MCP_RUST: "0",
      DOCS_SEARCH_MIN_SCORE: "-1",
      PATH: process.env.PATH,
      PYTHON_DOTENV_DISABLED: "1",
      APPWRITE_ENDPOINT: endpoint,
      OPENAI_API_KEY: "fixture",
      OPENAI_BASE_URL: endpoint,
      MCP_PUBLIC_URL: base,
      HOST: host,
      PORT: String(port),
      OTEL_EXPORTER_OTLP_ENDPOINT: endpoint.slice(0, -3),
      OTEL_METRIC_EXPORT_INTERVAL: load ? "60000" : "250",
    },
  },
);
let sequence = 0;
async function call(method, params = {}, bearer = tokens.a, path = "/") {
  const headers = {
    "content-type": "application/json",
    accept: "application/json, text/event-stream",
    "mcp-method": method,
    "mcp-protocol-version": "2026-07-28",
  };
  if (bearer) headers.authorization = "Bearer " + bearer;
  if (params.name) headers["mcp-name"] = params.name;
  const body = JSON.stringify({
    id: ++sequence,
    jsonrpc: "2.0",
    method,
    params: {
      ...params,
      _meta: {
        "io.modelcontextprotocol/protocolVersion": "2026-07-28",
        "io.modelcontextprotocol/clientInfo": { name: "fixture", version: "1" },
        "io.modelcontextprotocol/clientCapabilities":
          params.name === "appwrite_show"
            ? { extensions: { "io.modelcontextprotocol/ui": {} } }
            : {},
      },
    },
  });
  const r = await fetch(base + path, {
    method: "POST",
    headers,
    body,
    signal: AbortSignal.timeout(10000),
  });
  if (r.status === 401) return r.status;
  const content = await r.text();
  assert.equal(r.status, 200, content.slice(0, 300));
  const result = JSON.parse(content);
  assert.ok(result.result && !result.result.isError, content.slice(0, 240));
  return result.result;
}
try {
  for (let i = 0; i < 200; i++) {
    if (child.exitCode !== null) throw Error("Server startup failed");
    if (
      await fetch(base + "/healthz").then(
        (r) => r.ok,
        () => false,
      )
    )
      break;
    await sleep(100);
  }
  const startup = performance.now() - launched;
  if (events) {
    for (const keys of [undefined, "fixture:invalid"]) {
      const bad = spawnSync(binary, ["--transport", "http"], {
        env: {
          ...flags,
          MCP_EVENTS_SEALING_KEYS: keys,
          PYTHON_DOTENV_DISABLED: "1",
          APPWRITE_ENDPOINT: endpoint,
          MCP_PUBLIC_URL: base,
          HOST: host,
          PORT: "0",
        },
        timeout: 10000,
        encoding: "utf8",
      });
      assert.ifError(bad.error);
      assert.equal(bad.status, 1);
      assert.match(bad.stderr, /MCP_EVENTS_SEALING_KEYS/);
    }
    assert.equal(await call("events/list", {}, ""), 401);
    const catalog = (await call("events/list")).events;
    assert.equal(catalog.length, 6);
    assert.deepEqual(catalog[0].delivery, ["webhook", "push"]);
    const method = "events/stream";
    const name = "users.user.created";
    const subscribe = (bearer) =>
      fetch(base + "/", {
        method: "POST",
        headers: {
          authorization: "Bearer " + bearer,
          "content-type": "application/json",
          accept: "application/json, text/event-stream",
          "mcp-method": method,
          "mcp-protocol-version": "2026-07-28",
        },
        signal: AbortSignal.timeout(10000),
        body: JSON.stringify({
          id: 42,
          jsonrpc: "2.0",
          method,
          params: { name, arguments: { project_id: "a" } },
        }),
      });
    const stream = await subscribe(tokens.a);
    const reader = stream.body.getReader();
    const read = async () =>
      JSON.parse(
        new TextDecoder()
          .decode((await reader.read()).value)
          .trim()
          .replace(/^data: */, ""),
      );
    assert.equal((await read()).method, "notifications/events/active");
    const body = JSON.stringify({
      $id: "user",
      email: "private@example.invalid",
    });
    const signature = createHmac("sha1", hook.secret)
      .update(hook.url + body)
      .digest("base64");
    const signedHook = hook;
    const send = (signature) =>
      fetch(signedHook.url, {
        method: "POST",
        body,
        headers: {
          authorization:
            "Basic " +
            Buffer.from(signedHook.authUsername + ":" + signedHook.authPassword).toString(
              "base64",
            ),
          "x-appwrite-webhook-signature": signature,
          "x-appwrite-webhook-project-id": "a",
          "x-appwrite-webhook-events": "users.*.create",
        },
      });
    assert.equal((await send("invalid")).status, 401);
    const delivered = await send(signature);
    assert.equal(delivered.status, 200);
    const event = await read();
    assert.equal(event.method, "notifications/events/event");
    assert.deepEqual(await delivered.json(), {
      status: "accepted",
      eventId: event.params.eventId,
    });
    assert.deepEqual(event.params.data, { user_id: "user", created_at: null });
    assert.equal(
      event.params._meta["io.modelcontextprotocol/subscriptionId"],
      42,
    );
    await reader.cancel();
    for (let i = 0; i < 60 && hook; i++) await sleep(50);
    assert.equal(hook, undefined, "stream cleanup");
    const expiring = await subscribe(
      token("a", { exp: Math.floor(Date.now() / 1000) + 58 }),
    );
    const frames = (await expiring.text())
      .split(/\r?\n/)
      .filter((s) => s.startsWith("data:"))
      .map((s) => JSON.parse(s.slice(5)));
    assert.equal(frames[0].method, "notifications/events/active");
    assert.deepEqual(frames.slice(1), [
      { jsonrpc: "2.0", id: 42, result: { _meta: {} } },
    ]);
    for (let i = 0; i < 60 && hook; i++) await sleep(50);
    assert.equal(hook, undefined, "expired stream cleanup");
    // Appwrite pauses webhooks on consecutive non-2xx responses. Report
    // drops in the JSON body and OTLP even though the POST is acknowledged.
    const checkDrop = async (reason) => {
      const response = await send(signature);
      assert.equal(response.status, 200);
      assert.deepEqual(await response.json(), { status: "dropped", reason });
    };
    await checkDrop("no_listener");
    const stopped = once(redis, "exit");
    redis.kill();
    await stopped;
    await checkDrop("bus_error");
    for (let i = 0; i < 50 && !metrics.includes("bus_error"); i++)
      await sleep(100);
    for (const key of ["mcp.events.ingress", "no_listener", "bus_error"])
      assert.ok(metrics.includes(key), "missing " + key);
    console.log("Invalid sealing keys and Redis outage handling passed");
    console.log("Clean final JSON-RPC response on token expiry passed");
    console.log(
      "Signed ingress, event projection, Redis push and stream cancellation passed",
    );
  }
  for (const bearer of [
    "",
    token("a", { aud: "different" }),
    token("a", { exp: 1 }),
  ])
    assert.equal(await call("tools/list", {}, bearer), 401);
  assert.ok(
    (await call("tools/list", {}, tokens.a, "/mcp")).tools.some(
      (t) => t.name === "appwrite_call_tool",
    ),
  );
  assert.deepEqual(
    (await call("tools/list", {}, "", "/docs/mcp")).tools.map((t) => t.name),
    ["appwrite_search_docs"],
  );
  await Promise.all(
    Array.from({ length: 16 }, (_, i) => {
      const id = i % 2 ? "a" : "b";
      return call(
        "tools/call",
        {
          name: "appwrite_call_tool",
          arguments: {
            tool_name: "storage_list_buckets",
            project_id: id,
            environment_id: "qa-" + id,
          },
        },
        tokens[id],
      );
    }),
  );
  assert.equal(reads, 16);
  if (!load) {
    const context = await call("tools/call", {
      name: "appwrite_get_context",
      arguments: {
        project_id: "a",
        environment_id: "qa-a",
        service_detail: "samples",
        sample_limit: 25,
      },
    });
    const [project] = JSON.parse(context.content[0].text).projects;
    assert.equal(project.name, "QA only");
    assert.equal(project.environmentId, "qa-a");
    assert.equal(project.environments[0].$id, "qa-a");
    assert.equal(project.services.teams.items.length, 25);
    const show = async (args) =>
      (
        await call("tools/call", {
          name: "appwrite_show",
          arguments: { project_id: "a", environment_id: "qa-a", ...args },
        })
      ).structuredContent;
    const analytics = (args) =>
      show({ view: "analytics", property_id: "web", ...args });
    const overview = await analytics({ panel: "overview" });
    assert.equal(overview.totals.visitors, 5);
    assert.equal(overview.series.visitors.length, 7);
    assert.equal(overview.series.visitors.at(-1), 5);
    assert.equal(overview.change.visitors, 0);
    const filtered = await analytics({
      dimension: "entryPage",
      filters: [{ attribute: "page", value: "/" }],
    });
    assert.equal(filtered.dimension, "page");
    assert.equal(filtered.totals.visits, null);
    assert.equal(filtered.totals.pageviews, 4);
    const bots = await analytics({ panel: "agents" });
    assert.equal(bots.split.bot.visitors, 5);
    assert.equal(bots.agents.rows[0].share, 100);
    const event = await analytics({ panel: "events" });
    assert.equal(event.event, "purchase");
    assert.equal(event.prop, "plan");
    assert.equal(event.totals.events, 8);
    const files = await show({
      view: "files",
      bucket_id: "album",
      file_id: "image",
      thumbnails: true,
    });
    assert.match(files.files[0].thumbnail, /^data:image\/webp;base64,/);
    assert.equal(files.files[1].thumbnail, null);
    assert.match(files.file.preview, /^data:image\/webp;base64,/);
    console.log(
      "Analytics, filters, thumbnails and partial preview failures passed",
    );
    console.log(
      "Scoped project metadata, parent environments and 25 samples passed",
    );
  }
  if (load) {
    const ticks = Number(execFileSync("getconf", ["CLK_TCK"]));
    const read = (name) =>
      readFileSync("/proc/" + child.pid + "/" + name, "utf8");
    function cpu() {
      const data = read("stat").split(") ")[1].split(" ");
      return ((Number(data[11]) + Number(data[12])) * 1000) / ticks;
    }
    const rss = () => Number(read("status").match(/VmRSS:\s+(\d+)/)[1]) / 1024;
    const mix = (i) => {
      const j = (i * 37) % 100;
      if (j < 40) return call("tools/list");
      if (j < 54) return call("resources/list");
      if (j < 87)
        return call("tools/call", {
          name: "appwrite_call_tool",
          arguments: {
            tool_name: "storage_list_buckets",
            project_id: "a",
            environment_id: "qa-a",
          },
        });
      if (j < 98)
        return call("tools/call", {
          name: "appwrite_search_tools",
          arguments: { query: "list storage buckets" },
        });
      return call("tools/call", {
        name: "appwrite_search_docs",
        arguments: { query: "create a database" },
      });
    };
    for (let i = 0; i < 100; i++) await mix(i);
    for (const workers of (process.env.WORKERS || "1,4,16,32")
      .split(",")
      .map(Number)) {
      const rate = Number(process.env.RATE || 0);
      const sizes = [rss()];
      const sample = setInterval(() => sizes.push(rss()), 50);
      const startCpu = cpu(),
        start = performance.now(),
        latency = [];
      let next = 0,
        errors = 0;
      async function worker() {
        while (next < load) {
          const i = next++;
          const due = rate ? start + (i * 1000) / rate : performance.now();
          if (due > performance.now()) await sleep(due - performance.now());
          try {
            await mix(i);
            latency.push(performance.now() - due);
          } catch (e) {
            if (!errors) console.error(String(e).slice(0, 200));
            errors++;
          }
        }
      }
      await Promise.all(Array.from({ length: workers }, worker));
      const elapsed = performance.now() - start;
      const time = cpu() - startCpu;
      clearInterval(sample);
      sizes.push(rss());
      latency.sort((a, b) => a - b);
      console.log(
        JSON.stringify({
          workers,
          rate,
          delay,
          n: load,
          errors,
          trial: process.env.TRIAL,
          build: process.env.BUILD,
          startup_ms: startup,
          rps: (latency.length * 1000) / elapsed,
          cpu_ms: time / load,
          rss_mib: [sizes[0], Math.max(...sizes), sizes.at(-1)],
          ms: [0.5, 0.9, 0.95, 0.99].map(
            (q) => latency[Math.ceil(q * latency.length) - 1],
          ),
        }),
      );
    }
  } else {
    for (let i = 0; i < 50 && !metrics.includes("mcp.tool.duration"); i++)
      await sleep(100);
    for (const key of [
      "mcp.tool.duration",
      "mcp.messages.received",
      "mcp.tool.calls",
      "client_id",
      "tool_name",
    ])
      assert.ok(metrics.includes(key), "missing " + key);
    assert.ok(!metrics.includes(tokens.a));
    console.log(
      "Hosted OAuth, docs, concurrent project headers and OTLP passed",
    );
  }
} finally {
  child.kill();
  redis?.kill();
  fixture.closeAllConnections();
  fixture.close();
}
