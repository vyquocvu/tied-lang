import vm from 'node:vm';
import { describe, expect, it } from 'vitest';
import { compileOk, runProgram } from './helpers.js';

describe('runtime behavior', () => {
  it('runs hello world', () => {
    const { output } = runProgram(`
      function main(): void {
        print("Hello from TiedScript!");
      }
    `);
    expect(output).toEqual(['Hello from TiedScript!']);
  });

  it('evaluates arithmetic, precedence, and numeric literals', () => {
    const { output } = runProgram(`
      function main(): void {
        print(1 + 2 * 3);
        print((1 + 2) * 3);
        print(10 / 4);
        print(10 % 3);
        print(-5 + 2);
        print(0xff);
        print(0b1010);
        print(0o17);
        print(1_000_000);
        print(1.5e2);
        print(5 / 2);
        print(-(3 * 4));
      }
    `);
    expect(output).toEqual([7, 9, 2.5, 1, -3, 255, 10, 15, 1_000_000, 150, 2.5, -12]);
  });

  it('evaluates strings, booleans, strict equality, comparisons, and escaping', () => {
    const { output } = runProgram(`
      function main(): void {
        print("a" + "b");
        print(!false);
        print(1 === 1);
        print(1 !== 2);
        print("a" === "a");
        print(3 < 4);
        print(4 <= 4);
        print(5 > 6);
        print(true && false);
        print(false || true);
        print("line1\\nline2");
        print("tab\\there");
        print("quote: \\" and slash: \\\\");
        print("unicode: \\u{1F600}");
        print("\\u{41}");
        print("\\0" === "\\0");
      }
    `);
    expect(output).toEqual([
      'ab',
      true,
      true,
      true,
      true,
      true,
      true,
      false,
      false,
      true,
      'line1\nline2',
      'tab\there',
      'quote: " and slash: \\',
      'unicode: 😀',
      'A',
      true,
    ]);
  });

  it('supports const/let, object shapes, arrays, nested lvalues, and compound assignment', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      type Box = { items: number[], point: Point };

      function makePoint(x: number, y: number): Point {
        return { y: y, x: x };
      }

      function sum(values: number[]): number {
        let total = 0;
        for (const value of values) {
          total += value;
        }
        return total;
      }

      function main(): void {
        const origin: Point = { x: 1, y: 2 };
        print(origin.x + origin.y);

        let q: Point = makePoint(3, 4);
        q.x += 10;
        print(q.x);
        print(q.y);

        let values = [1, 2, 3, 4];
        print(sum(values));
        values[1] = 20;
        print(sum(values));
        print(values.length);

        let matrix = [[1, 2], [3, 4]];
        matrix[1][0] = 30;
        matrix[0][1] += 5;
        print(matrix[0][0] + matrix[0][1] + matrix[1][0] + matrix[1][1]);

        let empty: number[] = [];
        print(empty.length);
        empty = [9, 8];
        print(sum(empty));

        let box: Box = { items: [1, 2], point: { x: 3, y: 4 } };
        box.point.x += 10;
        box.items[1] = 20;
        box.items[0] += 5;
        print(box.point.x);
        print(box.point.y);
        print(box.items[0]);
        print(box.items[1]);

        let points: Point[] = [{ x: 1, y: 2 }, { x: 3, y: 4 }];
        points[0].y = 99;
        points[1].x += 1;
        print(points[0].y + points[1].x);
      }
    `);
    expect(output).toEqual([3, 13, 4, 10, 28, 4, 42, 0, 17, 13, 4, 6, 20, 103]);
  });

  it('allows JavaScript keyword names as object properties and dot-access fields', () => {
    const { output } = runProgram(`
      type Event = { type: string, default: boolean, class: number };

      function main(): void {
        const event: Event = { type: "click", default: true, class: 3 };
        print(event.type);
        print(event.default);
        print(event.class);
      }
    `);
    expect(output).toEqual(['click', true, 3]);
  });

  it('uses structural object types inferred from object literals', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };

      function distanceSquared(p: Point): number {
        return p.x * p.x + p.y * p.y;
      }

      function main(): void {
        const p = { x: 3, y: 4 };
        print(distanceSquared(p));
        const q: Point = p;
        print(q.x + q.y);
        {
          const x = 3;
          const y = 4;
          const s: Point = { x, y };
          print(s.x + s.y);
        }
      }
    `);
    expect(output).toEqual([25, 7, 7]);
  });

  it('supports functions, recursion, mutual recursion, and ternaries', () => {
    const { output } = runProgram(`
      function fib(n: number): number {
        return n < 2 ? n : fib(n - 1) + fib(n - 2);
      }

      function isEven(n: number): boolean {
        return n === 0 ? true : isOdd(n - 1);
      }

      function isOdd(n: number): boolean {
        return n === 0 ? false : isEven(n - 1);
      }

      function main(): void {
        print(fib(10));
        print(isEven(10));
        print(isOdd(7));
        print(isEven(7));
      }
    `);
    expect(output).toEqual([55, true, true, false]);
  });

  it('supports blocks, shadowing, if/else-if, and ternaries', () => {
    const { output } = runProgram(`
      function classify(n: number): string {
        if (n < 0) {
          return "negative";
        } else if (n === 0) {
          return "zero";
        } else {
          return "positive";
        }
      }

      function main(): void {
        const x = 1;
        print(x);
        {
          const x = 2;
          print(x);
        }
        print(x);

        let label = "none";
        if (x === 1) {
          const inner = 5;
          print(inner);
          label = "one";
        } else {
          label = "other";
        }
        print(label);

        print(classify(-3));
        print(classify(0));
        print(classify(8));

        const sign = 10 > 0 ? 1 : -1;
        print(sign);
        const nested = true ? (false ? 1 : 2) : 3;
        print(nested);
      }
    `);
    expect(output).toEqual([1, 2, 1, 5, 'one', 'negative', 'zero', 'positive', 1, 2]);
  });

  it('supports while, C-style for, for-of, for-ever, break, and continue', () => {
    const { output } = runProgram(`
      enum Mode { Fast, Slow }

      function shouldContinue(mode: Mode, i: number): boolean {
        return match (mode) {
          Mode.Fast => i < 4,
          Mode.Slow => i < 2,
        };
      }

      function main(): void {
        let sum = 0;
        for (let i = 0; i < 10; i++) {
          if (i % 2 === 0) { continue; }
          if (i > 7) { break; }
          sum += i;
        }
        print(sum);

        let j = 0;
        while (match (Mode.Fast) {
          Mode.Fast => j < 3,
          Mode.Slow => false,
        }) {
          j++;
        }
        print(j);

        let k = 0;
        while (shouldContinue(Mode.Slow, k)) {
          k++;
        }
        print(k);

        let total = 0;
        for (const item of [1, 2, 3, 4]) {
          if (item === 2) { continue; }
          if (item === 4) { break; }
          total += item;
        }
        print(total);

        for (let item of [10, 20]) {
          item += 1;
          print(item);
        }

        let count = 0;
        for (;;) {
          count++;
          if (count === 3) { break; }
        }
        print(count);

        let odd = 0;
        for (let n = 0; n < 5; n += 1) {
          if (n % 2 === 0) { continue; }
          odd += n;
        }
        print(odd);

        let nestedTotal = 0;
        for (let a = 1; a <= 2; a++) {
          for (const b of [10, 20]) {
            nestedTotal += a * b;
          }
        }
        print(nestedTotal);
      }
    `);
    expect(output).toEqual([16, 3, 2, 4, 11, 21, 3, 4, 90]);
  });

  it('runs the update step on continue when a for update is complex', () => {
    const { output } = runProgram(`
      enum Step { Fast, Slow }

      function main(): void {
        const step = Step.Fast;
        let sum = 0;
        for (let i = 0; i < 6; i = i + match (step) {
          Step.Fast => 2,
          Step.Slow => 1,
        }) {
          if (i === 2) { continue; }
          sum += i;
        }
        print(sum);

        let slow = 0;
        for (let i = 0; i < 4; i = i + match (step) {
          Step.Fast => 2,
          Step.Slow => 1,
        }) {
          slow += i;
        }
        print(slow);
      }
    `);
    expect(output).toEqual([4, 2]);
  });

  it('supports enums, dot constructors, wildcards, and exhaustive match expressions', () => {
    const { output } = runProgram(`
      enum Token { Number(number), Word(string), Plus, End }

      function describe(token: Token): string {
        return match (token) {
          Token.Number(value) => value > 10 ? "big" : "small",
          Token.Word(text) => "word:" + text,
          Token.Plus => "+",
          Token.End => "end",
        };
      }

      function score(token: Token): number {
        return match (token) {
          Token.Number(value) => value * 2,
          Token.Word(_) => 1,
          Token.Plus => 5,
          Token.End => 0,
        };
      }

      function main(): void {
        const tokens: Token[] = [
          Token.Number(3),
          Token.Number(20),
          Token.Word("hi"),
          Token.Plus,
          Token.End,
        ];

        for (const token of tokens) {
          print(describe(token));
          print(score(token));
        }

        const word = match (tokens[2]) {
          Token.Word(text) => text,
          _ => "?",
        };
        print(word);

        const nested = match (tokens[1]) {
          Token.Number(value) => match (tokens[4]) {
            Token.End => value,
            _ => 0,
          },
          _ => 0,
        };
        print(nested);

        match (tokens[0]) {
          Token.Number(value) => print(value),
          _ => print(0),
        };
      }
    `);
    expect(output).toEqual(['small', 6, 'big', 40, 'word:hi', 1, '+', 5, 'end', 0, 'hi', 20, 3]);
  });

  it('does not evaluate the right side of short-circuit operators unnecessarily', () => {
    const { output } = runProgram(`
      enum Flag { On, Off }

      function shortAnd(flag: Flag, fail: boolean): boolean {
        const first = match (flag) {
          Flag.On => false,
          Flag.Off => true,
        };
        return first && (fail ? panic("and rhs evaluated") : true);
      }

      function shortOr(flag: Flag, fail: boolean): boolean {
        const first = match (flag) {
          Flag.On => true,
          Flag.Off => false,
        };
        return first || (fail ? panic("or rhs evaluated") : false);
      }

      function main(): void {
        print(shortAnd(Flag.On, true));
        print(shortAnd(Flag.Off, false));
        print(shortOr(Flag.On, true));
        print(shortOr(Flag.Off, false));

        const x = (true ? true : false) && (false ? true : false);
        print(x);

        const y = (false ? false : true) || (true ? panic("skip") : false);
        print(y);

        const z = ((true ? false : true) && false) ? true : false;
        print(z);
      }
    `);
    expect(output).toEqual([false, true, true, false, false, true, false]);
  });

  it('evaluates complex expressions left to right', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };

      function trace(label: string, value: number): number {
        print(label);
        return value;
      }

      function add(a: number, b: number): number {
        return a + b;
      }

      function main(): void {
        const x = add(trace("a", 1), trace("b", 0) === 0 ? trace("c", 2) : 3);
        print(x);

        const y = add(true ? trace("d", 4) : 0, trace("e", 5));
        print(y);

        const arr = [trace("f", 1), true ? trace("g", 2) : 0, trace("h", 3)];
        print(arr[0] + arr[1] + arr[2]);

        const p: Point = { x: trace("x", 7), y: true ? trace("y", 8) : 0 };
        print(p.x + p.y);
      }
    `);
    expect(output).toEqual([
      'a',
      'b',
      'c',
      3,
      'd',
      'e',
      9,
      'f',
      'g',
      'h',
      6,
      'x',
      'y',
      15,
    ]);
  });

  it('supports typed empty arrays and nested array types', () => {
    const { output } = runProgram(`
      function count(values: number[]): number {
        return values.length;
      }

      function zeros(): number[] {
        return [];
      }

      function main(): void {
        const empty: number[] = [];
        print(empty.length);
        print(count([]));
        print(zeros().length);

        const grid: number[][] = [[], [1, 2]];
        print(grid[0].length + grid[1].length);
        print(grid[1][1]);
      }
    `);
    expect(output).toEqual([0, 0, 0, 2, 2]);
  });

  it('checks array index bounds at runtime', () => {
    const compileAndRun = (expression: string): unknown => {
      const result = compileOk(`
        function main(): void {
          const values = [10, 20, 30];
          print(${expression});
        }
      `);
      return vm.runInNewContext(result.code!, { console: { log: () => undefined } });
    };

    expect(() => compileAndRun('values[3]')).toThrowError(/out of bounds/);
    expect(() => compileAndRun('values[-1]')).toThrowError(/out of bounds/);
    expect(() => compileAndRun('values[1.5]')).toThrowError(/out of bounds/);

    const result = compileOk(`
      function main(): void {
        let values = [10, 20];
        values[2] = 5;
      }
    `);
    expect(() =>
      vm.runInNewContext(result.code!, { console: { log: () => undefined } }),
    ).toThrowError(/out of bounds/);
  });

  it('reports panic messages as runtime errors', () => {
    const result = compileOk(`
      function main(): void {
        print("before");
        panic("boom");
        print("after");
      }
    `);
    const output: unknown[] = [];
    expect(() =>
      vm.runInNewContext(result.code!, {
        console: { log: (...args: unknown[]) => output.push(args[0]) },
      }),
    ).toThrowError(/boom/);
    expect(output).toEqual(['before']);
  });

  it('supports update expressions on variables, fields, and array elements', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };

      function main(): void {
        let i = 1;
        i++;
        print(i);
        ++i;
        print(i);

        let p: Point = { x: 1, y: 2 };
        p.x++;
        print(p.x);
        --p.y;
        print(p.y);

        let arr = [10, 20, 30];
        arr[1]++;
        print(arr[1]);
        arr[1] += 1;
        print(arr[1]);

        let matrix = [[1, 2], [3, 4]];
        matrix[1][0]++;
        print(matrix[1][0]);
        matrix[0][1]--;
        print(matrix[0][1]);

        const index = 2;
        arr[index] += 5;
        print(arr[index]);
      }
    `);
    expect(output).toEqual([2, 3, 2, 1, 21, 22, 4, 1, 35]);
  });

  it('handles complex subexpressions in conditions, indices, fields, variants, ranges, and targets', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      enum Shape { Circle(number), Point }

      function main(): void {
        const flag = true;
        const shape = Shape.Circle(flag ? 4 : 9);

        const x = (flag ? true : false) ? 10 : 20;
        print(x);

        const arr = [1, 2, 3, 4];
        const picked = (flag ? arr : [9])[flag ? 2 : 0];
        print(picked);

        const pt = (flag ? { x: 5, y: 6 } : { x: 7, y: 8 }).y;
        print(pt);

        const chosen = flag ? match (shape) {
          Shape.Circle(r) => r,
          Shape.Point => 0,
        } : 0;
        print(chosen);

        print(-(flag ? 3 : 4));

        let total = 0;
        for (let i = (flag ? 1 : 5); i < (flag ? 3 : 6); i++) {
          total += i;
        }
        print(total);

        let count = 0;
        while (flag ? count < 3 : false) {
          count++;
        }
        print(count);

        let p: Point = { x: 1, y: 2 };
        p.x += flag ? 10 : 20;
        p.x += match (shape) {
          Shape.Circle(r) => r,
          Shape.Point => 0,
        };
        print(p.x);
      }
    `);
    expect(output).toEqual([10, 3, 6, 4, -3, 3, 3, 15]);
  });

  it('lowers complex object fields and enum constructors used as values', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      enum Shape { Circle(number), Point }

      function area(shape: Shape): number {
        return match (shape) {
          Shape.Circle(radius) => 3 * radius * radius,
          Shape.Point => 0,
        };
      }

      function main(): void {
        let shape: Shape = Shape.Circle(true ? 2 : 3);
        print(area(shape));

        shape = Shape.Circle(match (Shape.Point) {
          Shape.Point => 4,
          _ => 0,
        });
        print(area(shape));

        const point: Point = {
          x: true ? 1 : 2,
          y: match (Shape.Point) {
            Shape.Point => 5,
            _ => 0,
          },
        };
        print(point.x + point.y);
      }
    `);
    expect(output).toEqual([12, 48, 6]);
  });

  it('discards inline and complex value expressions as statements', () => {
    const { output } = runProgram(`
      enum Flag { On, Off }
      type Point = { x: number, y: number };

      function touch(value: number): number {
        print("touch");
        return value;
      }

      function combine(a: number, b: number): number {
        return a + b;
      }

      function main(): void {
        ({ x: 1, y: 2 });
        Flag.On;
        1 + 2;
        "hello";
        true ? 5 : 6;
        match (Flag.Off) {
          Flag.On => 1,
          Flag.Off => 2,
        };
        touch(1);
        combine(true ? 2 : 3, 4);
        print("ok");
      }
    `);
    expect(output).toEqual(['touch', 'ok']);
  });

  it('supports aggregate enum payloads and nested object/array payloads', () => {
    const { output } = runProgram(`
      type Point = { x: number, y: number };
      enum Item { Point(Point), List(number[]), Empty }

      function value(item: Item): number {
        return match (item) {
          Item.Point(p) => p.x + p.y,
          Item.List(values) => values[0] + values.length,
          Item.Empty => 0,
        };
      }

      function main(): void {
        const items: Item[] = [
          Item.Point({ x: 2, y: 3 }),
          Item.List([10, 20, 30]),
          Item.Empty,
        ];
        for (const item of items) {
          print(value(item));
        }

        const total = 1 + (true ? 2 : 3) * 3;
        print(total);
        const chosen = total > 5 ? 10 : 20;
        print(chosen);
      }
    `);
    expect(output).toEqual([5, 13, 0, 7, 10]);
  });

  it('keeps generated helpers hygienic even with user variables named like globals', () => {
    const { output } = runProgram(`
      function main(): void {
        const Error = 5;
        const Number = 6;
        const RangeError = 7;
        print(Error + Number + RangeError);
        print([1, 2][1]);
      }
    `);
    expect(output).toEqual([18, 2]);
  });

  it('keeps helpers working when top-level functions shadow Error, Number, and RangeError', () => {
    const result = compileOk(`
      function Error(_message: string): number { return 7; }
      function Number(_value: number): number { return 8; }
      function RangeError(_value: number): number { return 9; }

      function main(): void {
        const values = [10, 20];
        print(values[1]);
        print(Error("ignored") + Number(0) + RangeError(0));
        panic("boom");
      }
    `);
    const output: unknown[] = [];
    expect(() =>
      vm.runInNewContext(result.code!, {
        console: { log: (...args: unknown[]) => output.push(args[0]) },
      }),
    ).toThrowError(/boom/);
    expect(output).toEqual([20, 24]);
  });

  it('lowers array indexing through the bounds-check helper', () => {
    const result = compileOk(`
      function main(): void {
        const values = [1, 2, 3];
        let index = 0;
        index += 1;
        print(values[index]);
      }
    `);
    expect(result.code).toContain('__tiedIndex');
    expect(result.code).not.toContain('values[index]');
  });

  it('runs generic enums, functions, and aliases with erased tagged objects', () => {
    const { output, code } = runProgram(`
      enum Option<T> { Some(T), None }
      enum Result<T, E> { Ok(T), Err(E) }
      type Pair<A, B> = { first: A, second: B };

      function unwrapOr<T>(value: Option<T>, fallback: T): T {
        return match (value) {
          Option.Some(inner) => inner,
          Option.None => fallback,
        };
      }

      function swap<A, B>(pair: Pair<A, B>): Pair<B, A> {
        return { first: pair.second, second: pair.first };
      }

      function main(): void {
        const one = Option.Some(10);
        const empty: Option<number> = Option.None;
        print(unwrapOr(one, 0));
        print(unwrapOr(empty, 99));

        const nested = Option.Some(Option.Some(7));
        print(match (nested) {
          Option.Some(inner) => match (inner) {
            Option.Some(value) => value,
            Option.None => 0,
          },
          Option.None => 0,
        });

        const pair = swap({ first: "x", second: 5 });
        print(pair.first);
        print(pair.second);

        const ok: Result<number, string> = Result.Ok(3);
        print(match (ok) { Result.Ok(value) => value, Result.Err(_) => 0 });
        const err: Result<number, string> = Result.Err("no");
        print(match (err) { Result.Ok(_) => "ok", Result.Err(message) => message });
      }
    `);
    expect(output).toEqual([10, 99, 7, 5, 'x', 3, 'no']);
    expect(code).toContain('tag: "Option.Some"');
    expect(code).not.toContain('Option<');
    expect(code).not.toContain('Pair<');
  });

  it('runs recursive generic enums such as List<T>', () => {
    const { output } = runProgram(`
      enum List<T> {
        Cons(T, List<T>),
        Nil,
      }

      function prepend<T>(head: T, tail: List<T>): List<T> {
        return List.Cons(head, tail);
      }

      function sum(values: List<number>): number {
        return match (values) {
          List.Cons(head, tail) => head + sum(tail),
          List.Nil => 0,
        };
      }

      function length<T>(values: List<T>): number {
        return match (values) {
          List.Cons(_, tail) => 1 + length(tail),
          List.Nil => 0,
        };
      }

      function main(): void {
        const numbers = prepend(1, prepend(2, prepend(3, List.Nil)));
        print(sum(numbers));
        print(length(numbers));
        const words = prepend("a", prepend("b", List.Nil));
        print(length(words));
        print(match (words) {
          List.Cons(head, _) => head,
          List.Nil => "",
        });
      }
    `);
    expect(output).toEqual([6, 3, 2, 'a']);
  });
});
