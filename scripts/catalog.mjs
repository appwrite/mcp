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
  if (transport.endsWith("upload")) {
    const k = extract(/params,\s*"(\w+)"/);
    params[k] = resolve(k);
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
  };
}
for (const mode of ["http", "stdio"]) {
  const profile = contract[mode];
  const names = new Set();
  const summary = new Map(
    JSON.parse(profile.catalog).map((s) => [s.tool_name, s]),
  );
  for (const route of profile.routes) {
    const { name } = route;
    assert(!names.has(name) && hosted.has(name), name);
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
    if (nested || type === "i64" || type === "u64") fields.push([key, nested]);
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
  "let mut value = match tool {",
];
for (const m of sorted(models))
  lines.push(`${cases(m)} => model::<appwrite_console::models::${m}>(data)?,`);
lines.push("_=>return Ok(data.clone()),", "};", "match tool {");
for (const m of sorted(models))
  if (rules.has(m)) lines.push(`${cases(m)} => numbers("${m}", &mut value),`);
lines.push(
  "_=>(),",
  "}",
  "Ok(value)",
  "}",
  "fn numbers(name:&str,v:&mut V){",
  "if let Some(items)=v.as_array_mut(){for item in items {numbers(name,item)}return}",
  "let Some(obj)=v.as_object_mut() else {return};",
  "match name {",
);
for (const m of sorted(rules)) {
  lines.push(`"${m}"=>{`);
  for (const [key, nested] of rules.get(m)) {
    const get = `if let Some(field)=obj.get_mut("${key}")`;
    lines.push(
      nested
        ? `${get}{numbers("${nested}",field)}`
        : `${get} && let Some(x)=field.as_f64(){*field=json!(x);}`,
    );
  }
  lines.push("},");
}
lines.push("_=>(),", "}", "}");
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
