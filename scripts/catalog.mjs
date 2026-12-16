// The operator contract (schemas, exposure and write policy) is reviewed in
// catalog.json. Rebuild all SDK-derived fields without trusting the old ones.
// The generator has no third-party JS dependencies and never executes SDK code.
import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

process.chdir(fileURLToPath(new URL("..", import.meta.url)));
const read = (file) => readFileSync(file, "utf8");
const check = process.argv[2] === "--check";
assert(
  check || process.argv[2] === undefined,
  "Usage: node scripts/catalog.mjs [--check]",
);
const meta = JSON.parse(
  execFileSync("cargo", ["metadata", "--locked", "--format-version", "1"], {
    maxBuffer: 32 * 1024 * 1024,
  }),
);
const dep = meta.resolve.nodes
  .find((n) => n.id === meta.resolve.root)
  .deps.find((d) => d.name === "appwrite_console");
const sdk = meta.packages.find((p) => p.id === dep.pkg);
const src = join(dirname(sdk.manifest_path), "src");
const contract = JSON.parse(read("generated/catalog.json"));

// Claude Code truncates server instructions at 4,096 characters, including
// the notice that src/main.rs prepends for deprecated launch flags.
const blocks = JSON.parse(
  read("src/mcp_server_appwrite/assets/instructions.json"),
);
const notice = contract.notice.replace(
  "FLAGS",
  contract.legacy.map((flag) => `--${flag}`).join(" "),
);
function renderInstructions(profile, connection, ...details) {
  for (const docs of ["", "docs"]) {
    const name = `${connection === "zero" ? "zero" : ""}${docs}surface`;
    const text = ["purpose", docs, connection, "calls", ...details]
      .filter(Boolean)
      .map((key) => blocks[key].join("\n"))
      .join("\n\n");
    const label = `${connection} ${name} instructions`;
    assert(text.length <= 2048, `${label} exceed 2,048 characters`);
    assert(
      `${notice}\n\n${text}`.length <= 4096,
      `${label} exceed 4,096 characters with legacy flags`,
    );
    profile[name].instructions = text.split("\n");
  }
}
renderInstructions(contract.http, "hosted", "scope", "files");
renderInstructions(contract.stdio, "key", "local");
renderInstructions(contract.stdio, "zero", "lifecycle", "local");

// The Rust crate does not expose OpenAPI format markers. Only store the
// password aliases needed for redaction, never the spec or its examples.
const fieldsPath = "scripts/secret-fields.json";
const secrets = process.env.CONSOLE_OPENAPI ? {} : JSON.parse(read(fieldsPath));
const schemas = process.env.CONSOLE_OPENAPI
  ? new Map(
      Object.entries(
        JSON.parse(read(process.env.CONSOLE_OPENAPI)).components.schemas,
      ).map(([name, schema]) => [name.toLowerCase(), schema]),
    )
  : undefined;
const checked = new Set();
const methods = new Map(),
  models = new Map(),
  rules = new Map();
const sorted = (map) => [...map.keys()].sort();
function sources(dir) {
  return readdirSync(join(src, dir))
    .filter((f) => f.endsWith(".rs"))
    .sort()
    .map((f) => [f.slice(0, -3), read(join(src, dir, f))]);
}
for (const [service, source] of sources("services")) {
  const functions = [
    ...source.matchAll(/pub async fn (\w+)\b([\s\S]*?)\n    }/g),
  ];
  assert.equal(
    functions.length,
    source.match(/pub async fn /g)?.length ?? 0,
    service,
  );
  for (const [, method, body] of functions) {
    const tool = service + "_" + method;
    assert(!methods.has(tool), tool);
    methods.set(tool, body);
    const model = body.match(/Result<crate::models::(\w+)>/)?.[1];
    if (model) models.set(model, [...(models.get(model) ?? []), tool]);
  }
}
// QR login has no operator contract. Never expose a newly added SDK method
// until its scope, authorization, write confirmation and redaction are reviewed.
const hidden = [
  "account_create_qr_token",
  "account_get_qr_token",
  "account_get_qr_token_status",
  "account_update_qr_token_status",
];
const hosted = new Set(contract.http.routes.map((r) => r.name));
assert.deepEqual(
  sorted(methods).filter((t) => !hosted.has(t)),
  hidden,
  "Review SDK methods missing from the operator policy",
);
const normalize = (key) => key.toLowerCase().replaceAll("_", "");
function binding(route) {
  const { name, schema } = route;
  const body = methods.get(name);
  assert(body, "Missing SDK method " + name);
  const extract = (pattern) => {
    const value = body.match(pattern)?.[1];
    assert(value, "Unrecognized SDK layout for " + name + " " + pattern);
    return value;
  };
  const path = extract(/let path =\s*"([^"]+)"/);
  const method = extract(/Method::(\w+)/);
  const transport = extract(
    /\.(call(?:_text|_location|_bytes)?|(?:single_)?upload)\(/,
  );
  const keys = new Map(
    Object.keys(schema.properties).map((k) => [normalize(k), k]),
  );
  // MCP applies this choice through sites_update_analytics after creation.
  // A future SDK parameter of the same name must go through review.
  if (name === "sites_create") keys.delete("analytics");
  const resolve = (k) => {
    const key = normalize(k);
    const field =
      keys.get(key) ?? (k === "project_id" ? "$project" : keys.get("x" + key));
    assert(field, `Unmapped SDK parameter ${name}.${k}`);
    return field;
  };
  const paths = {},
    params = {};
  for (const [, k] of path.matchAll(/\{(\w+)\}/g)) paths[k] = resolve(k);
  for (const [, k] of body.matchAll(/params.insert\(\s*"(\w+)"/g))
    params[k] = resolve(k);
  let uploadField;
  if (transport.endsWith("upload")) {
    const k = extract(/params,\s*"(\w+)"/);
    params[k] = resolve(k);
    uploadField = k;
  }
  // Existing clients can still send the legacy image parameter.
  if (name === "sandboxes_create" && keys.has("image")) params.image = "image";
  const bound = new Set([...Object.values(paths), ...Object.values(params)]);
  for (const key of keys.values())
    assert(bound.has(key), `Unmapped operator argument ${name}.${key}`);
  return {
    method,
    path,
    paths,
    params,
    binary: transport === "call_bytes",
    transport,
    multipart: body.includes("multipart/form-data"),
    upload_field: uploadField,
  };
}
for (const mode of ["http", "stdio"]) {
  const profile = contract[mode];
  const names = new Set();
  const summary = new Map(profile.catalog.map((s) => [s.tool_name, s]));
  assert.equal(summary.size, profile.catalog.length, "Duplicate catalog entry");
  for (const route of profile.routes) {
    const { name } = route;
    assert(!names.has(name) && hosted.has(name), name);
    assert(
      Array.isArray(route.body) &&
        route.body.every(
          (line) => typeof line === "string" && !line.includes("\n"),
        ),
      `Expected search result lines for ${name}`,
    );
    names.add(name);
    const item = summary.get(name);
    assert.equal(
      item.call_tool,
      route.mutating ? "appwrite_call_write_tool" : "appwrite_call_tool",
      name,
    );
    assert.deepEqual(item.required, route.required, name);
    assert.deepEqual(route.schema.required ?? [], route.required, name);
    Object.assign(route, binding(route));
  }
  assert.equal(names.size, summary.size);
}

for (const [, source] of sources("models")) {
  const model = source.match(/pub struct (\w+)/)?.[1];
  if (!model) continue;
  if (schemas) {
    const definition = schemas.get(model.toLowerCase());
    const names = Object.entries(definition?.properties ?? {})
      .filter(
        ([, p]) => p.format === "password" || p.items?.format === "password",
      )
      .map(([key]) => key)
      .sort();
    if (names.length) secrets[model] = names;
  }
  if (secrets[model]) {
    for (const key of secrets[model])
      assert(
        source.includes(`rename = "${key}"`),
        `Missing secret field ${model}.${key}`,
      );
    checked.add(model);
  }
  const fields = [];
  for (const [, key, type] of source.matchAll(
    /#\[serde\(rename = "([^"]+)"\)\]\s*(?:#\[serde\([^\n]+\]\s*)*pub \w+: ([^,\n]+)/g,
  )) {
    const nested = type.match(/crate::models::(\w+)/)?.[1];
    if (nested) fields.push([key, nested]);
  }
  if (fields.length) rules.set(model, fields);
}
const cases = (m) =>
  models
    .get(m)
    .sort()
    .map((t) => JSON.stringify(t))
    .join(" | ");
const lines = [
  "pub fn decode_model(tool: &str, data: &V) -> Response {",
  "match tool {",
];
for (const m of sorted(models))
  lines.push(`${cases(m)} => model::<appwrite_console::models::${m}>(data),`);
lines.push("_=>Ok(data.clone()),", "}", "}");
assert.equal(checked.size, Object.keys(secrets).length);
if (schemas) {
  for (const [name, definition] of schemas) {
    if (
      Object.values(definition.properties ?? {}).some(
        (p) => p.format === "password" || p.items?.format === "password",
      )
    ) {
      assert(
        [...checked].some((m) => m.toLowerCase() === name),
        "Unmapped password model " + name,
      );
    }
  }
}
contract.secrets = [...new Set(Object.values(secrets).flat())].sort();
const sensitive = new Set(Object.keys(secrets));
for (let size = -1; size !== sensitive.size; ) {
  size = sensitive.size;
  for (const [model, fields] of rules)
    if (fields.some(([, child]) => sensitive.has(child))) sensitive.add(model);
}
lines.push(
  "pub fn response_model(tool:&str)->Option<&'static str>{match tool {",
);
for (const m of sorted(models))
  if (sensitive.has(m)) lines.push(`${cases(m)}=>Some("${m}"),`);
lines.push(
  "_=>None,}}",
  "pub fn secret_fields(model:&str)->&'static [&'static str]{match model {",
);
for (const model of Object.keys(secrets).sort())
  lines.push(`"${model}"=>&${JSON.stringify(secrets[model])},`);
lines.push(
  "_=>&[],}}",
  "pub fn child_model(model:&str,key:&str)->Option<&'static str>{match (model,key) {",
);
for (const m of sorted(rules))
  for (const [key, child] of rules.get(m)) {
    if (sensitive.has(child))
      lines.push(`("${m}","${key}")=>Some("${child}"),`);
  }
lines.push("_=>None,}}");
const rust = execFileSync(
  "rustfmt",
  ["--edition", "2024", "--emit", "stdout"],
  { input: lines.join("\n"), encoding: "utf8" },
);
const sortedSecrets = Object.fromEntries(
  Object.keys(secrets)
    .sort()
    .map((m) => [m, secrets[m]]),
);
for (const [file, out] of [
  [fieldsPath, JSON.stringify(sortedSecrets, null, 2) + "\n"],
  ["generated/catalog.json", JSON.stringify(contract, null, 2) + "\n"],
  ["generated/models.rs", rust],
]) {
  if (check)
    assert(read(file) === out, `Stale ${file}. Run node scripts/catalog.mjs`);
  else writeFileSync(file, out);
}
console.log(
  `${sdk.name} ${sdk.version}: ${methods.size} methods, ${hosted.size} hosted, ${contract.stdio.routes.length} stdio, ${models.size} response models`,
);
