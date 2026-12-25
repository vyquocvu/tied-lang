import { describe, expect, it } from 'vitest';
import {
  SourceFile,
  formatDiagnostic,
  makeError,
  sortDiagnostics,
} from '../src/diagnostics.js';

describe('diagnostics', () => {
  it('computes line and column positions from offsets', () => {
    const source = new SourceFile('sample.tied', 'abc\ndef\r\nghi');
    expect(source.positionAt(0)).toEqual({ offset: 0, line: 1, column: 1 });
    expect(source.positionAt(4)).toEqual({ offset: 4, line: 2, column: 1 });
    expect(source.positionAt(7)).toEqual({ offset: 7, line: 2, column: 4 });
    expect(source.positionAt(9)).toEqual({ offset: 9, line: 3, column: 1 });
    expect(source.positionAt(999)).toEqual({ offset: 12, line: 3, column: 4 });
    expect(source.lineLocation(1).lineText).toBe('abc');
    expect(source.lineLocation(2).lineText).toBe('def');
    expect(source.lineLocation(3).lineText).toBe('ghi');
    expect(source.lineLocation(99).lineText).toBe('ghi');
  });

  it('formats an error with source context, span underline, and notes', () => {
    const text = 'function main(): void {\n  const x: number = "hi";\n}\n';
    const source = new SourceFile('example.tied', text);
    const start = text.indexOf('"hi"');
    const diagnostic = makeError('E0201', 'expected `number`, found `string`', { start, end: start + 4 }, [
      'use a number instead',
    ]);

    const formatted = formatDiagnostic(diagnostic, source);
    const lines = formatted.split('\n');
    expect(lines[0]).toBe('error[E0201]: expected `number`, found `string`');
    expect(lines[1]).toBe('  --> example.tied:2:21');
    expect(lines[2]).toBe('  |');
    expect(lines[3]).toBe('2 |   const x: number = "hi";');
    expect(lines[4]).toBe(`  | ${' '.repeat(20)}^^^^`);
    expect(lines[5]).toBe('  |');
    expect(lines[6]).toBe('  = note: use a number instead');
  });

  it('formats warnings appropriately', () => {
    const text = 'function main(): void {\n  let x = 1;\n  console.log(x);\n}\n';
    const source = new SourceFile('warn.tied', text);
    const start = text.indexOf('x = 1');
    const diagnostic = {
      code: 'W0302',
      severity: 'warning' as const,
      message: 'variable `x` is declared with `let` but never reassigned',
      span: { start, end: start + 1 },
    };
    const formatted = formatDiagnostic(diagnostic, source);
    expect(formatted.split('\n')[0]).toBe(
      'warning[W0302]: variable `x` is declared with `let` but never reassigned',
    );
    expect(formatted).toContain('--> warn.tied:2:7');
    expect(formatted).toContain('^');
  });

  it('adds ANSI colors when requested and produces the same text without them', () => {
    const text = 'function main(): void {\n  const x: number = "hi";\n}\n';
    const source = new SourceFile('example.tied', text);
    const start = text.indexOf('"hi"');
    const diagnostic = makeError('E0201', 'expected `number`, found `string`', {
      start,
      end: start + 4,
    });

    const plain = formatDiagnostic(diagnostic, source, false);
    const colored = formatDiagnostic(diagnostic, source, true);
    expect(plain).not.toContain('\u001b[');
    expect(colored).toContain('\u001b[31m');
    expect(colored).toContain('\u001b[0m');
    // eslint-disable-next-line no-control-regex
    expect(colored.replace(/\u001b\[[0-9;]*m/g, '')).toBe(plain);
  });

  it('clamps multi-line spans to the first line', () => {
    const text = 'match value {\n  A => 1,\n  B => 2,\n}\n';
    const source = new SourceFile('match.tied', text);
    const diagnostic = makeError('E0212', 'non-exhaustive match', {
      start: 0,
      end: text.length,
    });
    const lines = formatDiagnostic(diagnostic, source).split('\n');
    expect(lines[3]).toBe('1 | match value {');
    const underline = lines[4] ?? '';
    expect(underline).toBe(`  | ${'^'.repeat('match value {'.length)}`);
  });

  it('handles zero-width spans and empty sources', () => {
    const empty = new SourceFile('<input>', '');
    const diagnostic = makeError('E0217', 'program must define `function main()`', { start: 0, end: 0 });
    const formatted = formatDiagnostic(diagnostic, empty);
    expect(formatted).toContain('--> <input>:1:1');
    expect(formatted).toContain('1 | ');
    expect(formatted).toContain('^');

    const trailing = new SourceFile('x.tied', 'function main(): void {}');
    const endDiagnostic = makeError('E0001', 'unexpected end', { start: 24, end: 24 });
    expect(formatDiagnostic(endDiagnostic, trailing)).toContain('--> x.tied:1:25');
  });

  it('sorts diagnostics by source position, errors before warnings at the same spot', () => {
    const sorted = sortDiagnostics([
      makeError('E0003', 'third', { start: 10, end: 12 }),
      { code: 'W0301', severity: 'warning', message: 'warning first', span: { start: 2, end: 3 } },
      makeError('E0002', 'second', { start: 2, end: 4 }),
      makeError('E0001', 'first', { start: 0, end: 1 }),
    ]);
    expect(sorted.map((diagnostic) => diagnostic.message)).toEqual([
      'first',
      'second',
      'warning first',
      'third',
    ]);
  });
});
