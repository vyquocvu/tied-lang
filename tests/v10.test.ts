import { describe, expect, it } from 'vitest';
import { compile } from '../src/index.js';

describe('v1.0 robustness and fuzzing', () => {
  it('never crashes on malformed or adversarial inputs', () => {
    const inputs = [
      '',
      '   \n\t  ',
      '/* unclosed comment',
      '"unclosed string',
      'function main(: void {}',
      'type A = { x: A }; function main(): void {}',
      'enum E { A( } function main(): void {}',
      'const x = 1 == 2;',
      '('.repeat(200) + ')'.repeat(200),
      'match (1) { => }',
      'import { } from "";',
      '\uD800\uDFFF',
      '1_2_3__4',
    ];
    for (const input of inputs) {
      const res = compile(input, { fileName: 'fuzz.tied' });
      expect(res).toBeDefined();
      expect(Array.isArray(res.diagnostics)).toBe(true);
    }
  });
});
