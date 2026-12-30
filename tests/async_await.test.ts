import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { compile } from '../src/index.js';

const TIEDC_BIN = resolve(
  import.meta.dirname,
  '..',
  'crates',
  'tiedc',
  'target',
  'release',
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);

const tempDirs: string[] = [];
afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined) rmSync(dir, { recursive: true, force: true });
  }
});

describe('v2.0: async/await and Promise<T> (JS & Native)', () => {
  it('compiles and runs async/await identically on V8 (JS) and Native (C11)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-async-'));
    tempDirs.push(dir);
    const src = join(dir, 'async_app.tied');
    writeFileSync(
      src,
      `
async function fetchNumber(x: number): Promise<number> {
  return x * 2;
}

async function fetchGreeting(name: string): Promise<string> {
  const n = await fetchNumber(21);
  return \`Hello \${name}: \${n}\`;
}

async function main(): Promise<void> {
  const p: Promise<number> = fetchNumber(5);
  const v = await p;
  console.log(v);

  const msg = await fetchGreeting("Tied");
  console.log(msg);
  console.log(await fetchNumber(10));
}
`,
      'utf8',
    );

    const jsRes = spawnSync(TIEDC_BIN, ['run', src, '--target', 'js'], {
      encoding: 'utf8',
    });
    expect(jsRes.stderr).toBe('');
    expect(jsRes.status).toBe(0);

    const nativeRes = spawnSync(TIEDC_BIN, ['run', src, '--target', 'native'], {
      encoding: 'utf8',
    });
    expect(nativeRes.stderr).toBe('');
    expect(nativeRes.status).toBe(0);

    expect(nativeRes.stdout).toBe(jsRes.stdout);
    expect(jsRes.stdout.trim().split('\n')).toEqual([
      '10',
      'Hello Tied: 42',
      '20',
    ]);
  });

  it('emits native async/await syntax on JS target', () => {
    const res = compile(`
async function answer(): Promise<number> {
  return 42;
}
async function main(): Promise<void> {
  const n = await answer();
  console.log(n);
}
`);
    expect(res.diagnostics).toEqual([]);
    expect(res.code).toContain('async function answer()');
    expect(res.code).toContain('async function main()');
    expect(res.code).toContain('await answer()');
  });

  it('rejects invalid async/await usage with targeted diagnostics', () => {
    const outsideAsync = compile(`
async function f(): Promise<number> { return 1; }
function main(): void {
  const x = await f();
  console.log(x);
}
`);
    expect(outsideAsync.diagnostics.some((d) => d.code === 'E0240')).toBe(true);

    const badRet = compile(`
async function f(): number { return 1; }
function main(): void {}
`);
    expect(badRet.diagnostics.some((d) => d.code === 'E0241')).toBe(true);

    const awaitNonPromise = compile(`
async function main(): Promise<void> {
  const x = await 42;
  console.log(x);
}
`);
    expect(awaitNonPromise.diagnostics.some((d) => d.code === 'E0201')).toBe(true);
  });
});
