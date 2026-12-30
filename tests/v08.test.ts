import { existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { compile } from '../src/index.js';
import { formatTiedSource } from '../src/fmt.js';
import { IncrementalCompiler, runCli } from '../src/cli.js';
import { LspSession } from '../src/lsp.js';
import { compileErrorCodes, runProgram } from './helpers.js';

describe('v0.8 tooling and JavaScript interop', () => {
  it('formatter is idempotent on all example files and ignores braces in strings/comments', () => {
    const dir = fileURLToPath(new URL('../examples', import.meta.url));
    const files = readdirSync(dir).filter((f) => f.endsWith('.tied'));
    expect(files.length).toBeGreaterThan(0);
    for (const file of files) {
      const source = readFileSync(join(dir, file), 'utf8');
      const once = formatTiedSource(source);
      const twice = formatTiedSource(once);
      expect(twice).toBe(once);
    }

    const messy = `function main(): void {\n// comment with }\nconst s = "string with { { {";\nconst t = \`tmpl \${1 + 2} }\`;\nconsole.log(s);\nconsole.log(t);\n}\n`;
    const formatted = formatTiedSource(messy);
    expect(formatted).toContain('  // comment with }\n  const s = "string with { { {";\n');
    expect(formatTiedSource(formatted)).toBe(formatted);
  });

  it('supports tied fmt --check', () => {
    let stderr = '';
    const code = runCli(['fmt', 'examples/hello.tied', '--check'], {
      stdout: () => {},
      stderr: (s) => {
        stderr += s;
      },
      color: false,
      cwd: process.cwd(),
      env: process.env,
    });
    expect(code).toBe(0);
    expect(stderr).toBe('');
  });

  it('emits v3 source maps and maps tied run stack traces back to .tied lines', () => {
    const res = compile(`function boom(): void {\n  panic("kaboom");\n}\nfunction main(): void {\n  boom();\n}\n`, {
      fileName: 'crash.tied',
    });
    expect(res.sourceMap).not.toBeNull();
    const map = JSON.parse(res.sourceMap!) as { version: number; sources: string[]; mappings: string };
    expect(map.version).toBe(3);
    expect(map.sources).toEqual(['crash.tied']);
    expect(map.mappings.length).toBeGreaterThan(0);

    const dir = mkdtempSync(join(tmpdir(), 'tied-sm-'));
    try {
      const tiedPath = join(dir, 'crash.tied');
      writeFileSync(
        tiedPath,
        `function boom(): void {\n  panic("kaboom");\n}\nfunction main(): void {\n  boom();\n}\n`,
        'utf8',
      );
      let stderr = '';
      const exitCode = runCli(['run', 'crash.tied'], {
        stdout: () => {},
        stderr: (s) => {
          stderr += s;
        },
        color: false,
        cwd: dir,
        env: process.env,
      });
      expect(exitCode).toBe(1);
      expect(stderr).toContain('crash.tied:2:');

      const outJs = join(dir, 'out.js');
      const buildCode = runCli(['build', 'crash.tied', '--source-map', '-o', outJs], {
        stdout: () => {},
        stderr: () => {},
        color: false,
        cwd: dir,
        env: process.env,
      });
      expect(buildCode).toBe(0);
      expect(existsSync(`${outJs}.map`)).toBe(true);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('supports incremental recompilation for watch mode', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-watch-'));
    try {
      const file = join(dir, 'app.tied');
      writeFileSync(file, `function main(): void { console.log(1); }\n`, 'utf8');
      const inc = new IncrementalCompiler();
      const io = {
        stdout: () => {},
        stderr: () => {},
        color: false,
        cwd: dir,
        env: process.env,
      };
      const first = inc.compileIfChanged(file, false, io);
      expect(first.ok).toBe(true);
      expect(first.recompiled).toBe(true);
      expect(inc.compileCount).toBe(1);

      const second = inc.compileIfChanged(file, false, io);
      expect(second.recompiled).toBe(false);
      expect(inc.compileCount).toBe(1);

      writeFileSync(file, `function main(): void { console.log(2); }\n`, 'utf8');
      const third = inc.compileIfChanged(file, false, io);
      expect(third.ok).toBe(true);
      expect(third.recompiled).toBe(true);
      expect(inc.compileCount).toBe(2);
    } finally {
      rmSync(dir, { recursive: true, force: true });
    }
  });

  it('provides LSP diagnostics, hover, definition, references, rename, and formatting', () => {
    const lsp = new LspSession();
    const uri = 'file:///app.tied';
    const src = `function add(a: number, b: number): number {\nreturn a + b;\n}\nfunction main(): void {\n  console.log(add(1, 2));\n}\n`;
    const diags = lsp.open(uri, src);
    expect(diags).toEqual([]);

    // Hover on `add` at line 4, char 14
    const hover = lsp.hover(uri, { line: 4, character: 15 });
    expect(hover?.contents.value).toContain('function add(a: number, b: number): number');

    // Go to definition on `add` at line 4, char 15
    const def = lsp.definition(uri, { line: 4, character: 15 });
    expect(def?.range.start).toEqual({ line: 0, character: 9 });

    // References & rename on `add`
    const refs = lsp.references(uri, { line: 4, character: 15 });
    expect(refs.length).toBe(2);
    const rename = lsp.rename(uri, { line: 4, character: 15 }, 'sum');
    expect(rename?.changes[uri]?.length).toBe(2);

    // Formatting
    const edits = lsp.formatting(uri);
    expect(edits.length).toBe(1);
    expect(edits[0]!.newText).toContain('  return a + b;\n');

    // Diagnostics on error
    const errDiags = lsp.update(uri, `function main(): void { const x: number = "bad"; console.log(x); }`);
    expect(errDiags.length).toBe(1);
    expect(errDiags[0]!.code).toBe('E0201');
  });

  it('supports explicit extern JS interop with boundary error policy', () => {
    const { output } = runProgram(`
      type Box = { n: number };
      extern function jsSqrt(x: number): number = "Math.sqrt";
      extern function jsParse(s: string): Box = "JSON.parse";
      function main(): void {
        console.log(jsSqrt(25));
        const obj = jsParse("{\\"n\\":7}");
        console.log(obj.n);
      }
    `);
    expect(output).toEqual([5, 7]);

    // Failure path wraps thrown JS exceptions with a TiedScript boundary error.
    expect(() =>
      runProgram(`
        type Box = { n: number };
        extern function jsParse(s: string): Box = "JSON.parse";
        function main(): void {
          const obj = jsParse("{bad");
          console.log(obj.n);
        }
      `),
    ).toThrow(/TiedScript extern `jsParse` threw:/);

    // Rejects non-boundary types (enums) in extern signatures.
    const badCodes = compileErrorCodes(`
      enum E { A }
      extern function bad(e: E): void;
      function main(): void {}
    `);
    expect(badCodes).toEqual(['E0201']);
  });

  it('validates extern return schemas at runtime to prevent type pollution', () => {
    // Field `n` declared as number, JS returns string -> runtime error
    expect(() =>
      runProgram(`
        type Box = { n: number };
        extern function jsParse(s: string): Box = "JSON.parse";
        function main(): void {
          const obj = jsParse("{\\"n\\":\\"oops\\"}");
          console.log(obj.n);
        }
      `),
    ).toThrow(/expected number, got string/);

    // Missing required field `n`
    expect(() =>
      runProgram(`
        type Box = { n: number };
        extern function jsParse(s: string): Box = "JSON.parse";
        function main(): void {
          const obj = jsParse("{}");
          console.log(obj.n);
        }
      `),
    ).toThrow(/missing required field/);

    // Array element mismatch
    expect(() =>
      runProgram(`
        extern function jsParseNums(s: string): number[] = "JSON.parse";
        function main(): void {
          const xs = jsParseNums("[1, \\"bad\\"]");
          console.log(xs[0]);
        }
      `),
    ).toThrow(/expected number, got string/);
  });

  it('shows async keyword in LSP hover for async functions', () => {
    const lsp = new LspSession();
    const uri = 'file:///async.tied';
    const src = 'async function fetchN(): Promise<number> { return 1; }\nasync function main(): Promise<void> { console.log(await fetchN()); }\n';
    expect(lsp.open(uri, src)).toEqual([]);
    const hover = lsp.hover(uri, { line: 0, character: 16 });
    expect(hover?.contents.value).toContain('async function fetchN(): Promise<number>');
  });
});

