import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';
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

  it('survives seeded random token soup and mutated programs', () => {
    let seed = 0x1234abcd;
    const rnd = (n: number): number => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;
      return seed % n;
    };
    const atoms = [
      'function', 'type', 'enum', 'match', 'let', 'const', 'return', 'if', 'else',
      'while', 'for', 'of', 'import', 'export', 'from', 'as', 'readonly', 'main',
      'x', 'Foo', '1', '2.5', '"s"', 'true', '=>', '=', '==', '+', '-', '*', '/',
      '{', '}', '(', ')', '[', ']', ',', ';', ':', '.', '<', '>', '|', '_', '?', '!',
    ];
    for (let i = 0; i < 400; i++) {
      const len = 1 + rnd(40);
      const parts: string[] = [];
      for (let j = 0; j < len; j++) parts.push(atoms[rnd(atoms.length)]!);
      const res = compile(parts.join(' '), { fileName: 'fuzz.tied' });
      expect(Array.isArray(res.diagnostics)).toBe(true);
    }
    const base = readFileSync('examples/closures.tied', 'utf8');
    for (let i = 0; i < 200; i++) {
      const cut = rnd(base.length);
      const mutated = rnd(2) === 0 ? base.slice(0, cut) : base.slice(0, cut) + base.slice(cut + 1 + rnd(5));
      const res = compile(mutated, { fileName: 'fuzz.tied' });
      expect(Array.isArray(res.diagnostics)).toBe(true);
    }
  });
});
