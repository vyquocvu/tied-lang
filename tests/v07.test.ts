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
});
