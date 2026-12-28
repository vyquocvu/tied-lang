import { readdirSync, readFileSync } from 'node:fs';
import vm from 'node:vm';
import { describe, expect, it } from 'vitest';
import { compileBundle } from '../src/index.js';
import { runProgram } from './helpers.js';

// Conformance: every single-file example must compile without errors and run
// to completion. Multi-file programs are covered by tests/modules.test.ts.
describe('conformance: examples', () => {
  const files = readdirSync('examples').filter((f) => f.endsWith('.tied') && f !== 'modules.tied');
  for (const file of files) {
    it(`${file} compiles and runs`, () => {
      const src = readFileSync(`examples/${file}`, 'utf8');
      if (src.includes('import ')) {
        const res = compileBundle(file, { [file]: src });
        expect(res.diagnostics.filter((d) => d.severity === 'error')).toEqual([]);
        expect(res.code).not.toBeNull();
        const output: unknown[] = [];
        vm.runInNewContext(res.code!, {
          console: { log: (...args: unknown[]) => output.push(args.length === 1 ? args[0] : args) },
        });
        expect(output.length).toBeGreaterThan(0);
      } else {
        const { output } = runProgram(src);
        expect(Array.isArray(output)).toBe(true);
      }
    });
  }
});
