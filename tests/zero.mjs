// Drive a credential-free stdio session against loopback only.
import { spawn } from "node:child_process";
import { createServer } from "node:http";
import { once } from "node:events";
import { createInterface } from "node:readline";
import assert from "node:assert/strict";

let error = "project_key_expired",
  gone = false,
  checks = 0,
  created = 0;
const fixture = createServer((req, res) => {
  const reply = (status, data) => {
    res.writeHead(status, { "content-type": "application/json" });
    res.end(JSON.stringify(data));
  };
  if (req.url === "/v1/zero") {
    created++;
    return reply(201, {
      $id: "example",
      projectId: "demo",
      secret: "fixture",
      apiKey: "fixture-key",
      endpoint,
      extensionsRemaining: created === 1 ? 1 : 0,
      expiresAt: "2030-01-01",
      claimBy: "2030-01-02",
    });
  }
  if (req.url.startsWith("/v1/zero/example?")) {
    checks++;
    assert.equal(
      new URL(req.url, endpoint).searchParams.get("secret"),
      "fixture",
    );
    return gone
      ? reply(404, { type: "zero_not_found" })
      : reply(200, { status: "active" });
  }
  assert.equal(req.headers["x-appwrite-project"], "demo");
  const code = error === "general_unknown" ? 500 : 401;
  reply(code, { code, type: error, message: "request failed" });
});
fixture.listen(0, "127.0.0.1");
await once(fixture, "listening");
const endpoint = "http://127.0.0.1:" + fixture.address().port + "/v1";
const child = spawn(
  process.argv[2] ?? "target/release/mcp-server-appwrite",
  [],
  {
    stdio: ["pipe", "pipe", "inherit"],
    env: {
      PATH: process.env.PATH,
      PYTHON_DOTENV_DISABLED: "1",
      APPWRITE_ENDPOINT: endpoint,
    },
  },
);
const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
const watchdog = setTimeout(() => child.kill(), 30000);
let id = 0;
async function request(method, params, notify = false) {
  child.stdin.write(
    JSON.stringify({
      jsonrpc: "2.0",
      method,
      params,
      ...(notify ? {} : { id: ++id }),
    }) + "\n",
  );
  if (notify) return;
  const response = JSON.parse((await lines.next()).value);
  assert.equal(response.id, id);
  assert.ok(response.result, JSON.stringify(response.error));
  return response.result;
}
const call = (name, args = {}) =>
  request("tools/call", { name: "appwrite_" + name, arguments: args });
async function failed() {
  const result = await call("call_tool", { tool_name: "storage_list_buckets" });
  assert.ok(result.isError);
  return result.content[0].text;
}
try {
  await request("initialize", {
    protocolVersion: "2025-11-25",
    capabilities: {},
    clientInfo: { name: "zero-test", version: "1" },
  });
  await request("notifications/initialized", {}, true);
  assert.ok(!(await call("create_zero_project")).isError);
  assert.match(await failed(), /appwrite_extend_zero_project/);
  error = "zero_expired";
  assert.match(await failed(), /claimLink/);
  error = "general_unknown";
  assert.doesNotMatch(await failed(), /claimed or deleted/);
  assert.equal(checks, 1);
  gone = true;
  error = "project_not_found";
  assert.match(await failed(), /APPWRITE_PROJECT_ID and APPWRITE_API_KEY/);
  assert.equal(checks, 2);
  assert.match(await failed(), /appwrite_create_zero_project/);
  assert.ok(!(await call("create_zero_project")).isError);
  error = "zero_expired";
  assert.match(await failed(), /cannot be extended again/);
  console.log("Zero expiry, claim, status verification and reset passed");
} finally {
  child.stdin.end();
  fixture.close();
  if (child.exitCode === null) await once(child, "exit");
  clearTimeout(watchdog);
}
