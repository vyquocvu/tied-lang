// Usage: npm run build:ts && node benchmarks/bench.mjs
import { readFileSync, readdirSync } from 'node:fs';
import { compile } from '../dist/index.js';

const dir = new URL('../examples/', import.meta.url);
const rows = [];
for (const name of readdirSync(dir).filter((f) => f.endsWith('.tied') && f !== 'modules.tied')) {
  const src = readFileSync(new URL(name, dir), 'utf8');
  compile(src, { fileName: name });
  const runs = 200;
  const t0 = process.hrtime.bigint();
  let out = '';
  for (let i = 0; i < runs; i++) out = compile(src, { fileName: name }).code ?? '';
  const ms = Number(process.hrtime.bigint() - t0) / 1e6 / runs;
  rows.push(`| ${name} | ${src.length} | ${out.length} | ${ms.toFixed(3)} |`);
}
console.log('| example | source bytes | JS bytes | compile ms (mean of 200) |');
console.log('|---|---|---|---|');
console.log(rows.join('\n'));
