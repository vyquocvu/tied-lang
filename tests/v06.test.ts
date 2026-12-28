import { describe, expect, it } from 'vitest';
import { compileErrorCodes, runProgram } from './helpers.js';

describe('v0.6 data modeling and richer matching', () => {
  it('enforces readonly fields on type aliases', () => {
    const codes = compileErrorCodes(`
      type Config = { readonly port: number, host: string };
      function main(): void {
        let cfg: Config = { port: 8080, host: "localhost" };
        cfg.host = "0.0.0.0";
        cfg.port = 9090;
        console.log(cfg.port);
      }
    `);
    expect(codes).toEqual(['E0203']);
  });

  it('supports exhaustive boolean match and literal number/string match', () => {
    const { output } = runProgram(`
      function describeBool(b: boolean): string {
        return match (b) {
          true => "yes",
          false => "no",
        };
      }

      function describeNum(n: number): string {
        return match (n) {
          0 => "zero",
          1 => "one",
          _ => "many",
        };
      }

      function describeStr(s: string): number {
        return match (s) {
          "a" => 1,
          "b" => 2,
          _ => 0,
        };
      }

      function main(): void {
        console.log(describeBool(true));
        console.log(describeBool(false));
        console.log(describeNum(0));
        console.log(describeNum(42));
        console.log(describeStr("b"));
        console.log(describeStr("z"));
      }
    `);
    expect(output).toEqual(['yes', 'no', 'zero', 'many', 2, 0]);
  });

  it('rejects non-exhaustive boolean and number match', () => {
    const boolCodes = compileErrorCodes(`
      function main(): void {
        const s: string = match (true) {
          true => "yes",
        };
        console.log(s);
      }
    `);
    expect(boolCodes).toEqual(['E0212']);

    const numCodes = compileErrorCodes(`
      function main(): void {
        const s: string = match (1) {
          1 => "one",
        };
        console.log(s);
      }
    `);
    expect(numCodes).toEqual(['E0212']);
  });

  it('supports optional fields with has() narrowing and object match', () => {
    const { output } = runProgram(`
      type User = { readonly name: string, nick?: string };
      function display(u: User): string {
        if (has(u.nick)) {
          return u.nick;
        }
        return u.name;
      }
      function displayMatch(u: User): string {
        return match (u) {
          { nick } => nick,
          _ => u.name,
        };
      }
      function main(): void {
        const a: User = { name: "Alice" };
        const b: User = { name: "Bob", nick: "Bobby" };
        console.log(display(a));
        console.log(display(b));
        console.log(displayMatch(a));
        console.log(displayMatch(b));
      }
    `);
    expect(output).toEqual(['Alice', 'Bobby', 'Alice', 'Bobby']);

    const errCodes = compileErrorCodes(`
      type User = { name: string, nick?: string };
      function main(): void {
        const u: User = { name: "Alice" };
        console.log(u.nick);
      }
    `);
    expect(errCodes).toEqual(['E0237']);
  });

  it('supports object and array destructuring in bindings, params, and for-of', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      type Node = { label: string, pos: number[] };

      function addPoint({ x, y }: Point): number {
        return x + y;
      }

      function main(): void {
        const p: Point = { x: 3, y: 4 };
        const { x: px, y: py } = p;
        console.log(px + py);

        const pair = [10, 20];
        const [a, b] = pair;
        console.log(a + b);

        const node: Node = { label: "origin", pos: [1, 2] };
        const { label, pos: [nx, ny] } = node;
        console.log(label);
        console.log(nx + ny);

        const sumFn = ([u, v]: number[]): number => u * v;
        console.log(sumFn([5, 6]));
        console.log(addPoint(p));

        const items: Point[] = [{ x: 1, y: 2 }, { x: 3, y: 4 }];
        let total = 0;
        for (const { x, y } of items) {
          total += x + y;
        }
        console.log(total);
      }
    `);
    expect(output).toEqual([7, 30, 'origin', 3, 30, 7, 10]);
  });

  it('supports match guards (when) and nested patterns', () => {
    const { output } = runProgram(`
      enum Box<T> { Full(T), Empty }
      type Pair = { a: number, b: number };

      function classify(n: number): string {
        return match (n) {
          x when x < 0 => "neg",
          0 => "zero",
          x when x > 10 => "big",
          _ => "small",
        };
      }

      function unpack(b: Box<Box<number>>): number {
        return match (b) {
          Box.Full(Box.Full(0)) => 999,
          Box.Full(Box.Full(v)) when v > 0 => v,
          Box.Full(Box.Full(_)) => -1,
          Box.Full(Box.Empty) => 0,
          _ => -2,
        };
      }

      function sumPair(p: Pair): number {
        return match (p) {
          { a: 0, b } => b,
          { a, b } => a + b,
        };
      }

      function matchArr(xs: number[]): number {
        return match (xs) {
          [] => 0,
          [x] => x,
          [x, y] => x + y,
          _ => -1,
        };
      }

      function main(): void {
        console.log(classify(-5));
        console.log(classify(0));
        console.log(classify(42));
        console.log(classify(3));
        console.log(unpack(Box.Full(Box.Full(0))));
        console.log(unpack(Box.Full(Box.Full(7))));
        console.log(unpack(Box.Full(Box.Empty)));
        console.log(sumPair({ a: 0, b: 5 }));
        console.log(sumPair({ a: 2, b: 5 }));
        console.log(matchArr([]));
        console.log(matchArr([9]));
        console.log(matchArr([4, 5]));
        console.log(matchArr([1, 2, 3]));
      }
    `);
    expect(output).toEqual(['neg', 'zero', 'big', 'small', 999, 7, 0, 5, 7, 0, 9, 9, -1]);

    const guardedNonExhaustive = compileErrorCodes(`
      function f(b: boolean): number {
        return match (b) {
          true when false => 1,
          false => 0,
        };
      }
      function main(): void { console.log(f(true)); }
    `);
    expect(guardedNonExhaustive).toEqual(['E0212']);
  });

  it('supports strictly typed template literals', () => {
    const { output } = runProgram(`
      function main(): void {
        const name = "Tied";
        const ver = 1;
        const ok = true;
        console.log(\`hello \${name} v\${ver}: \${ok}!\`);
        console.log(\`plain\`);
        console.log(\`escaped \\\${x} and \\\`tick\\\`\`);
      }
    `);
    expect(output).toEqual(['hello Tied v1: true!', 'plain', 'escaped ${x} and `tick`']);

    const badInterp = compileErrorCodes(`
      function main(): void {
        const obj = { x: 1 };
        console.log(\`bad: \${obj}\`);
      }
    `);
    expect(badInterp).toEqual(['E0201']);
  });
});

