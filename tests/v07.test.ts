import { describe, expect, it } from 'vitest';
import { runProgram } from './helpers.js';

describe('v0.7 aliasing and value semantics', () => {
  it('isolates object mutations across bindings', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      function main(): void {
        let a: Point = { x: 1, y: 2 };
        let b: Point = a;
        b.x = 99;
        console.log(a.x);
        console.log(b.x);
      }
    `);
    expect(output).toEqual([1, 99]);
  });

  it('isolates array mutations across bindings', () => {
    const { output } = runProgram(`
      function main(): void {
        let xs: number[] = [10, 20, 30];
        let ys: number[] = xs;
        ys[1] = 77;
        console.log(xs[1]);
        console.log(ys[1]);
      }
    `);
    expect(output).toEqual([20, 77]);
  });

  it('copies on plain assignment, nested literals, returns, and object fields', () => {
    const { output } = runProgram(`
      type P = { x: number };
      function id(p: P): P { return p; }
      function main(): void {
        let a: P = { x: 1 };
        let b: P = { x: 0 };
        b = a;
        b.x = 99;
        console.log(a.x);
        let xs = [1, 2];
        const grid = [xs];
        xs[0] = 5;
        console.log(grid[0][0]);
        let c = id(a);
        c.x = 7;
        console.log(a.x);
        const w = { inner: a };
        a.x = 3;
        console.log(w.inner.x);
      }
    `);
    expect(output).toEqual([1, 1, 1, 1]);
  });

  it('copies aggregates assigned into elements and fields', () => {
    const { output } = runProgram(`
      type P = { x: number };
      function main(): void {
        let a: P = { x: 1 };
        let ps: P[] = [{ x: 0 }];
        ps[0] = a;
        a.x = 42;
        console.log(ps[0].x);
      }
    `);
    expect(output).toEqual([1]);
  });
});
