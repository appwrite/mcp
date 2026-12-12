// End-to-end stdio fixture. No external API or credentials.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { once } from "node:events";
import { createInterface } from "node:readline";
import { readFileSync } from "node:fs";
import assert from "node:assert/strict";

const item = {
  $id: "example",
  $createdAt: "2026-01-01",
  $updatedAt: "2026-01-01",
  $permissions: [],
  fileSecurity: false,
  name: "Example",
  enabled: true,
  maximumFileSize: 5_000_000,
  allowedFileExtensions: ["jpg", "png", "pdf"],
  compression: "none",
  encryption: true,
  antivirus: true,
  transformations: true,
  totalSize: 0,
  description: "x".repeat(400),
  stripMetadata: false,
};
let writes = 0,
  accepted = 0;
const selected = {
  code: "product-code",
  uri: "catalog://item",
  secret: "ordinary-column",
};
const rows = "/v1/tablesdb/db/tables/table/rows";
const fixture = createServer(async (req, res) => {
  let data = "";
  for await (const chunk of req) data += chunk;
  const path = req.url.split("?")[0];
  const send = (body) => {
    res.writeHead(200, { "content-type": "application/json" });
    res.end(JSON.stringify(body));
  };
  if (path === "/v1/embeddings")
    return send({ data: [{ embedding: [1, ...Array(1535).fill(0)] }] });
  assert.equal(req.headers["x-appwrite-project"], "bench");
  assert.equal(req.headers["x-appwrite-key"], "fixture");
  if (path === "/v1/project") return send({ $id: "bench", name: "Fixture" });
  if (path === rows || path === rows + "/one") {
    if (req.url.includes("select"))
      return send(path === rows ? { rows: [selected] } : selected);
    return send({ ...selected, $id: "one" });
  }
  if (accepted && path === "/v1/users")
    return send({
      total: 1,
      users: [
        { $id: "a", password: "fixture-only", prefs: { code: "visible" } },
      ],
    });
  if (path === "/v1/storage/buckets") {
    if (req.method === "POST" && JSON.parse(data).bucketId === "schema-drift") {
      accepted++;
      return send({
        $id: "created",
        name: ["unexpected"],
        secret: "mask-this-value",
      });
    }
    if (req.method === "POST") {
      assert.equal(
        req.headers["x-appwrite-reason"],
        "Exercise%20local%20fixture",
      );
      assert.deepEqual(JSON.parse(data), {
        bucketId: "example",
        name: "Example",
      });
      writes++;
      return send(item);
    }
    return send({ total: 80, buckets: Array(80).fill(item) });
  }
  return send({ total: 0 });
});
fixture.listen(0, "127.0.0.1");
await once(fixture, "listening");
const url = "http://127.0.0.1:" + fixture.address().port + "/v1";
const child = spawn(
  process.argv[2] ?? "target/release/mcp-server-appwrite",
  [],
  {
    stdio: ["pipe", "pipe", "inherit"],
    env: {
      PATH: process.env.PATH,
      PYTHON_DOTENV_DISABLED: "1",
      APPWRITE_PROJECT_ID: "bench",
      APPWRITE_API_KEY: "fixture",
      APPWRITE_ENDPOINT: url,
      OPENAI_API_KEY: "fixture",
      OPENAI_BASE_URL: url,
      DOCS_SEARCH_MIN_SCORE: "-1",
    },
  },
);
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
const watchdog = setTimeout(() => {
  child.kill();
  throw Error("stdio timeout");
}, 60000);
let id = 0;
const responses = [];
function send(method, params, notify = false) {
  child.stdin.write(
    JSON.stringify({
      jsonrpc: "2.0",
      method,
      params,
      ...(notify ? {} : { id: ++id }),
    }) + "\n",
  );
}
async function request(method, params = {}) {
  send(method, params);
  const msg = JSON.parse((await lines.next()).value);
  assert.equal(msg.id, id);
  assert.ok(msg.result, JSON.stringify(msg.error));
  responses.push(msg.result);
  return msg.result;
}
const call = (name, args) =>
  request("tools/call", { name: "appwrite_" + name, arguments: args });
const search = (i) =>
  call("search_tools", {
    query: [
      "list storage buckets",
      "create database table",
      "update row permissions",
      "policy",
      "users_get",
      "get file preview",
    ][i % 6],
  });
try {
  await request("initialize", {
    protocolVersion: "2025-11-25",
    capabilities: {},
    clientInfo: { name: "e2e", version: "1" },
  });
  send("notifications/initialized", {}, true);
  await request("tools/list");
  await request("resources/list");
  const read = await call("call_tool", { tool_name: "storage_list_buckets" });
  responses.pop();
  const uri = read.content[0].text.match(/stored at (\S+)\. Use/)[1];
  const stored = await request("resources/read", { uri });
  assert.equal(
    JSON.parse(JSON.parse(stored.contents[0].text)[0].text).buckets.length,
    80,
  );
  await call("call_write_tool", {
    tool_name: "storage_create_bucket",
    confirm_write: true,
    reason: "Exercise local fixture",
    arguments: { bucket_id: "example", name: "Example" },
  });
  await call("get_context", {});
  await search(6);
  assert.equal(
    (await call("call_tool", { tool_name: "storage_create_bucket" })).isError,
    true,
  );
  await call("search_docs", { query: "create a database" });
  for (let i = 9; i <= 14; i++) await search(i);
  assert.equal(writes, 1);
  assert.deepEqual(
    responses.filter((x) => x.isError),
    [responses[7]],
  );
  if (process.argv[3]) {
    function normalize(rows) {
      rows[0].serverInfo.version = "VERSION";
      const ids = new Map();
      return JSON.parse(
        JSON.stringify(rows)
          .replace(/http:\/\/127\.0\.0\.1:\d+\/v1/g, "LOCAL")
          .replace(/appwrite:\/\/operator\/results\/[\da-f-]{36}/g, (id) => {
            if (!ids.has(id)) ids.set(id, ids.size);
            return "result-" + ids.get(id);
          }),
      );
    }
    const reference = normalize(
      JSON.parse(readFileSync(process.argv[3], "utf8")),
    );
    assert.equal(reference.length, responses.length);
    normalize(responses).forEach((value, i) =>
      assert.deepEqual(value, reference[i], "response " + i),
    );
  }
  const count = responses.length;
  const drift = await call("call_write_tool", {
    tool_name: "storage_create_bucket",
    confirm_write: true,
    reason: "Exercise local fixture",
    arguments: { bucket_id: "schema-drift", name: "Example" },
  });
  assert.equal(accepted, 1);
  assert.ok(!drift.isError);
  const warning = drift.content[0].text;
  assert.match(warning, /Do not retry/);
  assert.match(warning, /created/);
  assert.match(warning, /secretFingerprint/);
  assert.ok(!warning.includes("mask-this-value"));
  async function payload(tool_name, args = {}, reveal_secrets = false) {
    const r = await call("call_tool", {
      tool_name,
      arguments: args,
      reveal_secrets,
    });
    assert.ok(!r.isError, r.content[0].text);
    return JSON.parse(r.content[0].text);
  }
  const target = { database_id: "db", table_id: "table" };
  const select = { method: "select", values: Object.keys(selected) };
  assert.deepEqual(
    await payload("tables_db_get_row", {
      ...target,
      row_id: "one",
      queries: [JSON.stringify(select)],
    }),
    selected,
  );
  assert.deepEqual(
    await payload("tables_db_list_rows", { ...target, queries: [select] }),
    { rows: [selected] },
  );
  const full = await payload("tables_db_get_row", { ...target, row_id: "one" });
  for (const key of Object.keys(selected))
    assert.equal(full[key], selected[key]);
  const user = (await payload("users_list")).users[0];
  assert.equal(user.password, "[redacted]");
  assert.match(user.passwordFingerprint, /^sha256:[a-f0-9]{12}$/);
  assert.equal(user.prefs.code, "visible");
  assert.equal(
    (await payload("users_list", {}, true)).users[0].password,
    "fixture-only",
  );
  console.log("Passed " + count + " stdio checks and 6 data-integrity checks");
} finally {
  clearTimeout(watchdog);
  fixture.close();
  child.stdin.end();
  const timer = setTimeout(() => child.kill(), 5000);
  if (child.exitCode === null) await once(child, "exit");
  clearTimeout(timer);
  assert.equal(child.exitCode, 0);
}
