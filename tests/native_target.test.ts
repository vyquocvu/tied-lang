import { spawnSync } from 'node:child_process';
import {
  existsSync,
  mkdtempSync,
  readFileSync,
  rmSync,
  writeFileSync,
} from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { runCli, type CliIO } from '../src/cli.js';
import { compileBundleToC, compileToC } from '../src/index.js';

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
  const directory = mkdtempSync(join(tmpdir(), 'tied-native-'));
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
      cwd,
      color: false,
      env: process.env,
    },
    stdout: () => out,
    stderr: () => err,
  };
}

const TIEDC_BIN = resolve(
  import.meta.dirname,
  '..',
  'crates',
  'tiedc',
  'target',
  'release',
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);

describe('native target (C11 & tiedc)', () => {
  it('compiles source to C11 via compileToC', () => {
    const result = compileToC(`
function add(a: number, b: number): number {
  return a + b;
}

function main(): void {
  console.log(add(20, 22));
}
`);
    expect(result.diagnostics).toEqual([]);
    expect(result.code).toContain('int main(int argc, char** argv)');
    expect(result.code).toContain('tied_log');
  });

  it('rejects JS extern declarations on native target with E0238', () => {
    const single = compileToC(`
extern function jsOnly(): number;

function main(): void {
  console.log(1);
}
`);
    expect(single.diagnostics.some((d) => d.code === 'E0238')).toBe(true);

    const bundled = compileBundleToC('main.tied', {
      'main.tied': `
extern function jsOnly(): number;

function main(): void {
  console.log(1);
}
`,
    });
    expect(bundled.diagnostics.some((d) => d.code === 'E0238')).toBe(true);
  });

  it('builds and runs native binary via tied CLI with closures, value semantics, match guards, optional fields, and std/io', () => {
    const dir = makeTempDir();
    const dataFile = join(dir, 'input.txt');
    writeFileSync(dataFile, 'hello-native', 'utf8');

    const mainFile = join(dir, 'app.tied');
    writeFileSync(
      mainFile,
      `
import { args, readTextFile } from "std/io";
import { Result } from "std/result";

type User = {
  name: string,
  age?: number,
};

enum Shape {
  Circle(number),
  Rect(number, number),
}

function makeAdder(n: number): (number) => number {
  return (x: number): number => x + n;
}

function describeShape(s: Shape): string {
  return match (s) {
    Shape.Circle(r) when r > 5 => \`big circle \${r}\`,
    Shape.Circle(r) => \`small circle \${r}\`,
    Shape.Rect(w, h) => \`rect \${w}x\${h}\`,
  };
}

function main(): void {
  const add10 = makeAdder(10);
  console.log(add10(1));
  console.log(add10(2));

  const a = { x: 1, nested: { y: 2 } };
  let b = a;
  b.nested.y = 99;
  console.log(\`\${a.nested.y},\${b.nested.y}\`);

  const u1: User = { name: "An" };
  const u2: User = { name: "Binh", age: 30 };
  console.log(\`\${has(u1.age)},\${has(u2.age)}\`);

  const { name } = u2;
  console.log(name);

  console.log(describeShape(Shape.Circle(10)));
  console.log(describeShape(Shape.Rect(3, 4)));

  const cliArgs = args();
  console.log(cliArgs[0]);
  const content = match (readTextFile(cliArgs[1])) {
    Result.Ok(text) => text,
    Result.Err(err) => err,
  };
  console.log(content);
}
`,
      'utf8',
    );

    const outBin = join(dir, process.platform === 'win32' ? 'app.exe' : 'app');
    const buildIo = capture(dir);
    const buildExit = runCli(
      ['build', mainFile, '--target', 'native', '-o', outBin],
      buildIo.io,
    );
    expect(buildIo.stderr()).toBe('');
    expect(buildExit).toBe(0);
    expect(existsSync(outBin)).toBe(true);

    const binRun = spawnSync(outBin, ['flag1', dataFile], {
      cwd: dir,
      encoding: 'utf8',
    });
    expect(binRun.status).toBe(0);
    expect(binRun.stdout.trim().split('\n')).toEqual([
      '11',
      '12',
      '2,99',
      'false,true',
      'Binh',
      'big circle 10',
      'rect 3x4',
      'flag1',
      'hello-native',
    ]);

    const runIo = capture(dir);
    const runExit = runCli(
      ['run', mainFile, '--target', 'native', '--', 'flag2', dataFile],
      runIo.io,
    );
    expect(runIo.stderr()).toBe('');
    expect(runExit).toBe(0);
    expect(runIo.stdout().trim().split('\n')).toEqual([
      '11',
      '12',
      '2,99',
      'false,true',
      'Binh',
      'big circle 10',
      'rect 3x4',
      'flag2',
      'hello-native',
    ]);
  }, 30_000);

  it('runs standalone tiedc binary (build, run, check, --target js, --emit-c)', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);

    const dir = makeTempDir();
    const srcFile = join(dir, 'hello.tied');
    writeFileSync(
      srcFile,
      `
function greet(who: string): string {
  return \`hi \${who}\`;
}

function main(): void {
  console.log(greet("tiedc"));
}
`,
      'utf8',
    );

    const checkRes = spawnSync(TIEDC_BIN, ['check', srcFile], {
      cwd: dir,
      encoding: 'utf8',
    });
    expect(checkRes.status).toBe(0);

    const cOut = join(dir, 'hello.c');
    const emitCRes = spawnSync(
      TIEDC_BIN,
      ['build', srcFile, '--emit-c', '-o', cOut],
      { cwd: dir, encoding: 'utf8' },
    );
    expect(emitCRes.status).toBe(0);
    expect(readFileSync(cOut, 'utf8')).toContain('int main(int argc, char** argv)');

    const jsOut = join(dir, 'hello.mjs');
    const jsRes = spawnSync(
      TIEDC_BIN,
      ['build', srcFile, '--target', 'js', '-o', jsOut],
      { cwd: dir, encoding: 'utf8' },
    );
    expect(jsRes.status).toBe(0);
    expect(readFileSync(jsOut, 'utf8')).toContain('greet');

    const binOut = join(dir, 'hello');
    const binRes = spawnSync(
      TIEDC_BIN,
      ['build', srcFile, '--target', 'native', '-o', binOut],
      { cwd: dir, encoding: 'utf8' },
    );
    expect(binRes.status).toBe(0);

    const execRes = spawnSync(binOut, [], { cwd: dir, encoding: 'utf8' });
    expect(execRes.status).toBe(0);
    expect(execRes.stdout.trim()).toBe('hi tiedc');

    const runNativeRes = spawnSync(TIEDC_BIN, ['run', srcFile], {
      cwd: dir,
      encoding: 'utf8',
    });
    expect(runNativeRes.status).toBe(0);
    expect(runNativeRes.stdout.trim()).toBe('hi tiedc');

    const runJsRes = spawnSync(
      TIEDC_BIN,
      ['run', srcFile, '--target', 'js'],
      { cwd: dir, encoding: 'utf8' },
    );
    expect(runJsRes.status).toBe(0);
    expect(runJsRes.stdout.trim()).toBe('hi tiedc');
  }, 30_000);
});
