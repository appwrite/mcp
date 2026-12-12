// Nearest-rank request percentiles are recorded by the client. A trial pair,
// not a request, is the independent unit for estimating uncertainty.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";

const groups = new Map();
for (const line of readFileSync(process.argv[2], "utf8").trim().split("\n")) {
  const row = JSON.parse(line);
  const key = [row.transport ?? "http", row.workers, row.rate, row.delay, row.n].join("/");
  if (!groups.has(key)) groups.set(key, new Map());
  const pairs = groups.get(key);
  const trial = String(row.trial);
  if (!pairs.has(trial)) pairs.set(trial, {});
  const pair = pairs.get(trial);
  assert(["rust", "python"].includes(row.build) && !pair[row.build]);
  assert.equal(row.errors, 0, "Inspect error trials before comparing performance");
  pair[row.build] = [
    row.rps, ...row.ms, row.cpu_ms, ...row.rss_mib, row.startup_ms,
  ];
  assert(pair[row.build].every(Number.isFinite));
}
const median = xs => xs.toSorted((a, b) => a - b)[2];
const mean = xs => xs.reduce((a, b) => a + b) / xs.length;
const names = ["rps", "p50", "p90", "p95", "p99", "cpu_ms", "warm_mib", "peak_mib", "end_mib", "launch_ms"];
for (const [key, pairs] of groups) {
  assert.equal(pairs.size, 5);
  console.log("\n" + key);
  console.log("metric  python  rust  change%  pairedMeanDiff  sdDiff  95%CI");
  for (const [index, name] of names.entries()) {
    const rows = [...pairs.values()];
    const a = median(rows.map(p => p.python[index]));
    const b = median(rows.map(p => p.rust[index]));
    const delta = rows.map(p => p.rust[index] - p.python[index]);
    const avg = mean(delta);
    const sd = Math.sqrt(delta.reduce((v, d) => v + (d - avg) ** 2, 0) / 4);
    const half = 2.776445 * sd / Math.sqrt(5);
    console.log(name, ...[a, b, (b/a - 1)*100, avg, sd, avg-half, avg+half].map(v => v.toFixed(3)));
  }
}
