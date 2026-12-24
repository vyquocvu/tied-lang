import { describe, expect, it } from 'vitest';
import { compile, type CompileOptions } from '../src/index.js';
import type { Diagnostic } from '../src/diagnostics.js';
import { compileFails, compileOk, errorsOf, warningsOf } from './helpers.js';

const POINT = `struct Point { x: number, y: number }\n`;
const SHAPE = `enum Shape { Circle(number), Rect(number, number), Point }\n`;
const COLOR = `enum Color { Red, Green, Blue }\n`;

function errorsOfSource(source: string, options: CompileOptions = {}): Diagnostic[] {
  return errorsOf(compileFails(source, options).diagnostics);
}

function expectOnlyError(
  source: string,
  code: string,
  messagePattern?: RegExp,
  options: CompileOptions = {},
): Diagnostic {
  const errors = errorsOfSource(source, options);
  expect(errors.map((error) => error.code)).toEqual([code]);
  const error = errors[0]!;
  if (messagePattern !== undefined) {
    expect(error.message).toMatch(messagePattern);
  }
  return error;
}

function warningsFor(source: string): Diagnostic[] {
  return warningsOf(compileOk(source).diagnostics);
}

describe('checker: static types and strict operators', () => {
  it('rejects typed let initializer mismatches', () => {
    expectOnlyError(
      'fn main() { let x: number = "hi"; print(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects mismatches against inferred let types', () => {
    expectOnlyError(
      'fn main() { let x = 1; let y: string = x; print(y); }',
      'E0201',
      /expected `string`, found `number`/,
    );
  });

  it.each([
    ['number + string', '1 + "2"', /`\+` cannot combine `number` and `string`/],
    ['string + number', '"a" + 1', /`\+` cannot combine `string` and `number`/],
    ['number - string', '1 - "2"', /operator `-` requires `number` operands/],
    ['string comparison', '"a" < "b"', /operator `<` requires `number` operands/],
    ['mixed equality', '1 == "1"', /cannot compare `number` with `string`/],
    ['boolean ordering', 'true < false', /operator `<` requires `number` operands/],
    ['number && boolean', '1 && true', /operator `&&` requires `boolean` operands/],
    ['boolean || string', 'true || "x"', /operator `\|\|` requires `boolean` operands/],
    ['unary minus on string', '-"x"', /unary `-` requires a `number` operand/],
    ['unary not on number', '!1', /unary `!` requires a `boolean` operand/],
    ['array equality', '[1] == [1]', /not supported for `number\[\]`/],
    ['void equality', 'print("a") == print("b")', /not supported for `void`/],
    ['boolean + boolean', 'true + false', /`\+` is not defined for `boolean` and `boolean`/],
  ])('rejects %s with E0209', (_label, expression, pattern) => {
    expectOnlyError(`fn main() { let x = ${expression}; print(x); }`, 'E0209', pattern);
  });

  it('rejects equality on structs and enums', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1, y: 2 }; let q = p == p; print(q); }`,
      'E0209',
      /not supported for `Point`/,
    );
    expectOnlyError(
      `${COLOR}fn main() { let c = Color::Red; let d = c != Color::Blue; print(d); }`,
      'E0209',
      /not supported for `Color`/,
    );
  });

  it('accepts well-typed operators', () => {
    const result = compileOk(`
      fn main() {
        let a = 1 + 2 * 3 - 4 / 2 % 2;
        let b = "hello " + "world";
        let c = 1 < 2 && 3 >= 3 && "a" == "a" && true != false;
        let d = -a + 1;
        let e = !false || false;
        print(a);
        print(b);
        print(c);
        print(d);
        print(e);
      }
    `);
    expect(errorsOf(result.diagnostics)).toEqual([]);
  });

  it('requires boolean conditions for if and while', () => {
    expectOnlyError('fn main() { if 1 { } }', 'E0201', /expected `boolean`, found `number`/);
    expectOnlyError('fn main() { while "x" { } }', 'E0201', /expected `boolean`, found `string`/);
  });

  it('restricts print and panic argument types', () => {
    expectOnlyError('fn main() { print(); }', 'E0205', /`print` expects 1 argument/);
    expectOnlyError('fn main() { print(1, 2); }', 'E0205', /`print` expects 1 argument/);
    expectOnlyError('fn main() { print([1]); }', 'E0201', /`print` only supports/);
    expectOnlyError(
      `${POINT}fn main() { print(Point { x: 1, y: 2 }); }`,
      'E0201',
      /`print` only supports/,
    );
    expectOnlyError('fn main() { panic(1); }', 'E0201', /expected `string`, found `number`/);
    expectOnlyError('fn main() { panic(); }', 'E0205', /`panic` expects 1 argument/);
    expectOnlyError('fn main() { panic("a", "b"); }', 'E0205', /`panic` expects 1 argument/);
  });
});

describe('checker: mutability', () => {
  it('rejects assignment to an immutable let binding', () => {
    const error = expectOnlyError(
      'fn main() { let x = 1; x = 2; }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toContain('`let mut`');
  });

  it('allows assignment to a mutable let binding', () => {
    compileOk('fn main() { let mut x = 1; x = 2; x += 3; print(x); }');
  });

  it('rejects assigning a value of the wrong type to a mutable binding', () => {
    expectOnlyError(
      'fn main() { let mut x = 1; x = "two"; print(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects assignments to function parameters', () => {
    const error = expectOnlyError(
      'fn f(x: number) { x = 2; } fn main() { f(1); }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('function parameters are immutable');
  });

  it('rejects assignments to range and for-each loop variables', () => {
    const rangeError = expectOnlyError(
      'fn main() { for i in 0..3 { i = 2; } }',
      'E0203',
      /cannot assign to immutable binding `i`/,
    );
    expect(rangeError.notes?.[0]).toContain('`for` loop variables are immutable');

    const eachError = expectOnlyError(
      'fn main() { for x in [1, 2] { x = 2; } }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(eachError.notes?.[0]).toContain('`for` loop variables are immutable');
  });

  it('rejects assignments to match pattern bindings', () => {
    const error = expectOnlyError(
      `enum E { A(number), B }
       fn f(e: E) {
         match e {
           E::A(x) => { x = 2; },
           E::B => {},
         }
       }
       fn main() { f(E::A(1)); }`,
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('`match` pattern bindings are immutable');
  });

  it('rejects mutating fields and array elements through immutable bindings', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1, y: 2 }; p.x = 3; print(p.y); }`,
      'E0203',
      /cannot assign to immutable binding `p`/,
    );
    expectOnlyError(
      'fn main() { let values = [1]; values[0] = 2; }',
      'E0203',
      /cannot assign to immutable binding `values`/,
    );
    expectOnlyError(
      'fn main() { let n = 1; n += 1; print(n); }',
      'E0203',
      /cannot assign to immutable binding `n`/,
    );
  });

  it('rejects compound assignment on strings even when mutable', () => {
    expectOnlyError(
      'fn main() { let mut s = "a"; s += "b"; print(s); }',
      'E0209',
      /compound assignment `\+=` requires a `number` target, found `string`/,
    );
  });
});

describe('checker: functions, returns, and entry point', () => {
  it('rejects wrong argument counts', () => {
    const base = 'fn add(a: number, b: number) -> number { return a + b; }\n';
    expectOnlyError(`${base}fn main() { print(add(1)); }`, 'E0205', /function `add` expects 2 arguments, found 1/);
    expectOnlyError(`${base}fn main() { print(add(1, 2, 3)); }`, 'E0205', /function `add` expects 2 arguments, found 3/);
  });

  it('rejects argument type mismatches', () => {
    expectOnlyError(
      'fn add(a: number, b: number) -> number { return a + b; } fn main() { print(add(1, "two")); }',
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects unknown functions and calls through variables', () => {
    expectOnlyError('fn main() { print(missing(1)); }', 'E0200', /unknown function `missing`/);
    expectOnlyError(
      'fn f() -> number { return 1; } fn main() { let f = 1; print(f()); }',
      'E0206',
      /`f` is not a function/,
    );
    expectOnlyError('fn main() { (1)(); }', 'E0206', /only named functions can be called/);
  });

  it('rejects using functions as values', () => {
    expectOnlyError(
      'fn add(a: number, b: number) -> number { return a + b; } fn main() { let f = add; }',
      'E0226',
      /function `add` can only be used in a call/,
    );
  });

  it('rejects calling a type as a function', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point(1, 2); print(p); }`,
      'E0226',
      /type `Point` is not callable/,
    );
  });

  it('detects missing returns on some or all paths', () => {
    expectOnlyError(
      'fn f() -> number { } fn main() { print(f()); }',
      'E0211',
      /function `f` must return a value of type `number` on all paths/,
    );
    const errors = errorsOfSource(
      'fn f(c: boolean) -> number { if c { return 1; } } fn main() { print(f(true)); }',
    );
    expect(errors.some((error) => error.code === 'E0211')).toBe(true);
    compileOk(`
      fn a(c: boolean) -> number { if c { 1 } else { 2 } }
      fn b(c: boolean) -> number { if c { return 1; } else { return 2; } }
      fn c() -> number { panic("boom") }
      fn main() {
        print(a(true));
        print(b(false));
        print(c());
      }
    `);
  });

  it('checks explicit return statements', () => {
    expectOnlyError(
      'fn f() -> number { return "x"; } fn main() { print(f()); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'fn f() -> number { return; } fn main() { print(f()); }',
      'E0201',
      /missing return value: expected `number`/,
    );
    expectOnlyError(
      'fn f() { return 1; } fn main() { f(); }',
      'E0201',
      /cannot return a value from a function that returns `void`/,
    );
    expectOnlyError(
      'fn f() { 1 } fn main() { f(); }',
      'E0201',
      /expected `void`, found `number`/,
    );
  });

  it('rejects duplicate functions and duplicate parameters', () => {
    expectOnlyError('fn f() {} fn f() {} fn main() {}', 'E0216', /duplicate function `f`/);
    expectOnlyError(
      'fn f(x: number, x: number) -> number { return x; } fn main() { print(f(1, 2)); }',
      'E0216',
      /`x` is already declared in this scope/,
    );
  });

  it('requires a valid main function', () => {
    expectOnlyError('fn helper() {}', 'E0217', /program must define `fn main\(\)`/);
    expectOnlyError('', 'E0217', /program must define `fn main\(\)`/);
    expectOnlyError('fn main(x: number) {}', 'E0217', /`main` cannot take parameters/);
    expectOnlyError('fn main() -> number { return 1; }', 'E0217', /`main` must return `void`/);
  });

  it('rejects unknown types and duplicate types', () => {
    expectOnlyError('fn f(x: Missing) {} fn main() {}', 'E0202', /unknown type `Missing`/);
    expectOnlyError(
      'struct A { x: number } enum A { X } fn main() {}',
      'E0216',
      /duplicate type declaration `A`/,
    );
    expectOnlyError('struct Empty {} fn main() {}', 'E0224', /struct `Empty` must declare at least one field/);
    expectOnlyError('enum Empty {} fn main() {}', 'E0224', /enum `Empty` must declare at least one variant/);
  });

  it('reserves builtin names in every value namespace', () => {
    expectOnlyError('fn print(x: number) {} fn main() {}', 'E0225', /`print` is a builtin/);
    expectOnlyError('struct print { x: number } fn main() {}', 'E0225', /`print` is a builtin/);
    expectOnlyError('fn main() { let print = 1; }', 'E0225', /`print` is a builtin/);
    expectOnlyError('fn f(panic: number) {} fn main() { f(1); }', 'E0225', /`panic` is a builtin/);
    expectOnlyError(
      `enum E { A(number), B }
       fn f(e: E) { match e { E::A(panic) => {}, E::B => {} } }
       fn main() { f(E::A(1)); }`,
      'E0225',
      /`panic` is a builtin/,
    );
  });

  it('restricts void to function return types and rejects binding void values', () => {
    expectOnlyError('fn main() { let x: void = 1; }', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('fn f(x: void) {} fn main() {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('struct S { x: void } fn main() {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('enum E { A(void) } fn main() {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('fn f() -> void[] { panic("x") } fn main() { f(); }', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('fn main() { let x = print("hi"); }', 'E0223', /cannot bind a `void` value to `x`/);
    expectOnlyError(
      'fn main() { let mut x = 1; x = print("hi"); }',
      'E0201',
      /expected `number`, found `void`/,
    );
  });
});

describe('checker: structs', () => {
  it('reports missing, duplicate, and unknown fields in struct literals', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1 }; print(p.x); }`,
      'E0208',
      /missing field `y` in `Point` literal/,
    );
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1, x: 2, y: 3 }; print(p.x); }`,
      'E0208',
      /field `x` is specified more than once/,
    );
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1, y: 2, z: 3 }; print(p.x); }`,
      'E0207',
      /struct `Point` has no field `z`/,
    );
  });

  it('type-checks struct literal field values', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: "a", y: 2 }; print(p.x); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects unknown structs and enum-shaped struct literals', () => {
    expectOnlyError('fn main() { let p = Nope { x: 1 }; print(p); }', 'E0200', /unknown struct `Nope`/);
    expectOnlyError(
      `${SHAPE}fn main() { let p = Shape { x: 1 }; print(p); }`,
      'E0208',
      /`Shape` is an enum, not a struct/,
    );
  });

  it('checks field access', () => {
    expectOnlyError(
      `${POINT}fn main() { let p = Point { x: 1, y: 2 }; print(p.z); }`,
      'E0207',
      /struct `Point` has no field `z`/,
    );
    expectOnlyError('fn main() { let n = 1; print(n.x); }', 'E0219', /type `number` has no fields/);
    expectOnlyError('fn main() { let a = [1]; print(a.foo); }', 'E0207', /arrays have no field `foo`/);
  });

  it('treats array length as read-only', () => {
    expectOnlyError(
      'fn main() { let mut a = [1]; a.length = 2; print(a[0]); }',
      'E0220',
      /cannot assign to an array's `length`/,
    );
  });

  it('rejects duplicate fields and duplicate type declarations', () => {
    expectOnlyError(
      'struct S { x: number, x: string } fn main() {}',
      'E0216',
      /duplicate field `x` in struct `S`/,
    );
  });
});

describe('checker: enums and match', () => {
  it('checks enum construction and variant arity', () => {
    expectOnlyError(
      'fn main() { let x = Nope::A; print(x); }',
      'E0200',
      /unknown enum `Nope`/,
    );
    expectOnlyError(
      `${POINT}fn main() { let x = Point::A; print(x); }`,
      'E0221',
      /`Point` is a struct, not an enum/,
    );
    expectOnlyError(
      `${SHAPE}fn main() { let x = Shape::Triangle(1); print(x); }`,
      'E0221',
      /enum `Shape` has no variant `Triangle`/,
    );
    expectOnlyError(
      `${SHAPE}fn main() { let x = Shape::Point(); print(x); }`,
      'E0205',
      /unit variant `Shape::Point` takes no arguments/,
    );
    expectOnlyError(
      `${SHAPE}fn main() { let x = Shape::Circle; print(x); }`,
      'E0205',
      /variant `Shape::Circle` expects 1 argument, found 0/,
    );
    expectOnlyError(
      `${SHAPE}fn main() { let x = Shape::Circle(1, 2); print(x); }`,
      'E0205',
      /variant `Shape::Circle` expects 1 argument, found 2/,
    );
    expectOnlyError(
      `${SHAPE}fn main() { let x = Shape::Circle("big"); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects duplicate and empty enum declarations', () => {
    expectOnlyError('enum E { A, A } fn main() {}', 'E0216', /duplicate variant `A` in enum `E`/);
    expectOnlyError('enum Empty {} fn main() {}', 'E0224', /enum `Empty` must declare at least one variant/);
  });

  it('requires exhaustive matches', () => {
    const error = expectOnlyError(
      `${COLOR}fn main() {
        let c = Color::Red;
        let s = match c { Color::Red => "r", Color::Green => "g" };
        print(s);
      }`,
      'E0212',
      /non-exhaustive match: missing `Color::Blue`/,
    );
    expect(error.notes?.[0]).toMatch(/wildcard/);
  });

  it('accepts exhaustive matches with wildcard and placeholder bindings', () => {
    compileOk(`
      ${SHAPE}
      fn label(shape: Shape) -> string {
        return match shape {
          Shape::Circle(_) => "circle",
          Shape::Rect(_, _) => "rectangle",
          Shape::Point => "point",
        };
      }
      fn other(shape: Shape) -> string {
        return match shape {
          Shape::Rect(_, _) => "rectangle",
          _ => "other",
        };
      }
      fn main() {
        print(label(Shape::Circle(1)));
        print(other(Shape::Point));
      }
    `);
  });

  it('rejects duplicate arms and arms after a wildcard', () => {
    expectOnlyError(
      `${COLOR}fn main() {
        let c = Color::Red;
        let s = match c {
          Color::Red => "r",
          Color::Red => "r2",
          Color::Green => "g",
          Color::Blue => "b",
        };
        print(s);
      }`,
      'E0213',
      /unreachable match arm: variant `Color::Red` is already covered/,
    );
    expectOnlyError(
      `${COLOR}fn main() {
        let c = Color::Red;
        let s = match c { _ => "x", Color::Red => "r" };
        print(s);
      }`,
      'E0213',
      /unreachable match arm: `_` already covers every value/,
    );
    expectOnlyError(
      `${COLOR}fn main() {
        let c = Color::Red;
        let s = match c { _ => "x", _ => "y" };
        print(s);
      }`,
      'E0213',
      /unreachable match arm: `_` already covers every value/,
    );
  });

  it('checks pattern enum names, variant names, and payload arity', () => {
    expectOnlyError(
      `enum A { X }
       enum B { Y }
       fn main() {
         let a = A::X;
         let n = match a { B::Y => 1, _ => 2 };
         print(n);
       }`,
      'E0218',
      /pattern matches enum `B`, but the scrutinee has type `A`/,
    );
    expectOnlyError(
      `enum A { X }
       fn main() {
         let a = A::X;
         let n = match a { A::Z => 1, A::X => 2 };
         print(n);
       }`,
      'E0221',
      /enum `A` has no variant `Z`/,
    );
    expectOnlyError(
      `${SHAPE}fn main() {
        let s = Shape::Circle(1);
        let n = match s {
          Shape::Circle(a, b) => 1,
          Shape::Rect(w, h) => 2,
          Shape::Point => 3,
        };
        print(n);
      }`,
      'E0218',
      /variant `Shape::Circle` has 1 payload field, but the pattern binds 2/,
    );
    expectOnlyError(
      `${SHAPE}fn main() {
        let s = Shape::Point;
        let n = match s {
          Shape::Circle(a) => 1,
          Shape::Rect(w, h) => 2,
          Shape::Point(x) => 3,
        };
        print(n);
      }`,
      'E0218',
      /unit variant `Shape::Point` binds no payload/,
    );
  });

  it('rejects duplicate pattern binding names', () => {
    expectOnlyError(
      `enum Pair { Both(number, number) }
       fn main() {
         let p = Pair::Both(1, 2);
         let n = match p { Pair::Both(x, x) => x };
         print(n);
       }`,
      'E0216',
      /`x` is already declared in this scope/,
    );
  });

  it('rejects matching non-enum values', () => {
    expectOnlyError(
      'fn main() { let x = 1; let y = match x { _ => 0 }; print(y); }',
      'E0218',
      /`match` requires an enum value, found `number`/,
    );
  });

  it('requires match arms to have compatible types', () => {
    expectOnlyError(
      `${COLOR}fn main() {
        let c = Color::Red;
        let s = match c {
          Color::Red => 1,
          Color::Green => "g",
          Color::Blue => 3,
        };
        print(s);
      }`,
      'E0201',
      /`match` arms have incompatible types: expected `number`, found `string`/,
    );
  });

  it('allows never-typed arms to coerce to the common arm type', () => {
    const result = compileOk(`
      enum Status { Ok(number), Failed }
      fn unwrap(status: Status) -> number {
        return match status {
          Status::Ok(value) => value,
          Status::Failed => panic("failed"),
        };
      }
      fn main() {
        print(unwrap(Status::Ok(5)));
      }
    `);
    expect(errorsOf(result.diagnostics)).toEqual([]);
  });
});

describe('checker: arrays, loops, and if expressions', () => {
  it('requires a type for empty array literals without context', () => {
    expectOnlyError(
      'fn main() { let xs = []; }',
      'E0222',
      /cannot infer the element type of an empty array literal/,
    );
  });

  it('rejects mixed array element types', () => {
    expectOnlyError(
      'fn main() { let xs = [1, "a"]; }',
      'E0201',
      /array elements have incompatible types: expected `number`, found `string`/,
    );
  });

  it('checks indexing operand types', () => {
    expectOnlyError(
      'fn main() { let x = 1; let y = x[0]; print(y); }',
      'E0214',
      /only arrays can be indexed, found `number`/,
    );
    expectOnlyError(
      'fn main() { let xs = [1, 2]; let y = xs["0"]; print(y); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'fn main() { let xs = [1, 2]; let y: string = xs[0]; print(y); }',
      'E0201',
      /expected `string`, found `number`/,
    );
  });

  it('checks for-each iterables and range endpoints', () => {
    expectOnlyError(
      'fn main() { for x in 1 { print(x); } }',
      'E0214',
      /`for` loops iterate over arrays or numeric ranges, found `number`/,
    );
    expectOnlyError(
      'fn main() { for i in "a"..3 { print(i); } }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'fn main() { for i in 0..true { print(i); } }',
      'E0201',
      /expected `number`, found `boolean`/,
    );
  });

  it('requires loop bodies to have type void', () => {
    expectOnlyError(
      'fn main() { let mut i = 0; while i < 3 { i += 1; i } }',
      'E0201',
      /loop body must have type `void`, found `number`/,
    );
    expectOnlyError(
      'fn main() { for x in [1, 2] { x } }',
      'E0201',
      /loop body must have type `void`, found `number`/,
    );
    expectOnlyError(
      'fn main() { for i in 0..2 { i } }',
      'E0201',
      /loop body must have type `void`, found `number`/,
    );
  });

  it('rejects break and continue outside loops', () => {
    expectOnlyError('fn main() { break; }', 'E0215', /`break` can only be used inside a loop/);
    expectOnlyError('fn main() { continue; }', 'E0215', /`continue` can only be used inside a loop/);
  });

  it('checks if without else and incompatible branch types', () => {
    expectOnlyError(
      'fn main() { if true { 1 } }',
      'E0201',
      /an `if` without `else` must have type `void`, but its body has type `number`/,
    );
    expectOnlyError(
      'fn main() { let x = if true { 1 } else { "a" }; print(x); }',
      'E0201',
      /`if` branches have incompatible types: `number` and `string`/,
    );
    expectOnlyError(
      'fn main() { let x: number = if true { "a" } else { 2 }; print(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    compileOk(`
      fn main() {
        if true { print("ok"); }
        if false { panic("never"); }
        let x = if true { 1 } else { panic("never") };
        let y: number = if false { panic("never") } else { 2 };
        print(x);
        print(y);
      }
    `);
  });
});

describe('checker: warnings', () => {
  it('warns about unused variables, parameters, loop variables, and pattern bindings', () => {
    const unusedVariable = warningsFor('fn main() { let x = 1; }');
    expect(unusedVariable).toHaveLength(1);
    expect(unusedVariable[0]).toMatchObject({ code: 'W0301', severity: 'warning', message: 'unused variable `x`' });

    const unusedParameter = warningsFor('fn f(x: number) -> number { return 1; } fn main() { print(f(0)); }');
    expect(unusedParameter).toHaveLength(1);
    expect(unusedParameter[0]).toMatchObject({ code: 'W0301', message: 'unused parameter `x`' });

    const unusedLoops = warningsFor(`
      fn main() {
        for i in 0..2 { print("x"); }
        for item in [1, 2] { print("y"); }
      }
    `);
    expect(unusedLoops.map((warning) => warning.message)).toEqual([
      'unused loop variable `i`',
      'unused loop variable `item`',
    ]);

    const unusedBinding = warningsFor(`
      enum E { A(number), B }
      fn main() {
        let e = E::A(5);
        match e { E::A(x) => { print("a"); }, E::B => {} }
      }
    `);
    expect(unusedBinding.map((warning) => warning.message)).toEqual(['unused pattern binding `x`']);
  });

  it('suppresses unused-variable warnings for underscore-prefixed names', () => {
    expect(warningsFor('fn main() { let _x = 1; }')).toEqual([]);
    expect(warningsFor('fn f(_x: number) -> number { return 1; } fn main() { print(f(0)); }')).toEqual([]);
    expect(warningsFor('fn main() { for _i in 0..2 { print("x"); } }')).toEqual([]);
    expect(warningsFor('fn main() { for _item in [1, 2] { print("y"); } }')).toEqual([]);
  });

  it('warns about unnecessary mut and stays quiet when the binding is mutated or used mutably', () => {
    const unusedMut = warningsFor('fn main() { let mut x = 1; print(x); }');
    expect(unusedMut).toHaveLength(1);
    expect(unusedMut[0]).toMatchObject({ code: 'W0302', message: 'variable `x` does not need to be mutable' });

    expect(warningsFor('fn main() { let mut x = 1; x = 2; print(x); }')).toEqual([]);
    expect(warningsFor('fn main() { let mut x = 1; x += 2; print(x); }')).toEqual([]);
    expect(
      warningsFor('struct P { x: number } fn main() { let mut p = P { x: 1 }; p.x = 2; print(p.x); }'),
    ).toEqual([]);
    expect(warningsFor('fn main() { let mut a = [1]; a[0] = 2; print(a[0]); }')).toEqual([]);
  });

  it('warns about unreachable statements and expressions after diverging code', () => {
    const afterReturn = warningsFor('fn main() { return; print("x"); }');
    expect(afterReturn.map((warning) => warning.code)).toEqual(['W0303']);

    const tailAfterReturn = warningsFor('fn value() -> number { return 1; 2 } fn main() { print(value()); }');
    expect(tailAfterReturn).toHaveLength(1);
    expect(tailAfterReturn[0]).toMatchObject({ code: 'W0303', message: 'unreachable expression' });

    const afterPanic = warningsFor('fn main() { panic("x"); print("after"); }');
    expect(afterPanic.map((warning) => warning.code)).toEqual(['W0303']);
  });

  it('does not emit unreachable warnings for exhaustive diverging if/else', () => {
    expect(
      warningsFor(`
        fn f(c: boolean) -> number {
          if c { return 1; } else { return 2; }
        }
        fn main() { print(f(true)); }
      `),
    ).toEqual([]);
  });

  it('denyWarnings blocks code generation without turning warnings into errors', () => {
    const source = 'fn main() { let mut x = 1; print(x); }';
    const denied = compileFails(source, { denyWarnings: true });
    expect(errorsOf(denied.diagnostics)).toEqual([]);
    expect(warningsOf(denied.diagnostics).map((warning) => warning.code)).toEqual(['W0302']);

    const normal = compile(source, { fileName: 'test.tied' });
    expect(normal.code).not.toBeNull();
    expect(warningsOf(normal.diagnostics).map((warning) => warning.code)).toEqual(['W0302']);
  });
});
