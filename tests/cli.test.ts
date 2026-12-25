import { spawnSync } from 'node:child_process';
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { runCli, type CliIO } from '../src/cli.js';
import { VERSION } from '../src/version.js';

interface CapturedIO {
  readonly io: CliIO;
  stdout(): string;
  stderr(): string;
}

const tempDirectories: string[] = [];

afterEach(() => {
  while (tempDirectories.length > 0) {
    const directory = tempDirectories.pop();
    if (directory !== undefined) {
      rmSync(directory, { recursive: true, force: true });
    }
  }
});

function makeTempDir(): string {
  const directory = mkdtempSync(join(tmpdir(), 'tied-cli-'));
  tempDirectories.push(directory);
  return directory;
}

function capture(cwd: string): CapturedIO {
  let out = '';
  let err = '';
  return {
    io: {
      stdout: (text) => {
        out += text;
      },
      stderr: (text) => {
        err += text;
      },
      color: false,
      cwd,
      env: process.env,
    },
    stdout: () => out,
    stderr: () => err,
  };
}

function writeFile(directory: string, name: string, content: string): string {
  const path = join(directory, name);
  writeFileSync(path, content, 'utf8');
  return path;
}

const HELLO = `function main(): void {\n  console.log("Hello from TiedScript!");\n}\n`;

const TYPE_ERROR = `function main(): void {\n  const x: number = "hi";\n  console.log(x);\n}\n`;

const WARNING = `function main(): void {\n  let x = 1;\n  console.log(x);\n}\n`;

describe('CLI: usage and help', () => {
  it('prints help with no arguments and for --help', () => {
    const dir = makeTempDir();
    for (const args of [[], ['--help'], ['-h'], ['help']]) {
      const output = capture(dir);
      expect(runCli(args, output.io)).toBe(0);
      expect(output.stdout()).toContain('Usage:');
      expect(output.stdout()).toContain('tied build <file.tied>');
      expect(output.stdout()).toContain('tied run <file.tied>');
      expect(output.stderr()).toBe('');
    }
  });

  it('prints the version', () => {
    const dir = makeTempDir();
    for (const args of [['--version'], ['-V']]) {
      const output = capture(dir);
      expect(runCli(args, output.io)).toBe(0);
      expect(output.stdout()).toBe(`tiedscript ${VERSION}\n`);
      expect(output.stderr()).toBe('');
    }
  });

  it('reports invalid commands and options with exit code 2', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);

    const cases: readonly [readonly string[], RegExp][] = [
      [['frobnicate'], /unknown command `frobnicate`/],
      [['build'], /`build` requires an input file/],
      [['build', 'hello.tied', '--bogus'], /unknown option `--bogus`/],
      [['build', 'hello.tied', '-o'], /option `-o` requires an output path/],
      [['build', 'hello.tied', '--output='], /option `--output` requires an output path/],
      [['check', 'hello.tied', '-o', 'out.js'], /unknown option `-o` for `check`/],
      [['check', 'hello.tied', 'other.tied'], /unexpected extra argument `other.tied`/],
      [['run', 'hello.tied', 'extra'], /unexpected extra argument `extra`/],
    ];
    for (const [args, pattern] of cases) {
      const output = capture(dir);
      expect(runCli(args, output.io)).toBe(2);
      expect(output.stdout()).toBe('');
      expect(output.stderr()).toMatch(pattern);
    }
  });
});

describe('CLI: build', () => {
  it('writes <name>.js next to the input by default and the output runs in Node', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);
    const output = capture(dir);

    expect(runCli(['build', 'hello.tied'], output.io)).toBe(0);
    expect(output.stdout()).toBe('');
    expect(output.stderr()).toBe('');

    const generated = join(dir, 'hello.js');
    expect(existsSync(generated)).toBe(true);
    const code = readFileSync(generated, 'utf8');
    expect(code).toContain('"use strict";');
    expect(code).toContain('function main()');
    expect(code).toContain('  main();');
    expect(code.trimEnd().endsWith('})();')).toBe(true);

    const executed = spawnSync(process.execPath, [generated], { encoding: 'utf8' });
    expect(executed.status).toBe(0);
    expect(executed.stdout).toBe('Hello from TiedScript!\n');
  });

  it('honors -o and --output= custom paths', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);
    writeFile(dir, '.keep', '');

    const first = capture(dir);
    expect(runCli(['build', 'hello.tied', '-o', 'custom.mjs'], first.io)).toBe(0);
    expect(first.stdout()).toBe('');
    expect(first.stderr()).toBe('');
    expect(readFileSync(join(dir, 'custom.mjs'), 'utf8')).toContain('function main()');

    const second = capture(dir);
    expect(runCli(['build', '--output=other.js', 'hello.tied'], second.io)).toBe(0);
    expect(existsSync(join(dir, 'other.js'))).toBe(true);
  });

  it('writes JavaScript to stdout with -o - and creates no file', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);
    const output = capture(dir);
    expect(runCli(['build', 'hello.tied', '-o', '-'], output.io)).toBe(0);
    expect(output.stderr()).toBe('');
    expect(output.stdout()).toContain('function main()');
    expect(output.stdout()).toContain('  main();');
    expect(output.stdout().trimEnd().endsWith('})();')).toBe(true);
    expect(existsSync(join(dir, 'hello.js'))).toBe(false);
  });

  it('appends .js when the input does not end in .tied', () => {
    const dir = makeTempDir();
    writeFile(dir, 'program.txt', HELLO);
    const output = capture(dir);
    expect(runCli(['build', 'program.txt'], output.io)).toBe(0);
    expect(existsSync(join(dir, 'program.txt.js'))).toBe(true);
  });

  it('reports input and output I/O errors', () => {
    const dir = makeTempDir();
    const missingInput = capture(dir);
    expect(runCli(['build', 'missing.tied'], missingInput.io)).toBe(1);
    expect(missingInput.stderr()).toMatch(/cannot read `missing\.tied`/);

    writeFile(dir, 'hello.tied', HELLO);
    const missingDirectory = capture(dir);
    expect(runCli(['build', 'hello.tied', '-o', 'missing/out.js'], missingDirectory.io)).toBe(1);
    expect(missingDirectory.stderr()).toMatch(/cannot write `missing\/out\.js`/);
  });

  it('refuses to overwrite the input file', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);
    const output = capture(dir);
    expect(runCli(['build', 'hello.tied', '-o', 'hello.tied'], output.io)).toBe(1);
    expect(output.stderr()).toMatch(/refusing to overwrite input file `hello\.tied`/);
    expect(readFileSync(join(dir, 'hello.tied'), 'utf8')).toBe(HELLO);
  });

  it('prints formatted diagnostics and writes no output on errors', () => {
    const dir = makeTempDir();
    writeFile(dir, 'bad.tied', TYPE_ERROR);
    const output = capture(dir);

    expect(runCli(['build', 'bad.tied'], output.io)).toBe(1);
    expect(output.stdout()).toBe('');
    expect(output.stderr()).toContain('error[E0201]: expected `number`, found `string`');
    expect(output.stderr()).toContain('--> bad.tied:2:21');
    expect(output.stderr()).toContain('2 |   const x: number = "hi";');
    expect(output.stderr()).toContain('^^^^');
    expect(existsSync(join(dir, 'bad.js'))).toBe(false);
  });

  it('formats syntax and lexical errors', () => {
    const dir = makeTempDir();
    writeFile(dir, 'syntax.tied', 'function main(): void {\n  const x = 1\n}\n');
    const syntax = capture(dir);
    expect(runCli(['check', 'syntax.tied'], syntax.io)).toBe(1);
    expect(syntax.stderr()).toContain('error[E0100]');
    expect(syntax.stderr()).toContain('--> syntax.tied:3:1');

    writeFile(dir, 'lex.tied', 'function main(): void { const x = 01; }\n');
    const lexical = capture(dir);
    expect(runCli(['check', 'lex.tied'], lexical.io)).toBe(1);
    expect(lexical.stderr()).toContain('error[E0005]');
  });
});

describe('CLI: check and warnings', () => {
  it('exits quietly on valid files', () => {
    const dir = makeTempDir();
    writeFile(dir, 'hello.tied', HELLO);
    const output = capture(dir);
    expect(runCli(['check', 'hello.tied'], output.io)).toBe(0);
    expect(output.stdout()).toBe('');
    expect(output.stderr()).toBe('');
  });

  it('prints warnings but succeeds by default', () => {
    const dir = makeTempDir();
    writeFile(dir, 'warn.tied', WARNING);

    const check = capture(dir);
    expect(runCli(['check', 'warn.tied'], check.io)).toBe(0);
    expect(check.stdout()).toBe('');
    expect(check.stderr()).toContain(
      'warning[W0302]: variable `x` is declared with `let` but never reassigned',
    );
    expect(check.stderr()).not.toContain('error[');

    const build = capture(dir);
    expect(runCli(['build', 'warn.tied'], build.io)).toBe(0);
    expect(build.stderr()).toContain('warning[W0302]');
    expect(existsSync(join(dir, 'warn.js'))).toBe(true);
  });

  it('fails on warnings with --deny-warnings', () => {
    const dir = makeTempDir();
    writeFile(dir, 'warn.tied', WARNING);

    const check = capture(dir);
    expect(runCli(['check', 'warn.tied', '--deny-warnings'], check.io)).toBe(1);
    expect(check.stderr()).toContain('warning[W0302]');
    expect(check.stderr()).not.toContain('error[');

    const build = capture(dir);
    expect(runCli(['build', '--deny-warnings', 'warn.tied'], build.io)).toBe(1);
    expect(build.stderr()).toContain('warning[W0302]');
    expect(existsSync(join(dir, 'warn.js'))).toBe(false);
  });
});

describe('CLI: run', () => {
  it('compiles and executes a program with Node, forwarding program arguments', () => {
    const dir = makeTempDir();
    writeFile(dir, 'main.tied', `function main(): void {\n  console.log("one");\n  console.log(2);\n}\n`);
    const output = capture(dir);
    expect(runCli(['run', 'main.tied', '--', '--flag', 'value'], output.io)).toBe(0);
    expect(output.stdout()).toBe('one\n2\n');
    expect(output.stderr()).toBe('');
  });

  it('does not leave generated files in the working directory', () => {
    const dir = makeTempDir();
    writeFile(dir, 'main.tied', HELLO);
    const output = capture(dir);
    expect(runCli(['run', 'main.tied'], output.io)).toBe(0);
    expect(existsSync(join(dir, 'main.js'))).toBe(false);
  });

  it('propagates a failing program exit code and stderr', () => {
    const dir = makeTempDir();
    writeFile(dir, 'boom.tied', `function main(): void {\n  console.log("before");\n  panic("boom");\n}\n`);
    const output = capture(dir);
    expect(runCli(['run', 'boom.tied'], output.io)).toBe(1);
    expect(output.stdout()).toBe('before\n');
    expect(output.stderr()).toContain('boom');
    expect(output.stderr()).toMatch(/Error/);
  });

  it('does not run a program that has compile errors', () => {
    const dir = makeTempDir();
    writeFile(dir, 'bad.tied', TYPE_ERROR);
    const output = capture(dir);
    expect(runCli(['run', 'bad.tied'], output.io)).toBe(1);
    expect(output.stdout()).toBe('');
    expect(output.stderr()).toContain('error[E0201]');
  });

  it('does not run a program with warnings under --deny-warnings', () => {
    const dir = makeTempDir();
    writeFile(dir, 'warn.tied', WARNING);
    const output = capture(dir);
    expect(runCli(['run', 'warn.tied', '--deny-warnings'], output.io)).toBe(1);
    expect(output.stdout()).toBe('');
    expect(output.stderr()).toContain('warning[W0302]');
  });
});
