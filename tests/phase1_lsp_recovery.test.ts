import { describe, expect, it } from 'vitest';
import { LspSession } from '../src/lsp.js';

describe('Phase 1: Type-aware LSP and error-recovering parser', () => {
  it('hovers local variables with their checked types', () => {
    const src = [
      'type User = { readonly id: number, name: string };',
      'function main(): void {',
      '  const user: User = { id: 1, name: "An" };',
      '  const total = user.id + 41;',
      '  console.log(total);',
      '}',
    ].join('\n');

    const lsp = new LspSession();
    const diags = lsp.open('file:///main.tied', src);
    expect(diags).toEqual([]);

    // Hover on `user` declaration (line 2, col 9)
    const hoverUser = lsp.hover('file:///main.tied', { line: 2, character: 9 });
    expect(hoverUser?.contents.value).toContain('user: User');

    // Hover on `total` usage inside console.log(total) (line 4, col 15)
    const hoverTotal = lsp.hover('file:///main.tied', { line: 4, character: 15 });
    expect(hoverTotal?.contents.value).toContain('total: number');
  });

  it('provides dot-completion for object fields and enum variants', () => {
    const src = [
      'enum Priority { Low, Medium, High }',
      'type Task = { readonly id: number, title: string, assignee?: string };',
      'function main(): void {',
      '  const task: Task = { id: 1, title: "Ship" };',
      '  const p = Priority.High;',
      '  console.log(task.title);',
      '  console.log(p);',
      '}',
    ].join('\n');

    const lsp = new LspSession();
    lsp.open('file:///dots.tied', src);

    // After `Priority.` on line 4
    const enumItems = lsp.completion('file:///dots.tied', { line: 4, character: 21 });
    expect(enumItems.map((i) => i.label)).toEqual(['Low', 'Medium', 'High']);

    // After `task.` on line 5
    const fieldItems = lsp.completion('file:///dots.tied', { line: 5, character: 19 });
    expect(fieldItems.map((i) => i.label)).toEqual(['id', 'title', 'assignee']);
    expect(fieldItems[0]?.detail).toContain('readonly id: number');
    expect(fieldItems[2]?.detail).toContain('assignee?: string');
  });

  it('keeps references and rename scope-aware without touching object fields or other functions', () => {
    const src = [
      'type Box = { x: number };',
      'function f1(): number {',
      '  const x = 10;',
      '  const b: Box = { x: 20 };',
      '  return x + b.x;',
      '}',
      'function f2(): number {',
      '  const x = 99;',
      '  return x;',
      '}',
      'function main(): void { console.log(f1() + f2()); }',
    ].join('\n');

    const lsp = new LspSession();
    lsp.open('file:///scope.tied', src);

    // Rename `x` in f1 (line 2, col 8)
    const refs = lsp.references('file:///scope.tied', { line: 2, character: 8 });
    const lines = refs.map((r) => r.range.start.line);
    // Must include line 2 (`const x = 10`) and line 4 (`return x`), NOT line 4 `b.x`, NOT line 7/8 in f2
    expect(lines).toContain(2);
    expect(lines).toContain(4);
    expect(lines).not.toContain(7);
    expect(lines).not.toContain(8);
    // Specifically on line 4, only the first `x` (col 9), not `b.x` (col 15)
    const line4Cols = refs.filter((r) => r.range.start.line === 4).map((r) => r.range.start.character);
    expect(line4Cols).toEqual([9]);
  });

  it('recovers from a top-level syntax error and still checks later declarations', () => {
    const src = [
      'function broken(a: number { return a; }',
      'function valid(): number {',
      '  return "wrong_type";',
      '}',
      'function main(): void { console.log(valid()); }',
    ].join('\n');

    const lsp = new LspSession();
    const diags = lsp.open('file:///recover.tied', src);
    const codes = diags.map((d) => d.code);
    // Reports BOTH the syntax error E0100 in `broken` AND the type error E0201 in `valid`
    expect(codes).toContain('E0100');
    expect(codes).toContain('E0201');
  });
});
