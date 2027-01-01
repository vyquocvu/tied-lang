import { spawnSync } from 'node:child_process';
import { existsSync, mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join, resolve } from 'node:path';
import { afterEach, describe, expect, it } from 'vitest';
import { compile } from '../src/compiler.js';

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
  const dir = mkdtempSync(join(tmpdir(), 'tied-p4-eff-'));
  tempDirs.push(dir);
  const file = join(dir, 'main.tied');
  writeFileSync(file, source, 'utf8');
  const js = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], { encoding: 'utf8' });
  const native = spawnSync(TIEDC_BIN, ['run', file, '--target', 'native'], { encoding: 'utf8' });
  return { js, native };
}

describe('Phase 4: Typed Effects (`needs`) and Refinement Types (`where`)', () => {
  it('runs functions with `needs { ... }` and `where` refined types identically on JS & Native', () => {
    const source = `
type Port = i32 where self >= 1 && self <= 65535;
type Month = number where self >= 1 && self <= 12;

function readPort(): Port needs { Fs } {
  const p: Port = 8080;
  return p;
}

function loadServerInfo(): string needs { Fs } {
  const port: Port = readPort();
  const m: Month = 12;
  const widened: i32 = port;
  return \`port=\${widened},month=\${m}\`;
}

function main(): void {
  console.log(loadServerInfo());
}
`;
    const { js, native } = runBothTargets(source);
    expect(js.status).toBe(0);
    expect(native.status).toBe(0);
    expect(native.stdout).toBe(js.stdout);
    expect(js.stdout.trim()).toBe('port=8080,month=12');
  });

  it('rejects calling an effectful function without declaring `needs` (E0260) and warns on unused `needs` (W0306)', () => {
    const missingEff = compile(
      `
function readDisk(): string needs { Fs } { return "ok"; }
function pureCaller(): string { return readDisk(); }
function main(): void { console.log(pureCaller()); }
`,
      { fileName: 'missing_effect.tied' },
    );
    expect(missingEff.diagnostics.map((d) => d.code)).toContain('E0260');

    const unusedEff = compile(
      `
function idle(): number needs { Clock } { return 1; }
function main(): void { console.log(idle()); }
`,
      { fileName: 'unused_effect.tied' },
    );
    expect(unusedEff.diagnostics.map((d) => d.code)).toContain('W0306');
  });

  it('rejects out-of-range refinement literals (E0270) and unvalidated raw-to-refined assignment (E0271)', () => {
    const badLit = compile(
      `
type Port = i32 where self >= 1 && self <= 65535;
function main(): void {
  const p: Port = 0;
  console.log(p);
}
`,
      { fileName: 'bad_port_lit.tied' },
    );
    expect(badLit.diagnostics.map((d) => d.code)).toContain('E0270');

    const unvalidated = compile(
      `
type Port = i32 where self >= 1 && self <= 65535;
function main(): void {
  const raw: i32 = 8080;
  const p: Port = raw;
  console.log(p);
}
`,
      { fileName: 'unvalidated_port.tied' },
    );
    expect(unvalidated.diagnostics.map((d) => d.code)).toContain('E0271');
  });
});
