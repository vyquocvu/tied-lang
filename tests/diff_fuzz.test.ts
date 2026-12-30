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
});
