import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';

const TIEDC_BIN = resolve(
  import.meta.dirname,
  '..',
  'crates',
  'tiedc',
  'target',
  'release',
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);

const EXAMPLES_DIR = resolve(import.meta.dirname, '..', 'examples');

const tempDirs: string[] = [];
afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined) rmSync(dir, { recursive: true, force: true });
  }
});

function runBothTargets(file: string): {
  js: ReturnType<typeof spawnSync>;
  native: ReturnType<typeof spawnSync>;
} {
  expect(existsSync(TIEDC_BIN)).toBe(true);
  const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], {
    encoding: 'utf8',
  });
  const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], {
    encoding: 'utf8',
  });
  return { js, native };
}

function runInlineBoth(source: string) {
  const dir = mkdtempSync(join(tmpdir(), 'tied-dual-'));
  tempDirs.push(dir);
  const file = join(dir, 'case.tied');
  writeFileSync(file, source, 'utf8');
  return runBothTargets(file);
}

const DUAL_TARGET_EXAMPLES = [
  'hello.tied',
  'fizzbuzz.tied',
  'shapes.tied',
  'option.tied',
  'result.tied',
  'functions.tied',
  'closures.tied',
  'modeling.tied',
  '01_basics.tied',
  '02_control_and_loops.tied',
  '03_structs_and_value_semantics.tied',
  '04_enums_match_and_closures.tied',
  '05_task_pipeline.tied',
  '06_async_and_stdlib.tied',
];

describe('dual-target example conformance (JS vs Native)', () => {
  it.each(DUAL_TARGET_EXAMPLES)(
    '%s produces identical stdout on --target js and --target native',
    (name) => {
      const file = resolve(EXAMPLES_DIR, name);
      const { js, native } = runBothTargets(file);
      expect(js.stderr).toBe('');
      expect(js.status).toBe(0);
      expect(native.stderr).toBe('');
      expect(native.status).toBe(0);
      expect(native.stdout).toBe(js.stdout);
    },
  );
});

describe('dual-target semantic parity edge cases (JS vs Native)', () => {
  it('matches NaN, Infinity, -Infinity, -0, and negative remainder formatting', () => {
    const { js, native } = runInlineBoth(`
function main(): void {
  const z = 0;
  console.log(0 / z);
  console.log(1 / z);
  console.log(-1 / z);
  console.log(\`\${0 / z},\${1 / z},\${-1 / z}\`);
  console.log(\`\${-0}\`);
  console.log(-7 % 3);
  console.log(7 % -3);
  console.log(3.5 * 2);
  console.log(10 / 4);
}
`);
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
  });

  it('matches UTF-8 text and emoji interpolation', () => {
    const { js, native } = runInlineBoth(`
function main(): void {
  const name = "Việt Nam";
  const badge = "🚀🔥";
  console.log(\`Xin chào \${name} \${badge}\`);
  console.log("line1\\nline2\\ttab");
}
`);
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
  });

  it('matches deep value semantics, nested closures, and guarded match', () => {
    const { js, native } = runInlineBoth(`
enum Tree {
  Leaf(number),
  Pair(number, number),
}

function makeLinear(a: number, b: number): (number) => number {
  const slope = a;
  const bias = b;
  return (x: number): number => slope * x + bias;
}

function evalTree(t: Tree): number {
  return match (t) {
    Tree.Leaf(n) when n < 0 => -n,
    Tree.Leaf(n) => n,
    Tree.Pair(x, y) when x === y => x * 10,
    Tree.Pair(x, y) => x + y,
  };
}

function main(): void {
  const base = { nums: [1, 2, 3], meta: { tag: "orig" } };
  let copy = base;
  copy.nums[0] = 99;
  copy.meta.tag = "edited";
  console.log(\`\${base.nums[0]}:\${copy.nums[0]}\`);
  console.log(\`\${base.meta.tag}:\${copy.meta.tag}\`);

  const fn = makeLinear(3, 5);
  console.log(fn(4));
  console.log(evalTree(Tree.Leaf(-7)));
  console.log(evalTree(Tree.Pair(5, 5)));
  console.log(evalTree(Tree.Pair(2, 8)));
}
`);
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
  });

  it('fails with non-zero exit code on panic and out-of-bounds array access on both targets', () => {
    const panicRun = runInlineBoth(`
function main(): void {
  panic("boom");
}
`);
    expect(panicRun.js.status).not.toBe(0);
    expect(panicRun.native.status).not.toBe(0);
    expect(String(panicRun.js.stderr)).toContain('boom');
    expect(String(panicRun.native.stderr)).toContain('boom');

    const oobRun = runInlineBoth(`
function main(): void {
  const xs = [10, 20];
  console.log(xs[5]);
}
`);
    expect(oobRun.js.status).not.toBe(0);
    expect(oobRun.native.status).not.toBe(0);
    expect(String(oobRun.js.stderr)).toContain('RangeError');
    expect(String(oobRun.native.stderr)).toContain('RangeError');
  });
});
