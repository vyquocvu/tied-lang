import { spawnSync } from 'node:child_process';
import { existsSync } from 'node:fs';
import { resolve } from 'node:path';
import { describe, expect, it } from 'vitest';

const TIEDC_BIN = resolve(
  import.meta.dirname,
  '..',
  'crates',
  'tiedc',
  'target',
  'release',
  'tiedc',
);

const EXAMPLES_DIR = resolve(import.meta.dirname, '..', 'examples');

const DUAL_TARGET_EXAMPLES = [
  'hello.tied',
  'fizzbuzz.tied',
  'shapes.tied',
  'option.tied',
  'result.tied',
  'functions.tied',
  'closures.tied',
  'modeling.tied',
  '01_basics.tied',
  '02_control_and_loops.tied',
  '03_structs_and_value_semantics.tied',
  '04_enums_match_and_closures.tied',
  '05_task_pipeline.tied',
];

describe('dual-target example conformance (JS vs Native)', () => {
  it.each(DUAL_TARGET_EXAMPLES)(
    '%s produces identical stdout on --target js and --target native',
    (name) => {
      expect(existsSync(TIEDC_BIN)).toBe(true);
      const file = resolve(EXAMPLES_DIR, name);

      const jsRun = spawnSync(TIEDC_BIN, ['run', file, '--target', 'js'], {
        encoding: 'utf8',
      });
      expect(jsRun.stderr).toBe('');
      expect(jsRun.status).toBe(0);

      const nativeRun = spawnSync(
        TIEDC_BIN,
        ['run', file, '--target', 'native'],
        {
          encoding: 'utf8',
        },
      );
      expect(nativeRun.stderr).toBe('');
      expect(nativeRun.status).toBe(0);

      expect(nativeRun.stdout).toBe(jsRun.stdout);
    },
  );
});
