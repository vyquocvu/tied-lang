import { describe, expect, it } from 'vitest';
import { compile } from '../src/compiler.js';

describe('Phase 0 soundness: readonly field enforcement (E0242)', () => {
  it('rejects assigning a readonly object type to a mutable object type with E0242', () => {
    const source = `
type Frozen = { readonly id: number, name: string };
type Mutable = { id: number, name: string };

function main(): void {
  const f: Frozen = { id: 1, name: "a" };
  let m: Mutable = f;
  m.id = 2;
  console.log(m.id);
}
`;
    const res = compile(source, { fileName: 'readonly_assign.tied' });
    const codes = res.diagnostics.map((d) => d.code);
    expect(codes).toContain('E0242');
    expect(res.diagnostics[0]?.message).toContain('readonly field `id` cannot become mutable');
  });

  it('rejects passing a readonly object into a function expecting a mutable field', () => {
    const source = `
type Frozen = { readonly id: number };
type Mutable = { id: number };

function mutate(x: Mutable): number {
  let y: Mutable = x;
  y.id = 99;
  return y.id;
}

function main(): void {
  const f: Frozen = { id: 1 };
  console.log(mutate(f));
}
`;
    const res = compile(source, { fileName: 'readonly_arg.tied' });
    expect(res.diagnostics.map((d) => d.code)).toContain('E0242');
  });

  it('rejects nested readonly-to-mutable assignment and reports nested field path', () => {
    const source = `
type InnerFrozen = { readonly code: number };
type InnerMut = { code: number };
type OuterFrozen = { inner: InnerFrozen };
type OuterMut = { inner: InnerMut };

function main(): void {
  const a: OuterFrozen = { inner: { code: 7 } };
  const b: OuterMut = a;
  console.log(b.inner.code);
}
`;
    const res = compile(source, { fileName: 'readonly_nested.tied' });
    expect(res.diagnostics.map((d) => d.code)).toContain('E0242');
    expect(res.diagnostics[0]?.message).toContain('inner.code');
  });

  it('rejects array of readonly objects assigned to array of mutable objects', () => {
    const source = `
type Frozen = { readonly id: number };
type Mutable = { id: number };

function main(): void {
  const xs: Frozen[] = [{ id: 1 }];
  const ys: Mutable[] = xs;
  console.log(ys.length);
}
`;
    const res = compile(source, { fileName: 'readonly_array.tied' });
    expect(res.diagnostics.map((d) => d.code)).toContain('E0242');
    expect(res.diagnostics[0]?.message).toContain('[].id');
  });

  it('allows assigning mutable object or literal into readonly target and readonly into readonly', () => {
    const source = `
type Frozen = { readonly id: number, name: string };
type Mutable = { id: number, name: string };

function readId(x: Frozen): number {
  return x.id;
}

function main(): void {
  let m: Mutable = { id: 1, name: "ok" };
  m.id = 2;
  const f1: Frozen = m;
  const f2: Frozen = f1;
  const f3: Frozen = { id: 3, name: "lit" };
  console.log(readId(m) + readId(f2) + readId(f3));
}
`;
    const res = compile(source, { fileName: 'readonly_valid.tied' });
    expect(res.diagnostics).toEqual([]);
  });

  it('rejects ternary branches that mix readonly and mutable object types', () => {
    const source = `
type Frozen = { readonly id: number };
type Mutable = { id: number };

function pick(flag: boolean, f: Frozen, m: Mutable): void {
  const x = flag ? f : m;
  console.log(x.id);
}

function main(): void {
  pick(true, { id: 1 }, { id: 2 });
}
`;
    const res = compile(source, { fileName: 'readonly_ternary.tied' });
    expect(res.diagnostics.length).toBeGreaterThan(0);
  });
});
