import { mkdtempSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { runCli, type CliIO } from '../src/cli.js';

it('reports each imported Tied test independently on JS and Native', () => {
  const dir = mkdtempSync(join(tmpdir(), 'tied-test-command-'));
  try {
    writeFileSync(join(dir, 'math.tied'), 'export function add(a: number, b: number): number { return a + b; }');
    writeFileSync(join(dir, 'math_test.tied'), `
import { add } from "./math.tied";
function test_pass(): void { if (add(2, 3) !== 5) { panic("bad sum"); } }
function test_fail(): void { panic("expected failure"); }
function test_after(): void { if (add(1, 1) !== 2) { panic("bad sum"); } }
`);
    const stdout: string[] = [];
    const stderr: string[] = [];
    const io: CliIO = {
      stdout: (text) => stdout.push(text),
      stderr: (text) => stderr.push(text),
      cwd: dir,
      env: process.env,
      color: false,
    };
    expect(runCli(['test', 'math_test.tied', '--target', 'both'], io)).toBe(1);
    expect(stdout.join('')).toContain('PASS js test_pass\nFAIL js test_fail\nPASS js test_after\n');
    expect(stdout.join('')).toContain('PASS native test_pass\nFAIL native test_fail\nPASS native test_after\n');
    expect(stderr.join('')).toContain('expected failure');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

it('returns structured results for std/test assertions on both targets', () => {
  const dir = mkdtempSync(join(tmpdir(), 'tied-test-json-'));
  try {
    writeFileSync(join(dir, 'sample.tied'), `
import { assertEqualNumber } from "std/test";
function test_good(): void { assertEqualNumber(2 + 3, 5); }
function test_bad(): void { assertEqualNumber(2 + 3, 6); }
`);
    const stdout: string[] = [];
    const io: CliIO = {
      stdout: (text) => stdout.push(text), stderr: () => undefined,
      cwd: dir, env: process.env, color: false,
    };
    expect(runCli(['test', 'sample.tied', '--target', 'both', '--json'], io)).toBe(1);
    const result = JSON.parse(stdout.join('')) as { ok: boolean; parity: unknown[]; tests: Array<{ name: string; target: string; ok: boolean; stderr: string }> };
    expect(result.ok).toBe(false);
    expect(result.parity).toEqual([]);
    expect(result.tests.map(({ name, target, ok }) => [name, target, ok])).toEqual([
      ['test_good', 'js', true], ['test_bad', 'js', false],
      ['test_good', 'native', true], ['test_bad', 'native', false],
    ]);
    expect(result.tests[1]?.stderr).toContain('numbers are not equal');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
