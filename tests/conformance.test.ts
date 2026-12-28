import { readdirSync, readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { runProgram } from './helpers.js';

// Conformance: every single-file example must compile without errors and run
// to completion. Multi-file programs are covered by tests/modules.test.ts.
describe('conformance: examples', () => {
  const files = readdirSync('examples').filter((f) => f.endsWith('.tied') && f !== 'modules.tied');
  for (const file of files) {
    it(`${file} compiles and runs`, () => {
      const { output } = runProgram(readFileSync(`examples/${file}`, 'utf8'));
      expect(Array.isArray(output)).toBe(true);
    });
  }
});
