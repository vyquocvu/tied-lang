import vm from 'node:vm';
import { describe, expect, it } from 'vitest';
import { compileOk, runProgram } from './helpers.js';

describe('runtime behavior', () => {
  it('runs hello world', () => {
    const { output } = runProgram(`
      fn main() {
        print("Hello from TiedScript!");
      }
    `);
    expect(output).toEqual(['Hello from TiedScript!']);
  });

  it('evaluates arithmetic, precedence, and numeric literals', () => {
    const { output } = runProgram(`
      fn main() {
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

  it('evaluates strings, booleans, comparisons, and escaping', () => {
    const { output } = runProgram(`
      fn main() {
        print("a" + "b");
        print(!false);
        print(1 == 1);
        print(1 != 2);
        print("a" == "a");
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
        print("\\0" == "\\0");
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

  it('supports functions, recursion, and mutual recursion', () => {
    const { output } = runProgram(`
      fn fib(n: number) -> number {
        if n < 2 { n } else { fib(n - 1) + fib(n - 2) }
      }

      fn isEven(n: number) -> boolean {
        if n == 0 { true } else { isOdd(n - 1) }
      }

      fn isOdd(n: number) -> boolean {
        if n == 0 { false } else { isEven(n - 1) }
      }

      fn main() {
        print(fib(10));
        print(isEven(10));
        print(isOdd(7));
        print(isEven(7));
      }
    `);
    expect(output).toEqual([55, true, true, false]);
  });

  it('supports blocks, shadowing, and if expressions', () => {
    const { output } = runProgram(`
      fn classify(n: number) -> string {
        if n < 0 { "negative" } else if n == 0 { "zero" } else { "positive" }
      }

      fn main() {
        let x = 1;
        let y = { let x = 2; x * 10 };
        print(x);
        print(y);

        let mut label = "none";
        if x == 1 {
          let x = 5;
          print(x);
          label = "one";
        } else {
          label = "other";
        }
        print(label);

        print(classify(-3));
        print(classify(0));
        print(classify(8));

        let sign = if 10 > 0 { 1 } else { -1 };
        print(sign);

        let nested = if true { if false { 1 } else { 2 } } else { 3 };
        print(nested);
      }
    `);
    expect(output).toEqual([1, 20, 5, 'one', 'negative', 'zero', 'positive', 1, 2]);
  });

  it('supports structs, arrays, nested lvalues, and compound assignment', () => {
    const { output } = runProgram(`
      struct Point {
        x: number,
        y: number,
      }

      struct Box {
        items: number[],
        point: Point,
      }

      fn makePoint(x: number, y: number) -> Point {
        return Point { y: y, x: x };
      }

      fn sum(values: number[]) -> number {
        let mut total = 0;
        for value in values {
          total += value;
        }
        return total;
      }

      fn main() {
        let origin = Point { x: 1, y: 2 };
        print(origin.x + origin.y);

        let mut q = makePoint(3, 4);
        q.x += 10;
        print(q.x);
        print(q.y);

        let mut values = [1, 2, 3, 4];
        print(sum(values));
        values[1] = 20;
        print(sum(values));
        print(values.length);

        let mut matrix = [[1, 2], [3, 4]];
        matrix[1][0] = 30;
        matrix[0][1] += 5;
        print(matrix[0][0] + matrix[0][1] + matrix[1][0] + matrix[1][1]);

        let mut empty: number[] = [];
        print(empty.length);
        empty = [9, 8];
        print(sum(empty));

        let mut box = Box { items: [1, 2], point: Point { x: 3, y: 4 } };
        box.point.x += 10;
        box.items[1] = 20;
        box.items[0] += 5;
        print(box.point.x);
        print(box.point.y);
        print(box.items[0]);
        print(box.items[1]);

        let mut points = [Point { x: 1, y: 2 }, Point { x: 3, y: 4 }];
        points[0].y = 99;
        points[1].x += 1;
        print(points[0].y + points[1].x);
      }
    `);
    expect(output).toEqual([3, 13, 4, 10, 28, 4, 42, 0, 17, 13, 4, 6, 20, 103]);
  });

  it('shares aggregate storage between mutable bindings (documented reference semantics)', () => {
    const { output } = runProgram(`
      struct Pair {
        left: number,
        right: number,
      }

      fn main() {
        let mut a = [1, 2];
        let mut b = a;
        b[0] = 9;
        print(a[0]);

        let mut first = Pair { left: 1, right: 2 };
        let mut second = first;
        second.right = 7;
        print(first.right);
      }
    `);
    expect(output).toEqual([9, 7]);
  });

  it('supports while loops with break, continue, and complex conditions', () => {
    const { output } = runProgram(`
      enum Mode {
        Fast,
        Slow,
      }

      fn shouldContinue(mode: Mode, i: number) -> boolean {
        return match mode {
          Mode::Fast => i < 4,
          Mode::Slow => i < 2,
        };
      }

      fn main() {
        let mut i = 0;
        let mut sum = 0;
        while i < 10 {
          i += 1;
          if i % 2 == 0 { continue; }
          if i > 7 { break; }
          sum += i;
        }
        print(sum);

        let mut j = 0;
        while match Mode::Fast {
          Mode::Fast => j < 3,
          Mode::Slow => false,
        } {
          j += 1;
        }
        print(j);

        let mut k = 0;
        while shouldContinue(Mode::Slow, k) {
          k += 1;
        }
        print(k);

        for n in 0..10 {
          if n == 2 { continue; }
          if n == 5 { break; }
          print(n);
        }
      }
    `);
    expect(output).toEqual([16, 3, 2, 0, 1, 3, 4]);
  });

  it('supports range and for-each loops', () => {
    const { output } = runProgram(`
      fn limit() -> number {
        print("limit");
        return 3;
      }

      fn main() {
        for i in 0..limit() {
          print(i);
        }
        for i in 1..=3 {
          print(i);
        }

        let items = [10, 20, 30];
        for item in items {
          print(item);
        }

        let mut total = 0;
        for item in [1, 2, 3, 4] {
          if item == 2 { continue; }
          if item == 4 { break; }
          total += item;
        }
        print(total);

        let empty: number[] = [];
        let mut count = 0;
        for item in empty {
          count += 1;
        }
        print(count);

        for outer in 1..=2 {
          for inner in 1..=2 {
            for item in [outer, inner] {
              print(item);
            }
          }
        }
      }
    `);
    expect(output).toEqual([
      'limit',
      0,
      1,
      2,
      1,
      2,
      3,
      10,
      20,
      30,
      4,
      0,
      1,
      1,
      1,
      2,
      2,
      1,
      2,
      2,
    ]);
  });

  it('iterates over a computed array expression', () => {
    const { output } = runProgram(`
      fn main() {
        let flag = true;
        let mut sum = 0;
        for value in (if flag { [1, 2, 3] } else { [4, 5] }) {
          sum += value;
        }
        print(sum);

        let mut other = 0;
        for value in (if false { [1, 2, 3] } else { [4, 5] }) {
          other += value;
        }
        print(other);
      }
    `);
    expect(output).toEqual([6, 9]);
  });

  it('supports enums, payloads, wildcards, and exhaustive match expressions', () => {
    const { output } = runProgram(`
      enum Token {
        Number(number),
        Word(string),
        Plus,
        End,
      }

      fn describe(token: Token) -> string {
        return match token {
          Token::Number(value) => if value > 10 { "big" } else { "small" },
          Token::Word(text) => "word:" + text,
          Token::Plus => "+",
          Token::End => "end",
        };
      }

      fn score(token: Token) -> number {
        match token {
          Token::Number(value) => {
            return value * 2;
          },
          Token::Word(_) => {
            return 1;
          },
          Token::Plus => {
            return 5;
          },
          Token::End => {
            return 0;
          },
        }
      }

      fn main() {
        let tokens: Token[] = [
          Token::Number(3),
          Token::Number(20),
          Token::Word("hi"),
          Token::Plus,
          Token::End,
        ];

        for token in tokens {
          print(describe(token));
          print(score(token));
        }

        let word = match tokens[2] {
          Token::Word(text) => text,
          _ => "?",
        };
        print(word);

        let nested = match tokens[1] {
          Token::Number(value) => match tokens[4] {
            Token::End => value,
            _ => 0,
          },
          _ => 0,
        };
        print(nested);
      }
    `);
    expect(output).toEqual(['small', 6, 'big', 40, 'word:hi', 1, '+', 5, 'end', 0, 'hi', 20]);
  });

  it('supports early returns and never-typed expressions', () => {
    const { output } = runProgram(`
      fn firstEven(values: number[]) -> number {
        for value in values {
          if value % 2 == 0 {
            return value;
          }
        }
        return -1;
      }

      fn fail(message: string) -> number {
        panic(message)
      }

      fn main() {
        print(firstEven([1, 3, 6, 8]));
        print(firstEven([1, 3, 5]));

        print(if true { 1 } else { panic("no") });

        let x: number = if false {
          panic("no")
        } else {
          42
        };
        print(x);

        if false {
          panic("never");
        }
        print("after");
      }
    `);
    expect(output).toEqual([6, -1, 1, 42, 'after']);
  });

  it('does not evaluate the right side of short-circuit operators unnecessarily', () => {
    const { output } = runProgram(`
      enum Flag {
        On,
        Off,
      }

      fn shortAnd(flag: Flag, fail: boolean) -> boolean {
        let first = match flag {
          Flag::On => false,
          Flag::Off => true,
        };
        return first && (if fail { panic("and rhs evaluated") } else { true });
      }

      fn shortOr(flag: Flag, fail: boolean) -> boolean {
        let first = match flag {
          Flag::On => true,
          Flag::Off => false,
        };
        return first || (if fail { panic("or rhs evaluated") } else { false });
      }

      fn main() {
        print(shortAnd(Flag::On, true));
        print(shortAnd(Flag::Off, false));
        print(shortOr(Flag::On, true));
        print(shortOr(Flag::Off, false));

        let x = (if true { true } else { false }) && (if false { true } else { false });
        print(x);

        let y = (if false { false } else { true }) || (if true { panic("skip") } else { false });
        print(y);

        let z = (if false { true } else { false }) && (if true { panic("skip") } else { true });
        print(z);
      }
    `);
    expect(output).toEqual([false, true, true, false, false, true, false]);
  });

  it('evaluates complex expressions left to right', () => {
    const { output } = runProgram(`
      struct Point {
        x: number,
        y: number,
      }

      fn trace(label: string, value: number) -> number {
        print(label);
        return value;
      }

      fn add(a: number, b: number) -> number {
        return a + b;
      }

      fn main() {
        let x = add(trace("a", 1), if trace("b", 0) == 0 { trace("c", 2) } else { 3 });
        print(x);

        let y = add(if true { trace("d", 4) } else { 0 }, trace("e", 5));
        print(y);

        let arr = [trace("f", 1), if true { trace("g", 2) } else { 0 }, trace("h", 3)];
        print(arr[0] + arr[1] + arr[2]);

        let p = Point { x: trace("x", 7), y: if true { trace("y", 8) } else { 0 } };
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
      fn count(values: number[]) -> number {
        return values.length;
      }

      fn zeros() -> number[] {
        return [];
      }

      fn main() {
        let empty: number[] = [];
        print(empty.length);
        print(count([]));
        print(zeros().length);

        let grid: number[][] = [[], [1, 2]];
        print(grid[0].length + grid[1].length);
        print(grid[1][1]);
      }
    `);
    expect(output).toEqual([0, 0, 0, 2, 2]);
  });

  it('checks array index bounds at runtime', () => {
    const compileAndRun = (expression: string): unknown => {
      const result = compileOk(`
        fn main() {
          let values = [10, 20, 30];
          print(${expression});
        }
      `);
      return vm.runInNewContext(result.code!, { console: { log: () => undefined } });
    };

    expect(() => compileAndRun('values[3]')).toThrowError(/out of bounds/);
    expect(() => compileAndRun('values[-1]')).toThrowError(/out of bounds/);
    expect(() => compileAndRun('values[1.5]')).toThrowError(/out of bounds/);

    const result = compileOk(`
      fn main() {
        let mut values = [10, 20];
        values[2] = 5;
      }
    `);
    expect(() =>
      vm.runInNewContext(result.code!, { console: { log: () => undefined } }),
    ).toThrowError(/out of bounds/);
  });

  it('reports panic messages as errors at runtime', () => {
    const result = compileOk(`
      fn main() {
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

  it('keeps generated helpers hygienic even with user variables named like globals', () => {
    const { output } = runProgram(`
      fn main() {
        let Error = 5;
        let Number = 6;
        let RangeError = 7;
        print(Error + Number + RangeError);
        print([1, 2][1]);
      }
    `);
    expect(output).toEqual([18, 2]);
  });

  it('keeps helpers working when top-level functions shadow Error, Number, and RangeError', () => {
    const result = compileOk(`
      fn Error(message: string) -> number { return 7; }
      fn Number(value: number) -> number { return 8; }
      fn RangeError(value: number) -> number { return 9; }

      fn main() {
        let values = [10, 20];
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
      fn main() {
        let values = [1, 2, 3];
        let mut index = 0;
        index += 1;
        print(values[index]);
      }
    `);
    expect(result.code).toContain('__tiedIndex');
    expect(result.code).not.toContain('values[index]');
  });

  it('supports break and continue inside value-position and match-arm blocks', () => {
    const { output } = runProgram(`
      enum Flag { On, Off }

      fn main() {
        let mut i = 0;
        while true {
          i += 1;
          let x = if i == 3 { break; } else { i };
          print(x);
        }
        print("after-break");

        let mut n = 0;
        while n < 5 {
          n += 1;
          match (if n % 2 == 0 { Flag::On } else { Flag::Off }) {
            Flag::On => { continue; },
            Flag::Off => { print(n); },
          }
          print("odd");
        }
        print("after-continue");
      }
    `);
    expect(output).toEqual([
      1,
      2,
      'after-break',
      1,
      'odd',
      3,
      'odd',
      5,
      'odd',
      'after-continue',
    ]);
  });

  it('discards inline and complex value expressions as statements without producing invalid JavaScript', () => {
    const { output } = runProgram(`
      enum Flag { On, Off }
      struct Point { x: number, y: number }

      fn touch(value: number) -> number {
        print("touch");
        return value;
      }

      fn combine(a: number, b: number) -> number {
        return a + b;
      }

      fn main() {
        Point { x: 1, y: 2 };
        Flag::On;
        1 + 2;
        { 4; };
        "hello";
        if true { 5 } else { 6 };
        match Flag::Off {
          Flag::On => 1,
          Flag::Off => 2,
        };
        touch(1);
        combine(if true { 2 } else { 3 }, 4);
        print("ok");
      }
    `);
    expect(output).toEqual(['touch', 'ok']);
  });

  it('handles block expressions in operators and aggregate enum payloads', () => {
    const { output } = runProgram(`
      struct Point { x: number, y: number }
      enum Item {
        Point(Point),
        List(number[]),
        Empty,
      }

      fn value(item: Item) -> number {
        return match item {
          Item::Point(p) => p.x + p.y,
          Item::List(values) => values[0] + values.length,
          Item::Empty => 0,
        };
      }

      fn main() {
        let items: Item[] = [
          Item::Point(Point { x: 2, y: 3 }),
          Item::List([10, 20, 30]),
          Item::Empty,
        ];
        for item in items {
          print(value(item));
        }

        let total = 1 + { let base = 2; base * 3 };
        print(total);

        let chosen = if total > 5 { { 10 } } else { { 20 } };
        print(chosen);
      }
    `);
    expect(output).toEqual([5, 13, 0, 7, 10]);
  });

  it('supports complex short-circuit conditions in while loops', () => {
    const { output } = runProgram(`
      fn main() {
        let mut i = 0;
        while i < 3 && (if true { true } else { false }) {
          i += 1;
        }
        print(i);
      }
    `);
    expect(output).toEqual([3]);
  });

  it('lowers complex subexpressions in conditions, indices, fields, variants, ranges, and compound targets', () => {
    const { output } = runProgram(`
      struct Point { x: number, y: number }
      enum Shape { Circle(number), Point }

      fn main() {
        let flag = true;
        let x = if (if flag { true } else { false }) { 10 } else { 20 };
        print(x);

        let arr = [1, 2, 3, 4];
        let picked = (if flag { arr } else { [9] })[if flag { 2 } else { 0 }];
        print(picked);

        let pt = (if flag { Point { x: 5, y: 6 } } else { Point { x: 7, y: 8 } }).y;
        print(pt);

        let shape = Shape::Circle(if flag { 4 } else { 9 });
        let n = match shape {
          Shape::Circle(r) => r * 2,
          Shape::Point => 0,
        };
        print(n);

        print(-(if flag { 3 } else { 4 }));

        let mut total = 0;
        for i in (if flag { 1 } else { 5 })..(if flag { 3 } else { 6 }) {
          total += i;
        }
        print(total);

        let mut count = 0;
        while (if flag { count < 3 } else { false }) {
          count += 1;
        }
        print(count);

        let mut p = Point { x: 1, y: 2 };
        p.x += (if flag { 10 } else { 20 });
        print(p.x);
      }
    `);
    expect(output).toEqual([10, 3, 6, 8, -3, 3, 3, 11]);
  });
});
