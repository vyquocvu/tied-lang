import { spawnSync } from 'node:child_process';
import { existsSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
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

function makeRng(seedInit: number): () => number {
  let seed = seedInit >>> 0;
  return () => {
    seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
    return seed;
  };
}

function generateValidProgram(seed: number): string {
  const next = makeRng(seed);
  const pick = <T>(arr: readonly T[]): T => arr[next() % arr.length]!;
  const num = () => ((next() % 41) - 20);
  const ops = ['+', '-', '*'] as const;

  const a0 = num();
  const b0 = num();
  const c0 = num();
  const op1 = pick(ops);
  const op2 = pick(ops);
  const lim = 2 + (next() % 6);
  const mul = 1 + (next() % 5);
  const tag = pick(['🚀', 'Việt', 'ok', 'a+b']);

  return `
enum Tag {
  Val(number),
  Pair(number, number),
}

function makeScale(k: number): (number) => number {
  return (v: number): number => v * k;
}

function evalTag(t: Tag): number {
  return match (t) {
    Tag.Val(v) when v < 0 => -v,
    Tag.Val(v) => v,
    Tag.Pair(x, y) => x ${op1} y,
  };
}

function main(): void {
  const init = (${a0} ${op1} ${b0}) ${op2} ${c0};
  const scale = makeScale(${mul});
  let acc = init;
  for (let i = 0; i < ${lim}; i++) {
    acc += scale(i);
  }
  const obj = { n: acc, items: [acc, ${a0}, ${b0}] };
  let copy = obj;
  copy.items[0] = copy.items[0] + 1;
  console.log(obj.items[0]);
  console.log(copy.items[0]);
  console.log(evalTag(Tag.Val(${a0})));
  console.log(evalTag(Tag.Pair(${b0}, ${c0})));
  console.log(\`${tag}:\${acc}\`);
}
`;
}

describe('differential fuzzing (JS V8 vs Native C11)', () => {
  it('produces byte-identical stdout across seeded generated programs', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-fuzz-'));
    tempDirs.push(dir);

    for (let i = 0; i < 6; i += 1) {
      const file = join(dir, `fuzz_${i}.tied`);
      writeFileSync(file, generateValidProgram(0x20260901 + i * 7919), 'utf8');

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
    }
  }, 60_000);

  it('matches std/map, std/string.join, and std/array concat/reverse on JS and Native', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-map-parity-'));
    tempDirs.push(dir);
    const file = join(dir, 'map_test.tied');
    writeFileSync(
      file,
      `
import { Option, unwrapOr } from "std/option";
import { MapEntry, empty, set, get, has, remove, keys, values, size } from "std/map";
import { join } from "std/string";
import { concat, reverse } from "std/array";

function main(): void {
  const m0: MapEntry<number>[] = empty();
  const m1 = set(m0, "alpha", 10);
  const m2 = set(m1, "beta", 20);
  const m3 = set(m2, "alpha", 99);
  const m4 = remove(m3, "beta");

  console.log(size(m0));
  console.log(size(m3));
  console.log(has(m3, "alpha"));
  console.log(has(m4, "beta"));
  console.log(unwrapOr(get(m3, "alpha"), -1));
  console.log(unwrapOr(get(m4, "beta"), -1));
  console.log(join(keys(m3), ","));
  const vals = values(m3);
  console.log(\`\${vals[0]}:\${vals[1]}\`);

  const merged = concat(["a", "b"], ["c", "d"]);
  console.log(join(merged, "-"));
  console.log(join(reverse(merged), "-"));
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      '0',
      '2',
      'true',
      'false',
      '99',
      '-1',
      'alpha,beta',
      '99:20',
      'a-b-c-d',
      'd-c-b-a',
    ]);
  }, 30_000);

  it('matches std/option, std/result, and std/array combinators on JS and Native', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-comb-parity-'));
    tempDirs.push(dir);
    const file = join(dir, 'comb_test.tied');
    writeFileSync(
      file,
      `
import { Option, map as optMap, andThen as optAndThen, unwrapOr as optUnwrap } from "std/option";
import { Result, map as resMap, mapErr as resMapErr, andThen as resAndThen, unwrapOr as resUnwrap } from "std/result";
import { find, some, every, flatMap } from "std/array";

function halfEven(n: number): Option<number> {
  return n % 2 === 0 ? Option.Some(n / 2) : Option.None;
}

function parsePositive(n: number): Result<number, string> {
  return n > 0 ? Result.Ok(n) : Result.Err("non-positive");
}

function main(): void {
  const o1 = optAndThen(optMap(Option.Some(4), (x: number): number => x + 2), halfEven);
  const o2 = optAndThen(Option.Some(3), halfEven);
  console.log(optUnwrap(o1, -1));
  console.log(optUnwrap(o2, -1));

  const r1 = resMap(resAndThen(parsePositive(10), (x: number): Result<number, string> => Result.Ok(x * 3)), (x: number): number => x + 1);
  const r2 = resMapErr(parsePositive(-5), (e: string): string => \`err:\${e}\`);
  console.log(resUnwrap(r1, -1));
  console.log(match (r2) {
    Result.Ok(_) => "unexpected",
    Result.Err(msg) => msg,
  });

  const nums = [1, 2, 3, 4];
  console.log(optUnwrap(find(nums, (n: number): boolean => n > 2), -1));
  console.log(some(nums, (n: number): boolean => n === 3));
  console.log(every(nums, (n: number): boolean => n > 0));
  console.log(every(nums, (n: number): boolean => n > 1));
  const doubled = flatMap([1, 2], (n: number): number[] => [n, n * 10]);
  console.log(\`\${doubled[0]},\${doubled[1]},\${doubled[2]},\${doubled[3]}\`);
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      '3',
      '-1',
      '31',
      'err:non-positive',
      '3',
      'true',
      'true',
      'false',
      '1,10,2,20',
    ]);
  }, 30_000);

  it('matches std/async.race, optional fields, nested structs, std/path, and std/json on JS and Native', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-m1-parity-'));
    tempDirs.push(dir);
    const file = join(dir, 'm1_test.tied');
    writeFileSync(
      file,
      `
import { all, race } from "std/async";
import { join as pathJoin, dirname, basename, extname } from "std/path";
import { parseValue, stringifyValue } from "std/json";
import { Result } from "std/result";

type Meta = {
  tag: string,
  note?: string,
};

type Item = {
  id: number,
  meta: Meta,
};

async function compute(n: number): Promise<number> {
  return n * 2;
}

function formatMeta(m: Meta): string {
  if (has(m.note)) {
    return \`\${m.tag}:\${m.note}\`;
  }
  return m.tag;
}

async function main(): Promise<void> {
  const first = await race([compute(21), compute(99)]);
  const both = await all([compute(3), compute(4)]);
  console.log(\`\${first}|\${both[0]},\${both[1]}\`);

  const a: Item = { id: 1, meta: { tag: "core", note: "ok" } };
  let b: Item = a;
  b.meta.tag = "fork";
  console.log(formatMeta(a.meta));
  console.log(formatMeta({ tag: "bare" }));
  console.log(formatMeta(b.meta));

  const p = pathJoin("src/core/", "/main.tied");
  console.log(\`\${p}|\${dirname(p)}|\${basename(p)}|\${extname(p)}\`);

  const round = match (parseValue("{\\"k\\":42,\\"ok\\":true,\\"arr\\":[1,null,\\"z\\"]}")) {
    Result.Ok(v) => stringifyValue(v),
    Result.Err(e) => e,
  };
  console.log(round);
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      '42|6,8',
      'core:ok',
      'bare',
      'fork:ok',
      'src/core/main.tied|src/core|main.tied|.tied',
      '{"k":42,"ok":true,"arr":[1,null,"z"]}',
    ]);
  }, 30_000);

  it('matches PR #15 review fixes: ../ imports in tiedc, assignment target & indirect callee eval order', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-pr15-fixes-'));
    tempDirs.push(dir);
    const appDir = join(dir, 'app');
    const sharedFile = join(dir, 'shared.tied');
    const mainFile = join(appDir, 'main.tied');
    mkdirSync(appDir, { recursive: true });
    writeFileSync(sharedFile, 'export function double(x: number): number { return x * 2; }\n', 'utf8');
    writeFileSync(
      mainFile,
      `
import { double } from "../shared.tied";

function logIdx(n: number): number {
  console.log(\`idx:\${n}\`);
  return n;
}

function logVal(v: number): number {
  console.log(\`val:\${v}\`);
  return v;
}

function makeCb(): (number) => number {
  console.log("callee");
  return (x: number): number => double(x);
}

function makeArg(): number {
  console.log("arg");
  return 21;
}

function main(): void {
  let xs = [10, 20];
  xs[logIdx(0)] = logVal(5);
  xs[logIdx(1)] += logVal(7);
  console.log(\`\${xs[0]},\${xs[1]}\`);
  console.log(makeCb()(makeArg()));
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', mainFile, '--target', 'js'], { encoding: 'utf8' });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', mainFile, '--target', 'native'], { encoding: 'utf8' });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      'idx:0',
      'val:5',
      'idx:1',
      'val:7',
      '5,27',
      'callee',
      'arg',
      '42',
    ]);
  }, 30_000);
});
