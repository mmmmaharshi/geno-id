import { PGlite } from '@electric-sql/pglite';
import fs from 'node:fs';

const dir = process.argv[2] ?? '/tmp/wl';
const outPath = process.argv[3] ?? 'results/workload-planning-pg.json';
const meta = JSON.parse(fs.readFileSync(`${dir}/meta.json`, 'utf8'));
const load = (name) => {
  const buf = fs.readFileSync(`${dir}/${name}`);
  const out = [];
  for (let i = 0; i < meta.n; i++) out.push(buf.subarray(i * 16, i * 16 + 16));
  return out;
};
const planned = load('planned.bin');
const hand = load('hand.bin');

const fieldRanges = (value, start, length) => {
  const shift = 7 - (start + length - 1);
  const mask = (1 << length) - 1;
  const vals = [];
  for (let b = 0; b < 256; b++) if (((b >> shift) & mask) === value) vals.push(b);
  const runs = [];
  let lo = vals[0], prev = lo;
  for (const v of vals.slice(1)) { if (v !== prev + 1) { runs.push([lo, prev]); lo = v; } prev = v; }
  runs.push([lo, prev]);
  return runs;
};

const decode = (b, start, length) => {
  let v = 0;
  for (let i = 0; i < length; i++) { const bit = start + i; v = (v << 1) | ((b[bit >> 3] >> (7 - (bit & 7))) & 1); }
  return v;
};

const countRanges = async (db, ranges) => {
  const terms = ranges.map((_, i) => `(id >= $${i * 2 + 1} AND id <= $${i * 2 + 2})`).join(' OR ');
  const params = [];
  for (const [lo, hi] of ranges) {
    const a = new Uint8Array(16); const b = new Uint8Array(16).fill(255);
    a[0] = lo; b[0] = hi; params.push(a, b);
  }
  const r = await db.query(`SELECT COUNT(*)::bigint AS n FROM ids WHERE ${terms}`, params);
  return Number(r.rows[0].n);
};

const arms = {};
const runArm = async (label, ids, start) => {
  const db = await PGlite.create();
  await db.query('CREATE TABLE ids (id BYTEA PRIMARY KEY)');
  const t0 = performance.now();
  await db.query('BEGIN');
  for (let i = 0; i < ids.length; i += 500) {
    const chunk = ids.slice(i, i + 500);
    const values = chunk.map((_, j) => `($${j + 1})`).join(',');
    await db.query(`INSERT INTO ids (id) VALUES ${values}`, chunk);
  }
  await db.query('COMMIT');
  const insertRowsPerSec = ids.length / ((performance.now() - t0) / 1000);

  const counts = new Array(meta.values.length).fill(0);
  for (const id of ids) counts[decode(id, start, meta.hotLen)]++;
  for (const v of meta.values) {
    const got = await countRanges(db, fieldRanges(v, start, meta.hotLen));
    if (got !== counts[v]) throw new Error(`${label} integrity ${v}: ${got} != ${counts[v]}`);
  }

  const probe = Array.from({ length: meta.lookups }, (_, i) => meta.values[i % meta.values.length]);
  const times = [];
  for (let rep = 0; rep < meta.reps; rep++) {
    const s = performance.now();
    for (const v of probe) await countRanges(db, fieldRanges(v, start, meta.hotLen));
    times.push((performance.now() - s) * 1000 / meta.lookups);
  }
  await db.close();
  arms[label] = { insertRowsPerSec, lookupUs: times, mean: times.reduce((a,b)=>a+b,0)/times.length };
};

await runArm('planned', planned, meta.plannedStart);
await runArm('hand', hand, meta.handStart);
const ratio = arms.hand.mean / arms.planned.mean;
const out = { experiment: 'workload-planning-pg', engine: 'PGlite', hotQuery: meta.hot, planned: arms.planned, hand: arms.hand, ratio };
fs.writeFileSync(outPath, JSON.stringify(out, null, 2) + '\n');
console.log(JSON.stringify({ planned: arms.planned.mean, hand: arms.hand.mean, ratio }, null, 2));
