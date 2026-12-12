// End-to-end stdio fixture. No external API or credentials.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { once } from "node:events";
import { createInterface } from "node:readline";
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
  assert.equal(req.headers["x-appwrite-project"], "fixture-project");
  assert.equal(req.headers["x-appwrite-key"], "fixture");
  if (path === "/v1/project") return send({ $id: "fixture-project", name: "Fixture" });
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
      APPWRITE_PROJECT_ID: "fixture-project",
      APPWRITE_API_KEY: "fixture",
      APPWRITE_ENDPOINT: url,
    },
  },
);
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
const watchdog = setTimeout(() => {
  child.kill();
  throw Error("stdio timeout");
}, 60000);
let id = 0;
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
  return msg.result;
}
const call = (name, args) =>
  request("tools/call", { name: "appwrite_" + name, arguments: args });
try {
  await request("initialize", {
    protocolVersion: "2025-11-25",
    capabilities: {},
    clientInfo: { name: "e2e", version: "1" },
  });
  send("notifications/initialized", {}, true);
  const read = await call("call_tool", { tool_name: "storage_list_buckets" });
  const uri = read.content[0].text.match(/stored at (\S+)\. Use/)[1];
  const stored = await request("resources/read", { uri });
  assert.equal(
    JSON.parse(JSON.parse(stored.contents[0].text)[0].text).buckets.length,
    80,
  );
  const created = await call("call_write_tool", {
    tool_name: "storage_create_bucket",
    confirm_write: true,
    reason: "Exercise local fixture",
    arguments: { bucket_id: "example", name: "Example" },
  });
  assert.ok(!created.isError, created.content[0].text);
  assert.equal(
    (await call("call_tool", { tool_name: "storage_create_bucket" })).isError,
    true,
  );
  assert.equal(writes, 1);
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
  console.log("Stdio resources, writes, projections and redaction passed");
} finally {
  clearTimeout(watchdog);
  fixture.close();
  child.stdin.end();
  const timer = setTimeout(() => child.kill(), 5000);
  if (child.exitCode === null) await once(child, "exit");
  clearTimeout(timer);
  assert.equal(child.exitCode, 0);
}
