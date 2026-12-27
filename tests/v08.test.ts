import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { describe, expect, it } from 'vitest';
import { formatTiedSource } from '../src/fmt.js';
import { runCli } from '../src/cli.js';

describe('v0.8 tooling: formatter', () => {
  it('is idempotent on all example files', () => {
    const dir = new URL('../examples', import.meta.url).pathname;
    const files = readdirSync(dir).filter((f) => f.endsWith('.tied'));
    expect(files.length).toBeGreaterThan(0);
    for (const file of files) {
      const source = readFileSync(join(dir, file), 'utf8');
      const once = formatTiedSource(source);
      const twice = formatTiedSource(once);
      expect(twice).toBe(once);
    }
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
});
