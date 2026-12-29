import { spawnSync } from 'node:child_process';
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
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

const tempDirs: string[] = [];
afterEach(() => {
  while (tempDirs.length > 0) {
    const dir = tempDirs.pop();
    if (dir !== undefined) rmSync(dir, { recursive: true, force: true });
  }
});

describe('Phase 2: std/math, std/fs, std/env on JS & Native', () => {
  it('runs identical output across JS and Native with C11 arena allocator', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-p2-'));
    tempDirs.push(dir);

    const outJs = join(dir, 'from_js.txt');
    const outNative = join(dir, 'from_native.txt');
    const srcFile = join(dir, 'main.tied');

    writeFileSync(
      srcFile,
      `
import { abs, min, max, clamp, sign, isEven, isOdd } from "std/math";
import { exists, writeTextFile } from "std/fs";
import { getEnv } from "std/env";
import { args, readTextFile } from "std/io";
import { Option } from "std/option";
import { Result } from "std/result";

function main(): void {
  console.log(abs(-7));
  console.log(min(3, 9));
  console.log(max(3, 9));
  console.log(clamp(15, 0, 10));
  console.log(sign(-4));
  console.log(isEven(8));
  console.log(isOdd(8));

  const envVal = match (getEnv("TIED_TEST_ENV")) {
    Option.Some(v) => v,
    Option.None => "missing",
  };
  console.log(envVal);

  const missingVal = match (getEnv("TIED_TEST_MISSING_XYZ")) {
    Option.Some(v) => v,
    Option.None => "none",
  };
  console.log(missingVal);

  const target = args()[0];
  console.log(exists(target));

  const wrote = match (writeTextFile(target, "hello-fs")) {
    Result.Ok(ok) => ok,
    Result.Err(_) => false,
  };
  console.log(wrote);
  console.log(exists(target));

  const content = match (readTextFile(target)) {
    Result.Ok(s) => s,
    Result.Err(e) => e,
  };
  console.log(content);
}
`,
      'utf8',
    );

    const env = { ...process.env, TIED_TEST_ENV: 'ok-env' };
    const jsRes = spawnSync(
      TIEDC_BIN,
      ['run', srcFile, '--target', 'js', '--', outJs],
      { env, encoding: 'utf8' },
    );
    expect(jsRes.stderr).toBe('');
    expect(jsRes.status).toBe(0);

    const nativeRes = spawnSync(
      TIEDC_BIN,
      ['run', srcFile, '--target', 'native', '--', outNative],
      { env, encoding: 'utf8' },
    );
    expect(nativeRes.stderr).toBe('');
    expect(nativeRes.status).toBe(0);

    expect(nativeRes.stdout).toBe(jsRes.stdout);
    expect(jsRes.stdout.trim().split('\n')).toEqual([
      '7',
      '3',
      '9',
      '10',
      '-1',
      'true',
      'false',
      'ok-env',
      'none',
      'false',
      'true',
      'true',
      'hello-fs',
    ]);
    expect(readFileSync(outJs, 'utf8')).toBe('hello-fs');
    expect(readFileSync(outNative, 'utf8')).toBe('hello-fs');
  });
});
