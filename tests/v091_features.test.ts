import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { ReplSession, type CliIO } from '../src/cli.js';
import { LspSession } from '../src/lsp.js';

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

function capture(cwd: string): { io: CliIO; stdout(): string; stderr(): string } {
  let out = '';
  let err = '';
  return {
    io: {
      stdout: (t) => {
        out += t;
      },
      stderr: (t) => {
        err += t;
      },
      cwd,
      color: false,
      env: process.env,
    },
    stdout: () => out,
    stderr: () => err,
  };
}

describe('v0.9.1 features: std/async, std/path, std/fs.removeFile, std/json.parseValue, LSP completion, REPL, tiedc eval/fmt', () => {
  it('runs std/async, std/path, std/fs.removeFile, and std/json parseValue/stringifyValue identically on JS & Native', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-091-'));
    tempDirs.push(dir);
    const file = join(dir, 'app.tied');
    const tmpJs = join(dir, 'del_js.txt');
    const tmpNative = join(dir, 'del_native.txt');

    writeFileSync(
      file,
      `
import { all } from "std/async";
import { join, dirname, basename, extname } from "std/path";
import { exists, writeTextFile, removeFile } from "std/fs";
import { args } from "std/io";
import { JsonValue, JsonEntry, parseValue, stringifyValue } from "std/json";
import { Result } from "std/result";

async function task(n: number): Promise<number> {
  return n + 10;
}

async function main(): Promise<void> {
  const vals = await all([task(1), task(2), task(3)]);
  console.log(\`\${vals[0]},\${vals[1]},\${vals[2]}\`);

  console.log(join("a/b/", "/c.tied"));
  console.log(dirname("a/b/c.tied"));
  console.log(basename("a/b/c.tied"));
  console.log(extname("a/b/c.tied"));

  const p = args()[0];
  const _w = writeTextFile(p, "temp");
  console.log(exists(p));
  const removed = match (removeFile(p)) {
    Result.Ok(ok) => ok,
    Result.Err(_) => false,
  };
  console.log(removed);
  console.log(exists(p));

  const parsed = match (parseValue(" { \\"ok\\": true, \\"arr\\": [1, null, \\"hi\\"] } ")) {
    Result.Ok(v) => stringifyValue(v),
    Result.Err(e) => e,
  };
  console.log(parsed);

  const built = JsonValue.Obj([JsonEntry.Pair("x", JsonValue.Num(9))]);
  console.log(stringifyValue(built));
}
`,
      'utf8',
    );

    const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js', '--', tmpJs], {
      encoding: 'utf8',
    });
    expect(js.stderr).toBe('');
    expect(js.status).toBe(0);

    const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native', '--', tmpNative], {
      encoding: 'utf8',
    });
    expect(native.stderr).toBe('');
    expect(native.status).toBe(0);

    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim().split('\n')).toEqual([
      '11,12,13',
      'a/b/c.tied',
      'a/b',
      'c.tied',
      '.tied',
      'true',
      'true',
      'false',
      '{"ok":true,"arr":[1,null,"hi"]}',
      '{"x":9}',
    ]);
  }, 30_000);

  it('supports LSP completion for std/* imports, declarations, and keywords', () => {
    const lsp = new LspSession();
    const importUri = 'file:///import_comp.tied';
    lsp.open(importUri, 'import { all } from "std/\n');

    const modItems = lsp.completion(importUri, { line: 0, character: 25 });
    expect(modItems.some((i) => i.label === 'std/async')).toBe(true);
    expect(modItems.some((i) => i.label === 'std/path')).toBe(true);
    expect(modItems.some((i) => i.label === 'std/json')).toBe(true);
    expect(modItems.some((i) => i.label === 'std/map')).toBe(true);

    const validUri = 'file:///valid_comp.tied';
    lsp.open(validUri, 'async function greet(): Promise<void> {}\n');
    const generalItems = lsp.completion(validUri, { line: 0, character: 0 });
    expect(generalItems.some((i) => i.label === 'greet')).toBe(true);
    expect(generalItems.some((i) => i.label === 'async')).toBe(true);
    expect(generalItems.some((i) => i.label === 'Promise')).toBe(true);
  });

  it('supports interactive ReplSession across declarations, bindings, and expressions', () => {
    const dir = mkdtempSync(join(tmpdir(), 'tied-repl-'));
    tempDirs.push(dir);
    const repl = new ReplSession();

    const c1 = capture(dir);
    expect(repl.evalLine('function dbl(x: number): number { return x * 2; }', c1.io)).toBe(0);
    expect(repl.evalLine('const base = 21;', c1.io)).toBe(0);
    expect(repl.evalLine('dbl(base)', c1.io)).toBe(0);
    expect(c1.stderr()).toBe('');
    expect(c1.stdout().trim()).toBe('42');
  });

  it('supports standalone tiedc eval and tiedc fmt', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    const dir = mkdtempSync(join(tmpdir(), 'tied-tiedc-091-'));
    tempDirs.push(dir);

    const evNative = spawnSync(
      TIEDC_BIN,
      ['eval', 'console.log(6 * 7);', '--target', 'native'],
      { encoding: 'utf8' },
    );
    expect(evNative.stderr).toBe('');
    expect(evNative.status).toBe(0);
    expect(evNative.stdout.trim()).toBe('42');

    const evJs = spawnSync(
      TIEDC_BIN,
      ['eval', 'console.log(6 * 7);', '--target', 'js'],
      { encoding: 'utf8' },
    );
    expect(evJs.stderr).toBe('');
    expect(evJs.status).toBe(0);
    expect(evJs.stdout.trim()).toBe('42');

    const messyFile = join(dir, 'messy.tied');
    writeFileSync(messyFile, 'function main(): void {\nconsole.log(1);\n}\n', 'utf8');

    const checkFail = spawnSync(TIEDC_BIN, ['fmt', messyFile, '--check'], { encoding: 'utf8' });
    expect(checkFail.status).toBe(1);

    const fmtRun = spawnSync(TIEDC_BIN, ['fmt', messyFile], { encoding: 'utf8' });
    expect(fmtRun.status).toBe(0);
    expect(readFileSync(messyFile, 'utf8')).toBe('function main(): void {\n  console.log(1);\n}\n');

    const checkPass = spawnSync(TIEDC_BIN, ['fmt', messyFile, '--check'], { encoding: 'utf8' });
    expect(checkPass.status).toBe(0);
  }, 30_000);
});
