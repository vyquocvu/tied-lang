import { describe, expect, it } from 'vitest';
import { lex, type Token } from '../src/lexer.js';

function tokensOf(source: string): Token[] {
  const result = lex(source);
  expect(result.diagnostics).toEqual([]);
  return result.tokens;
}

describe('lexer', () => {
  it('lexes JavaScript-style keywords and operators', () => {
    const source =
      'function let const return if else while for break continue match type enum true false foo _bar\n' +
      '=> ++ -- === !== == != <= >= && || += -= *= /= %= = < > + - * / % ! ? ( ) { } [ ] , ; : .';
    const tokens = tokensOf(source);
    expect(tokens.map((token) => token.kind)).toEqual([
      'function',
      'let',
      'const',
      'return',
      'if',
      'else',
      'while',
      'for',
      'break',
      'continue',
      'match',
      'type',
      'enum',
      'true',
      'false',
      'identifier',
      'identifier',
      '=>',
      '++',
      '--',
      '===',
      '!==',
      '==',
      '!=',
      '<=',
      '>=',
      '&&',
      '||',
      '+=',
      '-=',
      '*=',
      '/=',
      '%=',
      '=',
      '<',
      '>',
      '+',
      '-',
      '*',
      '/',
      '%',
      '!',
      '?',
      '(',
      ')',
      '{',
      '}',
      '[',
      ']',
      ',',
      ';',
      ':',
      '.',
      'eof',
    ]);
  });

  it('prefers the longest equality and update operators', () => {
    expect(tokensOf('a === b !== c == d != e').map((token) => token.kind)).toEqual([
      'identifier',
      '===',
      'identifier',
      '!==',
      'identifier',
      '==',
      'identifier',
      '!=',
      'identifier',
      'eof',
    ]);
    expect(tokensOf('i++ ++j k-- --l').map((token) => token.kind)).toEqual([
      'identifier',
      '++',
      '++',
      'identifier',
      'identifier',
      '--',
      '--',
      'identifier',
      'eof',
    ]);
  });

  it('records token spans and literal values', () => {
    const tokens = tokensOf('  foo "hi" 42');
    expect(tokens[0]).toMatchObject({
      kind: 'identifier',
      text: 'foo',
      start: 2,
      end: 5,
      value: null,
    });
    expect(tokens[1]).toMatchObject({
      kind: 'string',
      text: '"hi"',
      start: 6,
      end: 10,
      value: 'hi',
    });
    expect(tokens[2]).toMatchObject({
      kind: 'number',
      text: '42',
      start: 11,
      end: 13,
      value: 42,
    });
    expect(tokens[3]).toMatchObject({ kind: 'eof', start: 13, end: 13, value: null });
  });

  it('keeps Rust-only tokens as separate punctuation instead of range or path operators', () => {
    expect(tokensOf('1.foo').map((token) => [token.kind, token.text])).toEqual([
      ['number', '1'],
      ['.', '.'],
      ['identifier', 'foo'],
      ['eof', ''],
    ]);
    expect(tokensOf('a :: b').map((token) => token.kind)).toEqual([
      'identifier',
      ':',
      ':',
      'identifier',
      'eof',
    ]);
    expect(tokensOf('a -> b').map((token) => token.kind)).toEqual([
      'identifier',
      '-',
      '>',
      'identifier',
      'eof',
    ]);
  });

  it('lexes decimal, fractional, exponent, and base-prefixed numbers', () => {
    const cases: readonly [string, number][] = [
      ['0', 0],
      ['42', 42],
      ['1_000_000', 1_000_000],
      ['3.14', 3.14],
      ['1e3', 1000],
      ['1.5e-2', 0.015],
      ['2E+4', 20_000],
      ['0xff', 255],
      ['0x10_FF', 0x10ff],
      ['0b1010_0011', 0b1010_0011],
      ['0B11', 3],
      ['0o17', 15],
      ['0O7_7', 63],
    ];
    for (const [source, expected] of cases) {
      const tokens = tokensOf(source);
      expect(tokens).toHaveLength(2);
      expect(tokens[0]).toMatchObject({ kind: 'number', text: source, value: expected });
    }
  });

  it.each([
    ['01', 'leading zero'],
    ['00', 'leading zero'],
    ['1__0', 'adjacent underscores'],
    ['1_', 'trailing underscore'],
    ['0x', 'missing hex digits'],
    ['0xG', 'invalid hex digits'],
    ['0b102', 'invalid binary digits'],
    ['0o8', 'invalid octal digits'],
    ['1e', 'missing exponent digits'],
    ['1e+', 'missing exponent digits after sign'],
    ['1e_2', 'underscore at the start of exponent'],
    ['1abc', 'identifier suffix'],
    ['0x1G', 'invalid trailing hex character'],
    ['1e999', 'overflow'],
    ['123_', 'trailing underscore'],
  ])('reports invalid number literal %s (%s)', (source) => {
    const result = lex(source);
    expect(result.diagnostics).toHaveLength(1);
    expect(result.diagnostics[0]).toMatchObject({ code: 'E0005', severity: 'error' });
    expect(result.diagnostics[0]?.message).toMatch(/literal/);
  });

  it('decodes string escapes', () => {
    const source = String.raw`"a\nb\tc\r\"\\\0\u{41}\u{1F600}"`;
    const tokens = tokensOf(source);
    expect(tokens[0]?.kind).toBe('string');
    expect(tokens[0]?.value).toBe('a\nb\tc\r"\\\0A😀');
  });

  it('preserves lone UTF-16 surrogates from unicode escapes', () => {
    const result = lex(String.raw`"\u{D800}\u{DFFF}"`);
    expect(result.diagnostics).toEqual([]);
    expect(result.tokens[0]?.value).toBe(
      String.fromCharCode(0xd800) + String.fromCharCode(0xdfff),
    );
  });

  it('reports unterminated strings and invalid escapes', () => {
    const eofString = lex('"unterminated');
    expect(eofString.diagnostics[0]).toMatchObject({ code: 'E0002', severity: 'error' });

    const newlineString = lex('"line\nbreak"');
    expect(newlineString.diagnostics.some((diagnostic) => diagnostic.code === 'E0002')).toBe(true);

    for (const bad of [
      String.raw`"\q"`,
      String.raw`"\u{}"`,
      String.raw`"\u1234"`,
      String.raw`"\u{110000}"`,
      String.raw`"\u{1234567}"`,
    ]) {
      const result = lex(bad);
      expect(result.diagnostics.some((diagnostic) => diagnostic.code === 'E0003')).toBe(true);
    }
  });

  it('skips line comments and nested block comments', () => {
    const result = lex('1 // line comment\n 2 /* outer /* inner */ still outer */ 3');
    expect(result.diagnostics).toEqual([]);
    expect(result.tokens.map((token) => token.kind)).toEqual([
      'number',
      'number',
      'number',
      'eof',
    ]);
  });

  it('reports unterminated block comments', () => {
    const result = lex('1 /* open /* closed */ still open');
    expect(result.diagnostics).toHaveLength(1);
    expect(result.diagnostics[0]).toMatchObject({ code: 'E0004', severity: 'error' });
  });

  it('reports invalid characters with helpful diagnostics', () => {
    const at = lex('@');
    expect(at.diagnostics[0]).toMatchObject({ code: 'E0001', severity: 'error' });
    expect(at.diagnostics[0]?.message).toContain('@');

    const and = lex('&');
    expect(and.diagnostics[0]?.notes?.[0]).toContain('&&');

    const or = lex('|');
    expect(or.diagnostics[0]?.notes?.[0]).toContain('||');
  });

  it('collects multiple lexical errors in one pass', () => {
    const result = lex('@ # 01 "unterminated');
    expect(result.diagnostics.map((diagnostic) => diagnostic.code)).toEqual([
      'E0001',
      'E0001',
      'E0005',
      'E0002',
    ]);
    expect(result.tokens.at(-1)?.kind).toBe('eof');
  });
});
