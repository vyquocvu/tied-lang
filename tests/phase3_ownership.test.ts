import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { compile, compileToC } from '../src/compiler.js';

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
  const dir = mkdtempSync(join(tmpdir(), 'tied-p3-own-'));
  tempDirs.push(dir);
  const file = join(dir, 'main.tied');
  writeFileSync(file, source, 'utf8');
  const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
  const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
  return { js, native };
}

describe('Phase 3: Call-site `move` ownership (E0250), LIFO `defer`, and C11 arena mark/release', () => {
  it('runs `move` transfer, reassignment after move, and LIFO `defer` (normal + early return + `?`) identically on JS & Native', () => {
    const source = `
import { Result } from "std/result";

type Payload = { id: number, label: string };

function consume(p: Payload): string {
  return \`#\${p.id}:\${p.label}\`;
}

function work(fail: boolean): Result<string, string> {
  defer {
    console.log("defer-outer");
  }
  defer {
    console.log("defer-inner");
  }
  if (fail) {
    const err: Result<number, string> = Result.Err("boom");
    const _v = err?;
    return Result.Ok(\`\${_v}\`);
  }
  let p: Payload = { id: 1, label: "first" };
  const s1 = consume(move p);
  p = { id: 2, label: "reassigned" };
  const s2 = consume(move p);
  return Result.Ok(\`\${s1}|\${s2}\`);
}

function main(): void {
  const ok = work(false) ?? "none";
  console.log(\`ok=\${ok}\`);
  const bad = work(true) ?? "failed";
  console.log(\`bad=\${bad}\`);
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.stderr).toBe('');
    expect(native.stderr).toBe('');
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe([
      'defer-inner',
      'defer-outer',
      'ok=#1:first|#2:reassigned',
      'defer-inner',
      'defer-outer',
      'bad=failed',
    ].join('\n'));
  });

  it('rejects use-after-move at compile time with E0250', () => {
    const res = compile(
      `
type Box = { x: number };
function take(b: Box): number { return b.x; }
function main(): void {
  const b: Box = { x: 42 };
  const n = take(move b);
  console.log(n + b.x);
}
`,
      { fileName: 'use_after_move.tied' },
    );
    expect(res.diagnostics.map((d) => d.code)).toContain('E0250');
    expect(res.diagnostics[0]?.message).toContain('use of moved value `b`');
  });

  it('emits scoped arena mark/release primitives in C11 output', () => {
    const cRes = compileToC('function main(): void { console.log(1); }', { fileName: 'arena.tied' });
    expect(cRes.diagnostics).toEqual([]);
    expect(cRes.code).toContain('tied_arena_mark');
    expect(cRes.code).toContain('tied_arena_release');
  });
});
