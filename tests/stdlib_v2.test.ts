import { spawnSync } from 'node:child_process';
import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';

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

describe('std/time, std/string, std/array, std/json parity (JS vs Native)', () => {
  it('produces identical stdout on both V8 (JS) and Native (C11)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-stdv2-'));
    tempDirs.push(dir);
    const file = join(dir, 'stdv2.tied');
    writeFileSync(
      file,
      `
import { sleep } from "std/time";
import { trim, startsWith, endsWith, toUpper, toLower, len } from "std/string";
import { append, slice, map, filter, sum } from "std/array";
import { stringifyNumber, stringifyBool, stringifyString, parseBool, parseNumber } from "std/json";
import { Result } from "std/result";

async function main(): Promise<void> {
  await sleep(5);

  const s = trim("  Hello Tied  ");
  console.log(s);
  console.log(startsWith(s, "Hello"));
  console.log(endsWith(s, "Tied"));
  console.log(toUpper(s));
  console.log(toLower(s));
  console.log(len("🚀"));
  console.log(len("Việt"));

  const base = [1, 2, 3];
  const withFour = append(base, 4);
  const sub = slice(withFour, 1, 3);
  const doubled = map(sub, (x: number): number => x * 2);
  const big = filter(withFour, (x: number): boolean => x >= 3);
  console.log(sum(base));
  console.log(sum(withFour));
  console.log(sum(doubled));
  console.log(sum(big));

  console.log(stringifyNumber(42.5));
  console.log(stringifyBool(true));
  console.log(stringifyString("a\\"b\\nc"));

  const pb = match (parseBool("true")) {
    Result.Ok(b) => b,
    Result.Err(_) => false,
  };
  console.log(pb);

  const pnOk = match (parseNumber("  3.25  ")) {
    Result.Ok(n) => n,
    Result.Err(_) => -1,
  };
  const pnErr = match (parseNumber("nope")) {
    Result.Ok(_) => "ok",
    Result.Err(e) => e,
  };
  console.log(pnOk);
  console.log(pnErr);
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], {
      encoding: 'utf8',
    });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], {
      encoding: 'utf8',
    });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      'Hello Tied',
      'true',
      'true',
      'HELLO TIED',
      'hello tied',
      '1',
      '4',
      '6',
      '10',
      '10',
      '7',
      '42.5',
      'true',
      '"a\\"b\\nc"',
      'true',
      '3.25',
      'invalid number',
    ]);
  });

  it('matches std/string split, indexOf, replace, and slice on JS and Native (including UTF-8/emoji)', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-str-'));
    tempDirs.push(dir);
    const file = join(dir, 'str.tied');
    writeFileSync(
      file,
      `
import { split, indexOf, replace, slice } from "std/string";

function main(): void {
  const parts = split("a,b,c", ",");
  console.log(parts.length);
  console.log(\`\${parts[0]}|\${parts[1]}|\${parts[2]}\`);

  const chars = split("🚀aệ", "");
  console.log(chars.length);
  console.log(\`\${chars[0]}:\${chars[1]}:\${chars[2]}\`);

  console.log(indexOf("a🚀b", "b"));
  console.log(indexOf("hello", "xyz"));
  console.log(indexOf("hello", ""));

  console.log(replace("foo-bar-foo", "foo", "baz"));
  console.log(replace("hello", "missing", "x"));

  console.log(slice("🚀ViệtNam", 1, 5));
  console.log(slice("abc", -2, 10));
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], {
      encoding: 'utf8',
    });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], {
      encoding: 'utf8',
    });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      '3',
      'a|b|c',
      '3',
      '🚀:a:ệ',
      '2',
      '-1',
      '0',
      'baz-bar-foo',
      'hello',
      'Việt',
      'abc',
    ]);
  }, 30_000);

  it('matches std/array isEmpty on JS and Native', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-stdv2-'));
    tempDirs.push(dir);
    const file = join(dir, 'array_isempty.tied');
    writeFileSync(
      file,
      `
import { isEmpty, append } from "std/array";

function main(): void {
  const empty: number[] = [];
  const nums: number[] = [1, 2, 3];
  console.log(isEmpty(empty));
  console.log(isEmpty(nums));
  const more = append(empty, 1);
  console.log(isEmpty(more));
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], {
      encoding: 'utf8',
    });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], {
      encoding: 'utf8',
    });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      'true',
      'false',
      'false',
    ]);
  }, 30_000);
});
