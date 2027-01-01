import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { compile } from '../src/compiler.js';

const TIEDC_BIN = resolve(
  process.cwd(),
  'crates/tiedc/target/release',
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);

const tempDirs: string[] = [];

afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir) rmSync(dir, { recursive: true, force: true });
  }
});

function runBothTargets(source: string) {
  expect(existsSync(TIEDC_BIN)).toBe(true);
  const dir = mkdtempSync(join(tmpdir(), 'tied-p2-num-'));
  tempDirs.push(dir);
  const file = join(dir, 'main.tied');
  writeFileSync(file, source, 'utf8');
  const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
  const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
  return { js, native };
}

describe('Phase 2: Explicit integer & float numerics (i32, i64, u32, u64, f64)', () => {
  it('runs integer arithmetic, truncating division, and explicit conversions identically on JS & Native', () => {
    const source = `
function addI32(a: i32, b: i32): i32 {
  return a + b;
}

function main(): void {
  const a: i32 = 7;
  const b: i32 = 2;
  const q: i32 = a / b;
  const r: i32 = a % b;
  const neg: i32 = -a;
  const big: i64 = i64(addI32(a, b)) * 1000000;
  const u: u32 = 42;
  const flt: f64 = f64(q) + 0.5;
  console.log(\`\${q},\${r},\${neg},\${big},\${u},\${flt}\`);
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.stderr).toBe('');
    expect(native.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe('3,1,-7,9000000,42,3.5');
  });

  it('panics on i32 overflow and integer division by zero on both JS & Native', () => {
    const overflowSrc = `
function main(): void {
  const max: i32 = 2147483647;
  const boom: i32 = max + 1;
  console.log(boom);
}
`;
    const ov = runBothTargets(overflowSrc);
    expect(ov.js.status).not.toBe(0);
    expect(ov.native.status).not.toBe(0);

    const divZeroSrc = `
function main(): void {
  const a: i32 = 10;
  const z: i32 = 0;
  const boom: i32 = a / z;
  console.log(boom);
}
`;
    const dz = runBothTargets(divZeroSrc);
    expect(dz.js.status).not.toBe(0);
    expect(dz.native.status).not.toBe(0);
  });

  it('rejects mixed numeric types, out-of-range integer literals (E0243), and unary minus on unsigned (E0209)', () => {
    const mixed = compile(
      `
function main(): void {
  const a: i32 = 5;
  const b: number = 2;
  const c = a + b;
  console.log(c);
}
`,
      { fileName: 'mixed.tied' },
    );
    expect(mixed.diagnostics.map((d) => d.code)).toContain('E0243');

    const outOfRange = compile(
      `
function main(): void {
  const a: u32 = -1;
  console.log(a);
}
`,
      { fileName: 'oor.tied' },
    );
    expect(outOfRange.diagnostics.length).toBeGreaterThan(0);

    const negUnsigned = compile(
      `
function main(): void {
  const a: u32 = 5;
  const b = -a;
  console.log(b);
}
`,
      { fileName: 'neg_u32.tied' },
    );
    expect(negUnsigned.diagnostics.map((d) => d.code)).toContain('E0209');
  });
});
