// node tools/ghost-bench/report.mjs ./raw >summary.csv
import {readFileSync, readdirSync} from "node:fs";
import {join} from "node:path";

const dir = process.argv[2] ?? "raw";
const variants = ["before", "legacy", "group"];
const samples = new Map(), runs = new Map(), counts = [500, 1000, 2000, 5000];
const columns = "ghosts,mode,sample,client_ms,prepared_ms,total_ms,quads,draw_calls";
for (const file of readdirSync(dir).sort()) {
  const match = /^(before|legacy|group)-([0-9]+)\.csv$/.exec(file);
  if (!match) continue;
  const [, variant, run] = match;
  const [header, ...lines] = readFileSync(join(dir, file), "utf8").trim().split(/\r?\n/);
  if (header !== columns) throw Error("Unexpected columns in " + file);
  const seen = new Map();
  for (const line of lines) {
    const [n, mode, ...raw] = line.split(",");
    const [i, client, prepared, total, quads, draws] = raw.map(Number);
    const key = [variant, n, mode].join(",");
    if (!counts.includes(+n) || !["still", "redraw", "move"].includes(mode) || raw.length !== 6 ||
        !(client > 0 && prepared >= client && total >= prepared && quads > +n && draws >= (mode === 'still' ? 0 : 1)) ||
        i !== (seen.get(key) ?? 0)) throw Error(file + " bad sample " + line);
    seen.set(key, i + 1);
    if (!samples.has(key)) samples.set(key, []);
    samples.get(key).push({run, client, prepared, total, quads, draws});
  }
  if (seen.size !== counts.length * 3) throw Error(file + " incomplete");
  const sizes = [...seen].map(([key, n]) => key.endsWith(",still") ? n / 4 : n);
  if (new Set(sizes).size !== 1) throw Error(file + " unmatched sample counts");
  runs.set(variant, [...(runs.get(variant) ?? []), run + "/" + sizes[0]]);
}
if (!runs.has("before") || new Set(variants.map(v => String(runs.get(v)))).size !== 1) {
  throw Error("Need matched before-N.csv, legacy-N.csv, group-N.csv runs");
}
const ordered = a => [...a].sort((a, b) => a - b);
function median(values) {
  const a = ordered(values), n = a.length;
  return (a[(n - 1) >> 1] + a[n >> 1]) / 2;
}
const p95 = values => ordered(values)[Math.ceil(values.length * 0.95) - 1];
console.log("ghosts,mode,build,frames,client_med_ms,frame_med_ms,frame_p95_ms,vs_before,quads_med,draws_med,fastest_run_med_ms,slowest_run_med_ms");
for (const n of counts) for (const mode of ["still", "redraw", "move"]) {
  let baseline, geometry;
  for (const variant of variants) {
    const rows = samples.get([variant, n, mode].join(","));
    const times = rows.map(r => r.total);
    const med = median(times);
    const perRun = [...new Set(rows.map(r => r.run))].map(id =>
      median(rows.filter(r => r.run === id).map(r => r.total)));
    baseline ??= med;
    const quads = median(rows.map(r => r.quads)), draws = median(rows.map(r => r.draws));
    geometry ??= quads;
    if (quads !== geometry) console.error("Check quad count", n, mode, variant, geometry, quads);
    const stats = [median(rows.map(r => r.client)), med, p95(times), baseline/med, quads, draws,
      Math.min(...perRun), Math.max(...perRun)];
    console.log([n, mode, variant, rows.length, ...stats.map(x => x.toFixed(3))].join(","));
  }
}
