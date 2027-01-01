import { resolve } from 'node:path';
import { runCli, type CliIO } from './cli.js';

export interface TiedTestResult {
  readonly name: string;
  readonly target: 'js' | 'native';
  readonly ok: boolean;
  readonly durationMs: number;
  readonly stdout: string;
  readonly stderr: string;
}

export function defineTiedTests(
  filePath: string,
  register: (name: string, run: () => void) => void,
  target: 'js' | 'native' | 'both' = 'both',
): void {
  const stdout: string[] = [];
  const stderr: string[] = [];
  const io: CliIO = {
    stdout: (text) => stdout.push(text),
    stderr: (text) => stderr.push(text),
    cwd: process.cwd(),
    env: process.env,
    color: false,
  };
  runCli(['test', resolve(filePath), '--target', target, '--json'], io);
  let results: readonly TiedTestResult[];
  let parity: readonly { name: string; js: string; native: string }[];
  try {
    const report = JSON.parse(stdout.join('')) as {
      tests: TiedTestResult[];
      parity: { name: string; js: string; native: string }[];
    };
    results = report.tests;
    parity = report.parity;
    if (!Array.isArray(results)) throw new Error('missing tests');
    if (!Array.isArray(parity)) throw new Error('missing parity results');
  } catch {
    register(`Tied setup: ${filePath}`, () => { throw new Error(stderr.join('') || stdout.join('') || 'Tied test setup failed'); });
    return;
  }
  for (const result of results) {
    register(`${result.target} ${result.name}`, () => {
      if (!result.ok) throw new Error(result.stderr || result.stdout || `${result.name} failed`);
    });
  }
  for (const difference of parity) {
    register(`parity ${difference.name}`, () => {
      throw new Error(`JS ${difference.js}\nNative ${difference.native}`);
    });
  }
}
