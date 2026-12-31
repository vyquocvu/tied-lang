// Usage: npm run build:ts && npm run build:tiedc && node benchmarks/bench.mjs
import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { compile, compileBundle } from '../dist/index.js';

const dir = fileURLToPath(new URL('../examples/', import.meta.url));
const tiedcBin = resolve(
  fileURLToPath(new URL('../crates/tiedc/target/release/', import.meta.url)),
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);
const hasTiedc = existsSync(tiedcBin);

const rows = [];
const tmpDir = mkdtempSync(join(tmpdir(), 'tied-bench-'));
try {
  for (const name of readdirSync(dir)
    .filter((f) => f.endsWith('.tied') && f !== 'modules.tied' && f !== 'interop.tied')
    .sort()) {
    const filePath = join(dir, name);
    const src = readFileSync(filePath, 'utf8');
    const usesImports = src.includes('import ');
    const compileOnce = () =>
      usesImports ? compileBundle(name, { [name]: src }) : compile(src, { fileName: name });
    const compiled = compileOnce();
    const ok = compiled.code !== null;

    let jsCompileMs = '-';
    let jsBytes = '-';
    if (ok) {
      const runs = 50;
      const t0 = process.hrtime.bigint();
      let out = '';
      for (let i = 0; i < runs; i++) out = compileOnce().code ?? '';
      jsCompileMs = (Number(process.hrtime.bigint() - t0) / 1e6 / runs).toFixed(3);
      jsBytes = String(out.length);
    }

    let nativeBinBytes = '-';
    let nativeRunMs = '-';
    if (hasTiedc) {
      const binOut = join(tmpDir, `${name.replace(/\.tied$/, '')}${process.platform === 'win32' ? '.exe' : ''}`);
      const b = spawnSync(tiedcBin, ['build', filePath, '--target', 'native', '-o', binOut], {
        encoding: 'utf8',
      });
      if (b.status === 0 && existsSync(binOut)) {
        nativeBinBytes = String(statSync(binOut).size);
        const r0 = process.hrtime.bigint();
        spawnSync(binOut, [], { encoding: 'utf8' });
        nativeRunMs = (Number(process.hrtime.bigint() - r0) / 1e6).toFixed(2);
      }
    }

    rows.push(
      `| ${name} | ${src.length} | ${jsBytes} | ${jsCompileMs} | ${nativeBinBytes} | ${nativeRunMs} |`,
    );
  }
} finally {
  rmSync(tmpDir, { recursive: true, force: true });
}

console.log('| example | source bytes | JS bytes | JS compile ms | Native bin bytes | Native run ms |');
console.log('|---|---|---|---|---|---|');
console.log(rows.join('\n'));
