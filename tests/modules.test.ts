import { describe, expect, it } from 'vitest';
import vm from 'node:vm';
import { compileBundle } from '../src/index.js';

function runBundle(entry: string, modules: Record<string, string>): unknown[] {
  const res = compileBundle(entry, modules);
  if (res.code === null) {
    throw new Error(`Expected bundle to compile, got: ${JSON.stringify(res.diagnostics)}`);
  }
  const output: unknown[] = [];
  const context = vm.createContext({
    console: {
      log: (value: unknown) => output.push(value),
    },
    RangeError,
    Error,
    Number,
  });
  vm.runInContext(res.code, context);
  return output;
}

describe('modules and standard library', () => {
  it('compiles multi-file relative imports and exports', () => {
    const output = runBundle('main.tied', {
      'math.tied': `
        function secret(): number { return 10; }
        export function add(a: number, b: number): number { return a + b + secret(); }
      `,
      'main.tied': `
        import { add } from "./math.tied";
        function main(): void {
          console.log(add(2, 3));
        }
      `,
    });
    expect(output).toEqual([15]);
  });

  it('supports std/option, std/result, std/array, std/string, and std/io', () => {
    const output = runBundle('main.tied', {
      'main.tied': `
        import { Option, unwrapOr } from "std/option";
        import { Result, isOk } from "std/result";
        import { sum, reduce } from "std/array";
        import { repeat, isEmpty } from "std/string";
        import { logLine } from "std/io";

        function main(): void {
          const opt: Option<number> = Option.Some(42);
          console.log(unwrapOr(opt, 0));
          const res: Result<number, string> = Result.Ok(7);
          console.log(isOk(res));
          console.log(sum([1, 2, 3, 4]));
          console.log(reduce([1, 2, 3], 0, (a: number, b: number): number => a + b));
          console.log(repeat("ab", 3));
          console.log(isEmpty(""));
        }
      `,
    });
    expect(output).toEqual([42, true, 10, 6, 'ababab', true]);
  });

  it('supports std/io logLine', () => {
    const output = runBundle('main.tied', {
      'main.tied': `
        import { logLine } from "std/io";
        function main(): void {
          logLine("ok");
        }
      `,
    });
    expect(output).toEqual(['ok']);
  });

  it('rejects circular imports with a readable chain', () => {
    const res = compileBundle('a.tied', {
      'a.tied': `import { b } from "./b.tied"; function main(): void { console.log(b()); }`,
      'b.tied': `import { a } from "./a.tied"; export function b(): number { return 1; } export function a(): number { return 2; }`,
    });
    expect(res.code).toBeNull();
    expect(res.diagnostics.some((d) => d.code === 'E0233' && d.message.includes('a.tied -> b.tied -> a.tied'))).toBe(true);
  });

  it('rejects importing non-exported symbols', () => {
    const res = compileBundle('main.tied', {
      'lib.tied': `function hidden(): number { return 1; }`,
      'main.tied': `import { hidden } from "./lib.tied"; function main(): void { console.log(hidden()); }`,
    });
    expect(res.code).toBeNull();
    expect(res.diagnostics.some((d) => d.code === 'E0235')).toBe(true);
  });

  it('supports std/io args() and readTextFile() returning Result', async () => {
    const { mkdtempSync, rmSync, writeFileSync } = await import('node:fs');
    const { tmpdir } = await import('node:os');
    const { join } = await import('node:path');
    const { runCli } = await import('../src/cli.js');
    const dir = mkdtempSync(join(tmpdir(), 'tied-io-'));
    try {
      writeFileSync(join(dir, 'data.txt'), 'hello-file', 'utf8');
      writeFileSync(
        join(dir, 'app.tied'),
        `
        import { args, readTextFile } from "std/io";
        import { Result } from "std/result";

        function main(): void {
          const argv = args();
          console.log(argv.length);
          const ok = readTextFile(argv[0]);
          console.log(match (ok) {
            Result.Ok(text) => text,
            Result.Err(e) => e,
          });
          const missing = readTextFile(argv[1]);
          console.log(match (missing) {
            Result.Ok(_) => "unexpected",
            Result.Err(_) => "missing-err",
          });
        }
        `,
        'utf8',
      );
      let out = '';
      let err = '';
      const code = runCli(
        ['run', 'app.tied', '--', join(dir, 'data.txt'), join(dir, 'nope.txt')],
        {
          stdout: (t) => { out += t; },
          stderr: (t) => { err += t; },
          color: false,
          cwd: dir,
          env: process.env,
        },
      );
      expect(err).toBe('');
      expect(code).toBe(0);
      expect(out.trim().split('\n')).toEqual(['2', 'hello-file', 'missing-err']);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('emits per-module CommonJS files with compileModules and --emit-modules', async () => {
    const { mkdtempSync, rmSync, writeFileSync, existsSync } = await import('node:fs');
    const { tmpdir } = await import('node:os');
    const { join } = await import('node:path');
    const { spawnSync } = await import('node:child_process');
    const { runCli } = await import('../src/cli.js');
    const dir = mkdtempSync(join(tmpdir(), 'tied-mod-'));
    try {
      writeFileSync(
        join(dir, 'helper.tied'),
        `export function greet(name: string): string { return \`hi \${name}\`; }`,
        'utf8',
      );
      writeFileSync(
        join(dir, 'main.tied'),
        `import { greet } from "./helper.tied"; function main(): void { console.log(greet("world")); }`,
        'utf8',
      );
      const outDir = join(dir, 'out');
      let err = '';
      const code = runCli(['build', 'main.tied', '--emit-modules', '-o', outDir], {
        stdout: () => {},
        stderr: (t) => { err += t; },
        color: false,
        cwd: dir,
        env: process.env,
      });
      expect(err).toBe('');
      expect(code).toBe(0);
      expect(existsSync(join(outDir, 'helper.js'))).toBe(true);
      expect(existsSync(join(outDir, 'main.js'))).toBe(true);
      const run = spawnSync(process.execPath, [join(outDir, 'main.js')], { encoding: 'utf8' });
      expect(run.status).toBe(0);
      expect(run.stdout.trim()).toBe('hi world');
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });
});
