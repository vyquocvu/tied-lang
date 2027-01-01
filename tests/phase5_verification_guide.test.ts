import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';
import { checkIntProperty } from '../src/property.js';

const TIEDC_BIN = resolve(
  process.cwd(),
  'crates/tiedc/target/release',
  process.platform === 'win32' ? 'tiedc.exe' : 'tiedc',
);

describe('Phase 5: Shrinking property-based testing (--replay) & offline `tiedc guide`', () => {
  it('shrinks a failing pagination property to minimal counterexample 1 and replays deterministically', () => {
    const pageCount = (rows: number): number => Math.trunc(rows / 25);
    const res = checkIntProperty(
      'all rows fit on pages',
      0,
      1000,
      (rows) => pageCount(rows) * 25 >= rows,
      { seed: 0, runs: 200 },
    );

    expect(res.ok).toBe(false);
    expect(res.shrunkFailure).toBe(1);
    expect(res.replayToken).toBeDefined();

    const replayed = checkIntProperty(
      'all rows fit on pages',
      0,
      1000,
      (rows) => pageCount(rows) * 25 >= rows,
      { replay: res.replayToken! },
    );
    expect(replayed.ok).toBe(false);
    expect(replayed.shrunkFailure).toBe(1);
  });

  it('passes valid properties deterministically', () => {
    const ceilPageCount = (rows: number): number => Math.ceil(rows / 25);
    const res = checkIntProperty(
      'ceil pages fit all rows',
      0,
      1000,
      (rows) => ceilPageCount(rows) * 25 >= rows,
      { seed: 42, runs: 200 },
    );
    expect(res.ok).toBe(true);
    expect(res.runs).toBe(200);
  });

  it('serves offline documentation via `tiedc guide <topic>`', () => {
    expect(existsSync(TIEDC_BIN)).toBe(true);
    for (const [topic, expected] of [
      ['overview', 'TiedScript Offline Guide'],
      ['ownership', 'E0250'],
      ['effects', 'E0260'],
      ['refinements', 'E0270'],
      ['numerics', 'E0243'],
    ] as const) {
      const out = spawnSync(TIEDC_BIN, ['guide', topic], { encoding: 'utf8' });
      expect(out.status).toBe(0);
      expect(out.stdout).toContain(expected);
    }
  });
});
