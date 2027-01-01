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
  const dir = mkdtempSync(join(tmpdir(), 'tied-p1-try-'));
  tempDirs.push(dir);
  const file = join(dir, 'main.tied');
  writeFileSync(file, source, 'utf8');
  const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
  const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
  return { js, native };
}

describe('Phase 1: `?` error-propagation and `??` coalesce operators (JS & Native)', () => {
  it('propagates Result and Option with `?` and unwraps with `??` identically on JS and Native', () => {
    const source = `
import { Option } from "std/option";
import { Result } from "std/result";

function parsePositive(n: number): Result<number, string> {
  if (n <= 0) {
    return Result.Err("must be positive");
  }
  return Result.Ok(n);
}

function addPositives(a: number, b: number): Result<number, string> {
  const x = parsePositive(a)?;
  const y = parsePositive(b)?;
  return Result.Ok(x + y);
}

function findEven(n: number): Option<number> {
  if (n % 2 === 0) {
    return Option.Some(n);
  }
  return Option.None;
}

function doubleEven(n: number): Option<number> {
  const v = findEven(n)?;
  return Option.Some(v * 2);
}

function fallbackLog(tag: string, value: number): number {
  console.log(\`fallback:\${tag}\`);
  return value;
}

function main(): void {
  const r1 = addPositives(10, 5) ?? -1;
  const r2 = addPositives(-2, 5) ?? fallbackLog("r2", 99);
  const r3 = addPositives(3, 4) ?? fallbackLog("r3-should-not-run", 0);

  const o1 = doubleEven(6) ?? fallbackLog("o1-should-not-run", 0);
  const o2 = doubleEven(7) ?? fallbackLog("o2", 42);

  // Coexistence with ternary
  const label = (o1 > 10) ? "big" : "small";
  const neg = true ? -5 : 5;

  console.log(\`\${r1},\${r2},\${r3},\${o1},\${o2},\${label},\${neg}\`);
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.stderr).toBe('');
    expect(native.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe('fallback:r2\nfallback:o2\n15,99,7,12,42,big,-5');
  });

  it('supports `?` inside async functions returning Promise<Result<T, E>> on JS and Native', () => {
    const source = `
import { Result } from "std/result";

async function fetchNum(ok: boolean): Promise<Result<number, string>> {
  if (!ok) {
    return Result.Err("network");
  }
  return Result.Ok(21);
}

async function compute(ok: boolean): Promise<Result<number, string>> {
  const res = await fetchNum(ok);
  const v = res?;
  return Result.Ok(v * 2);
}

async function main(): Promise<void> {
  const a = (await compute(true)) ?? -1;
  const b = (await compute(false)) ?? -1;
  console.log(\`\${a},\${b}\`);
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.stderr).toBe('');
    expect(native.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe('42,-1');
  });

  it('rejects invalid `?` and `??` usage with E0245, E0246, and E0209', () => {
    const badRet = compile(
      `
enum Result<T, E> { Ok(T), Err(E) }
function f(r: Result<number, string>): number {
  return r?;
}
function main(): void { console.log(f(Result.Ok(1))); }
`,
      { fileName: 'bad_try_ret.tied' },
    );
    expect(badRet.diagnostics.map((d) => d.code)).toContain('E0245');

    const badErr = compile(
      `
enum Result<T, E> { Ok(T), Err(E) }
function f(r: Result<number, number>): Result<number, string> {
  const v = r?;
  return Result.Ok(v);
}
function main(): void { let _ = f(Result.Ok(1)); }
`,
      { fileName: 'bad_try_err.tied' },
    );
    expect(badErr.diagnostics.map((d) => d.code)).toContain('E0246');

    const badCoalesce = compile(
      `
function main(): void {
  const x = 42 ?? 0;
  console.log(x);
}
`,
      { fileName: 'bad_coalesce.tied' },
    );
    expect(badCoalesce.diagnostics.map((d) => d.code)).toContain('E0209');
  });

  it('supports pipe operator `|>` chaining std/array helpers identically on JS and Native', () => {
    const source = `
import { filter, map, sum } from "std/array";

function main(): void {
  const nums: number[] = [1, 2, 3, 4, 5, 6];
  const result = nums
    |> filter((n: number): boolean => n % 2 === 0)
    |> map((n: number): number => n * 10)
    |> sum;
  console.log(result);
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.stderr).toBe('');
    expect(native.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe('120');
  });
});
