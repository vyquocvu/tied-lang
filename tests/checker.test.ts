import { describe, expect, it } from 'vitest';
import { compile, type CompileOptions } from '../src/index.js';
import type { Diagnostic } from '../src/diagnostics.js';
import { compileFails, compileOk, errorsOf, warningsOf } from './helpers.js';

const POINT = `type Point = { x: number, y: number };\n`;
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
  it('rejects annotated and inferred type mismatches', () => {
    expectOnlyError(
      'function main(): void { const x: number = "hi"; console.log(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'function main(): void { const x = 1; const y: string = x; console.log(y); }',
      'E0201',
      /expected `string`, found `number`/,
    );
  });

  it.each([
    ['number + string', '1 + "2"', /`\+` cannot combine `number` and `string`/],
    ['string + number', '"a" + 1', /`\+` cannot combine `string` and `number`/],
    ['number - string', '1 - "2"', /operator `-` requires `number` operands/],
    ['string comparison', '"a" < "b"', /operator `<` requires `number` operands/],
    ['mixed equality', '1 === "1"', /cannot compare `number` with `string`/],
    ['mixed inequality', '1 !== "1"', /cannot compare `number` with `string`/],
    ['boolean ordering', 'true < false', /operator `<` requires `number` operands/],
    ['number && boolean', '1 && true', /operator `&&` requires `boolean` operands/],
    ['boolean || string', 'true || "x"', /operator `\|\|` requires `boolean` operands/],
    ['unary minus on string', '-"x"', /unary `-` requires a `number` operand/],
    ['unary not on number', '!1', /unary `!` requires a `boolean` operand/],
    ['array equality', '[1] === [1]', /not supported for `number\[\]`/],
    ['void equality', 'console.log("a") === console.log("b")', /not supported for `void`/],
    ['boolean + boolean', 'true + false', /`\+` is not defined for `boolean` and `boolean`/],
  ])('rejects %s with E0209', (_label, expression, pattern) => {
    expectOnlyError(`function main(): void { const x = ${expression}; console.log(x); }`, 'E0209', pattern);
  });

  it('rejects equality on object and enum values', () => {
    expectOnlyError(
      `${POINT}function main(): void {
        const p: Point = { x: 1, y: 2 };
        const q = p === p;
        console.log(q);
      }`,
      'E0209',
      /not supported for `Point`/,
    );
    expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const d = c !== Color.Blue;
        console.log(d);
      }`,
      'E0209',
      /not supported for `Color`/,
    );
  });

  it('accepts well-typed operators', () => {
    const result = compileOk(`
      function main(): void {
        const a = 1 + 2 * 3 - 4 / 2 % 2;
        const b = "hello " + "world";
        const c = 1 < 2 && 3 >= 3 && "a" === "a" && true !== false;
        const d = -a + 1;
        const e = !false || false;
        console.log(a);
        console.log(b);
        console.log(c);
        console.log(d);
        console.log(e);
      }
    `);
    expect(errorsOf(result.diagnostics)).toEqual([]);
  });

  it('requires boolean conditions for if and while', () => {
    expectOnlyError('function main(): void { if (1) { } }', 'E0201', /expected `boolean`, found `number`/);
    expectOnlyError('function main(): void { while ("x") { } }', 'E0201', /expected `boolean`, found `string`/);
  });

  it('restricts print and panic argument types', () => {
    expectOnlyError('function main(): void { console.log(); }', 'E0205', /`console.log` expects 1 argument/);
    expectOnlyError('function main(): void { console.log(1, 2); }', 'E0205', /`console.log` expects 1 argument/);
    expectOnlyError('function main(): void { console.log([1]); }', 'E0201', /`console.log` only supports/);
    expectOnlyError(
      `${POINT}function main(): void { console.log({ x: 1, y: 2 }); }`,
      'E0201',
      /`console.log` only supports/,
    );
    expectOnlyError('function main(): void { panic(1); }', 'E0201', /expected `string`, found `number`/);
    expectOnlyError('function main(): void { panic(); }', 'E0205', /`panic` expects 1 argument/);
    expectOnlyError('function main(): void { panic("a", "b"); }', 'E0205', /`panic` expects 1 argument/);
  });
});

describe('checker: const, let, and mutability', () => {
  it('rejects assignment to a const binding and suggests let', () => {
    const error = expectOnlyError(
      'function main(): void { const x = 1; x = 2; }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('declare it with `let` instead of `const` to allow assignment');
  });

  it('allows assignment and updates on let bindings', () => {
    compileOk('function main(): void { let x = 1; x = 2; x += 3; x++; ++x; console.log(x); }');
  });

  it('rejects assigning a value of the wrong type to a let binding', () => {
    expectOnlyError(
      'function main(): void { let x = 1; x = "two"; console.log(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects assigning to function parameters', () => {
    const error = expectOnlyError(
      'function f(x: number): void { x = 2; } function main(): void { f(1); }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('function parameters are immutable');
  });

  it('checks const and let in for-of loop heads', () => {
    const error = expectOnlyError(
      'function main(): void { for (const x of [1, 2]) { x = 2; } }',
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('loop variables declared with `const` are immutable');
    compileOk('function main(): void { for (let x of [1, 2]) { x += 1; console.log(x); } }');
  });

  it('checks C-style for bindings in init, condition, update, and body', () => {
    expectOnlyError(
      'function main(): void { for (const i = 0; i < 3; i++) { console.log(i); } }',
      'E0203',
      /cannot assign to immutable binding `i`/,
    );
    compileOk('function main(): void { for (let i = 0; i < 3; i++) { console.log(i); } }');
  });

  it('rejects assignments to match pattern bindings', () => {
    const error = expectOnlyError(
      `enum E { A(number), B }
       function f(e: E): void {
         match (e) {
           E.A(x) => x = 2,
           E.B => console.log("b"),
         };
       }
       function main(): void { f(E.A(1)); }`,
      'E0203',
      /cannot assign to immutable binding `x`/,
    );
    expect(error.notes?.[0]).toBe('`match` pattern bindings are immutable');
  });

  it('rejects mutating fields and array elements through const bindings', () => {
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: 1, y: 2 }; p.x = 3; console.log(p.y); }`,
      'E0203',
      /cannot assign to immutable binding `p`/,
    );
    expectOnlyError(
      'function main(): void { const values = [1]; values[0] = 2; }',
      'E0203',
      /cannot assign to immutable binding `values`/,
    );
    expectOnlyError(
      'function main(): void { const n = 1; n++; console.log(n); }',
      'E0203',
      /cannot assign to immutable binding `n`/,
    );
  });

  it('rejects compound assignment on strings and updates on non-numbers', () => {
    expectOnlyError(
      'function main(): void { let s = "a"; s += "b"; console.log(s); }',
      'E0209',
      /compound assignment `\+=` requires a `number` target, found `string`/,
    );
    expectOnlyError(
      'function main(): void { let s = "a"; s++; console.log(s); }',
      'E0209',
      /update operator `\+\+` requires a `number` target, found `string`/,
    );
  });
});

describe('checker: functions, returns, and entry point', () => {
  it('rejects wrong argument counts and argument types', () => {
    const add = 'function add(a: number, b: number): number { return a + b; }\n';
    expectOnlyError(`${add}function main(): void { console.log(add(1)); }`, 'E0205', /function `add` expects 2 arguments, found 1/);
    expectOnlyError(`${add}function main(): void { console.log(add(1, 2, 3)); }`, 'E0205', /function `add` expects 2 arguments, found 3/);
    expectOnlyError(
      `${add}function main(): void { console.log(add(1, "two")); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects unknown functions, calls through variables, and non-named callees', () => {
    expectOnlyError('function main(): void { console.log(missing(1)); }', 'E0200', /unknown function `missing`/);
    expectOnlyError(
      'function f(): number { return 1; } function main(): void { const f = 1; console.log(f()); }',
      'E0206',
      /`f` is not a function/,
    );
    expectOnlyError('function main(): void { (1)(); }', 'E0206', /is not a function/);
  });

  it('rejects using functions and types as values', () => {
    expectOnlyError(
      'function id<T>(x: T): T { return x; } function main(): void { const f = id; console.log(f(1)); }',
      'E0226',
      /generic function `id` cannot be used as a value/,
    );
    expectOnlyError(
      `${POINT}function main(): void { console.log(Point); }`,
      'E0226',
      /type `Point` is not a value/,
    );
  });

  it('type-checks function values and calls through them', () => {
    const DOUBLE = 'function double(x: number): number { return x * 2; }\n';
    expectOnlyError(
      `${DOUBLE}function main(): void { const f: (string) => number = double; console.log(f("a")); }`,
      'E0201',
      /expected `\(string\) => number`, found `\(number\) => number`/,
    );
    expectOnlyError(
      `${DOUBLE}function main(): void { const f: (number) => number = double; console.log(f(1, 2)); }`,
      'E0205',
      /function `f` expects 1 argument, found 2/,
    );
    expectOnlyError(
      `${DOUBLE}function main(): void { const f: (number) => number = double; console.log(f("x")); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'function main(): void { const n: number = 3; console.log(n(1)); }',
      'E0206',
      /`n` is not a function/,
    );
  });

  it('restricts closures to capturing immutable bindings', () => {
    expectOnlyError(
      'function main(): void { let n: number = 0; const f = (): number => n; console.log(f()); n = 1; }',
      'E0232',
      /closure cannot capture mutable binding `n`/,
    );
    expectOnlyError(
      'function main(): void { let n: number = 0; const f = (): void => { n = 1; }; f(); console.log(n); }',
      'E0232',
      /closure cannot capture mutable binding `n`/,
    );
    expectOnlyError(
      'function main(): void { for (let i = 0; i < 2; i++) { const g = (): number => i; console.log(g()); } }',
      'E0232',
      /closure cannot capture mutable binding `i`/,
    );
  });

  it('checks arrow function signatures and bodies', () => {
    expectOnlyError(
      'function main(): void { const f = (x: number): number => { if (x > 0) { return 1; } }; console.log(f(1)); }',
      'E0211',
      /arrow function must return a value of type `number` on all paths/,
    );
    expectOnlyError(
      'function main(): void { const f = (x: number): string => x; console.log(f(1)); }',
      'E0201',
      /expected `string`, found `number`/,
    );
    expectOnlyError(
      'function main(): void { const f = (x: number) => x; console.log(f(1)); }',
      'E0100',
      /expected `:` and a return type for the arrow function/,
    );
  });

  it('rejects calling a type or enum as a function', () => {
    expectOnlyError(
      `${POINT}function main(): void { const p = Point(1, 2); console.log(p); }`,
      'E0226',
      /type `Point` is not callable/,
    );
    expectOnlyError(
      `${COLOR}function main(): void { const c = Color(1); console.log(c); }`,
      'E0226',
      /enum `Color` is not callable/,
    );
  });

  it('detects missing returns on all paths', () => {
    expectOnlyError(
      'function f(): number { } function main(): void { console.log(f()); }',
      'E0211',
      /function `f` must return a value of type `number` on all paths/,
    );
    expectOnlyError(
      'function f(c: boolean): number { if (c) { return 1; } } function main(): void { console.log(f(true)); }',
      'E0211',
      /function `f` must return a value of type `number` on all paths/,
    );
    compileOk(`
      function a(c: boolean): number {
        if (c) { return 1; } else { return 2; }
      }
      function b(c: boolean): number {
        if (c) { return 1; }
        return 2;
      }
      function c(): number { panic("boom"); }
      function main(): void {
        console.log(a(true));
        console.log(b(false));
        console.log(c());
      }
    `);
  });

  it('checks explicit return statements', () => {
    expectOnlyError(
      'function f(): number { return "x"; } function main(): void { console.log(f()); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'function f(): number { return; } function main(): void { console.log(f()); }',
      'E0201',
      /missing return value: expected `number`/,
    );
    expectOnlyError(
      'function f(): void { return 1; } function main(): void { f(); }',
      'E0201',
      /cannot return a value from a function that returns `void`/,
    );
  });

  it('rejects duplicate functions and duplicate parameters', () => {
    expectOnlyError('function f(): void {} function f(): void {} function main(): void {}', 'E0216', /duplicate function `f`/);
    expectOnlyError(
      'function f(x: number, x: number): number { return x; } function main(): void { console.log(f(1, 2)); }',
      'E0216',
      /`x` is already declared in this scope/,
    );
  });

  it('requires a valid main function', () => {
    expectOnlyError('function helper(): void {}', 'E0217', /program must define `function main\(\)`/);
    expectOnlyError('', 'E0217', /program must define `function main\(\)`/);
    expectOnlyError('function main(x: number): void {}', 'E0217', /`main` cannot take parameters/);
    expectOnlyError('function main(): number { return 1; }', 'E0217', /`main` must return `void`/);
  });

  it('rejects unknown types, duplicate types, and empty declarations', () => {
    expectOnlyError('function f(x: Missing): void {} function main(): void {}', 'E0202', /unknown type `Missing`/);
    expectOnlyError(
      'type A = { x: number }; enum A { X } function main(): void {}',
      'E0216',
      /duplicate type declaration `A`/,
    );
    expectOnlyError('type Empty = {}; function main(): void {}', 'E0224', /type `Empty` must declare at least one field/);
    expectOnlyError('enum Empty {} function main(): void {}', 'E0224', /enum `Empty` must declare at least one variant/);
  });

  it('reserves builtin names in every value namespace', () => {
    expectOnlyError('function panic(x: number): void {} function main(): void {}', 'E0225', /`panic` is a builtin/);
    expectOnlyError('function f(panic: number): void {} function main(): void { f(1); }', 'E0225', /`panic` is a builtin/);
    expectOnlyError(
      `enum E { A(number), B }
       function f(e: E): void {
         match (e) { E.A(panic) => console.log("a"), E.B => console.log("b") };
       }
       function main(): void { f(E.A(1)); }`,
      'E0225',
      /`panic` is a builtin/,
    );
  });

  it('restricts void to function return types and rejects binding void values', () => {
    expectOnlyError('function main(): void { const x: void = 1; }', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('function f(x: void): void {} function main(): void {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('type S = { x: void }; function main(): void {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('enum E { A(void) } function main(): void {}', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('function f(): void[] { panic("x"); } function main(): void { f(); }', 'E0223', /`void` is only allowed as a function return type/);
    expectOnlyError('function main(): void { const x = console.log("hi"); }', 'E0223', /cannot bind a `void` value to `x`/);
    expectOnlyError(
      'function main(): void { let x = 1; x = console.log("hi"); }',
      'E0201',
      /expected `number`, found `void`/,
    );
  });
});

describe('checker: object types and type aliases', () => {
  it('reports missing, duplicate, and unknown fields in object literals checked against a type', () => {
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: 1 }; console.log(p.x); }`,
      'E0208',
      /missing field `y` in `Point` literal/,
    );
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: 1, x: 2, y: 3 }; console.log(p.x); }`,
      'E0208',
      /field `x` is specified more than once/,
    );
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: 1, y: 2, z: 3 }; console.log(p.x); }`,
      'E0207',
      /type `Point` has no field `z`/,
    );
  });

  it('type-checks object literal field values', () => {
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: "a", y: 2 }; console.log(p.x); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('supports forward references between object type aliases', () => {
    compileOk(`
      type Outer = { inner: Inner };
      type Inner = { value: number };
      function main(): void {
        const outer: Outer = { inner: { value: 1 } };
        console.log(outer.inner.value);
      }
    `);
  });

  it('rejects unknown, duplicate, empty, and recursive type aliases', () => {
    expectOnlyError(
      'function main(): void { const p: Nope = { x: 1 }; }',
      'E0202',
      /unknown type `Nope`/,
    );
    expectOnlyError(
      'type S = { x: number, x: string }; function main(): void {}',
      'E0216',
      /duplicate field `x` in type `S`/,
    );
    expectOnlyError(
      'type Empty = {}; function main(): void {}',
      'E0224',
      /type `Empty` must declare at least one field/,
    );
    expectOnlyError(
      'type Node = { next: Node }; function main(): void {}',
      'E0227',
      /recursive type alias `Node` is not supported/,
    );
  });

  it('checks structural object assignability and excess fields', () => {
    expectOnlyError(
      `${POINT}function take(p: Point): void { console.log(p.x); }
       function main(): void {
         const p = { x: 1, y: 2, z: 3 };
         take(p);
       }`,
      'E0201',
      /expected `Point`, found `\{ x: number, y: number, z: number \}`/,
    );
    expectOnlyError(
      `${POINT}function take(p: Point): void { console.log(p.x); }
       function main(): void { take({ x: 1, y: 2, z: 3 }); }`,
      'E0207',
      /type `Point` has no field `z`/,
    );
  });

  it('checks field access and read-only array length', () => {
    expectOnlyError(
      `${POINT}function main(): void { const p: Point = { x: 1, y: 2 }; console.log(p.z); }`,
      'E0207',
      /type `Point` has no field `z`/,
    );
    expectOnlyError('function main(): void { const n = 1; console.log(n.x); }', 'E0219', /type `number` has no fields/);
    expectOnlyError('function main(): void { const a = [1]; console.log(a.foo); }', 'E0207', /arrays have no field `foo`/);
    expectOnlyError(
      'function main(): void { let a = [1]; a.length = 2; console.log(a[0]); }',
      'E0220',
      /cannot assign to an array's `length`/,
    );
  });
});

describe('checker: enums and match', () => {
  it('checks enum construction, variants, and arity', () => {
    expectOnlyError('function main(): void { const x = Nope.A(1); console.log(x); }', 'E0200', /unknown enum `Nope`/);
    expectOnlyError(`${SHAPE}function main(): void { const x = Shape.Triangle(1); console.log(x); }`, 'E0221', /enum `Shape` has no variant `Triangle`/);
    expectOnlyError(`${SHAPE}function main(): void { const x = Shape.Point(); console.log(x); }`, 'E0205', /unit variant `Shape.Point` takes no arguments/);
    expectOnlyError(`${SHAPE}function main(): void { const x = Shape.Circle; console.log(x); }`, 'E0205', /variant `Shape.Circle` expects 1 argument, found 0/);
    expectOnlyError(`${SHAPE}function main(): void { const x = Shape.Circle(1, 2); console.log(x); }`, 'E0205', /variant `Shape.Circle` expects 1 argument, found 2/);
    expectOnlyError(`${SHAPE}function main(): void { const x = Shape.Circle("big"); }`, 'E0201', /expected `number`, found `string`/);
  });

  it('rejects unit variants used as values, duplicate variants, and empty enums', () => {
    expectOnlyError(
      `${SHAPE}function main(): void { console.log(Shape); }`,
      'E0226',
      /enum `Shape` cannot be used as a value/,
    );
    expectOnlyError('enum E { A, A } function main(): void {}', 'E0216', /duplicate variant `A` in enum `E`/);
    expectOnlyError('enum Empty {} function main(): void {}', 'E0224', /enum `Empty` must declare at least one variant/);
  });

  it('requires exhaustive matches', () => {
    const error = expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const s = match (c) { Color.Red => "r", Color.Green => "g" };
        console.log(s);
      }`,
      'E0212',
      /non-exhaustive match: missing `Color.Blue`/,
    );
    expect(error.notes?.[0]).toMatch(/wildcard/);
  });

  it('accepts exhaustive matches with wildcard and placeholder bindings', () => {
    compileOk(`
      ${SHAPE}
      function label(shape: Shape): string {
        return match (shape) {
          Shape.Circle(_) => "circle",
          Shape.Rect(_, _) => "rectangle",
          Shape.Point => "point",
        };
      }
      function other(shape: Shape): string {
        return match (shape) {
          Shape.Rect(_, _) => "rectangle",
          _ => "other",
        };
      }
      function main(): void {
        console.log(label(Shape.Circle(1)));
        console.log(other(Shape.Point));
      }
    `);
  });

  it('rejects duplicate arms and arms after a wildcard', () => {
    expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const s = match (c) {
          Color.Red => "r",
          Color.Red => "r2",
          Color.Green => "g",
          Color.Blue => "b",
        };
        console.log(s);
      }`,
      'E0213',
      /unreachable match arm: variant `Color.Red` is already covered/,
    );
    expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const s = match (c) { _ => "x", Color.Red => "r" };
        console.log(s);
      }`,
      'E0213',
      /unreachable match arm: `_` already covers every value/,
    );
    expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const s = match (c) { _ => "x", _ => "y" };
        console.log(s);
      }`,
      'E0213',
      /unreachable match arm: `_` already covers every value/,
    );
  });

  it('checks pattern enum names, variant names, and payload arity', () => {
    expectOnlyError(
      `enum A { X }
       enum B { Y }
       function main(): void {
         const a = A.X;
         const n = match (a) { B.Y => 1, _ => 2 };
         console.log(n);
       }`,
      'E0218',
      /pattern matches enum `B`, but the scrutinee has type `A`/,
    );
    expectOnlyError(
      `enum A { X }
       function main(): void {
         const a = A.X;
         const n = match (a) { A.Z => 1, A.X => 2 };
         console.log(n);
       }`,
      'E0221',
      /enum `A` has no variant `Z`/,
    );
    expectOnlyError(
      `${SHAPE}function main(): void {
        const s = Shape.Circle(1);
        const n = match (s) {
          Shape.Circle(a, b) => 1,
          Shape.Rect(w, h) => 2,
          Shape.Point => 3,
        };
        console.log(n);
      }`,
      'E0218',
      /variant `Shape.Circle` has 1 payload field, but the pattern binds 2/,
    );
    expectOnlyError(
      `${SHAPE}function main(): void {
        const s = Shape.Point;
        const n = match (s) {
          Shape.Circle(a) => 1,
          Shape.Rect(w, h) => 2,
          Shape.Point(x) => 3,
        };
        console.log(n);
      }`,
      'E0218',
      /unit variant `Shape.Point` binds no payload/,
    );
  });

  it('rejects duplicate pattern binding names', () => {
    expectOnlyError(
      `enum Pair { Both(number, number) }
       function main(): void {
         const p = Pair.Both(1, 2);
         const n = match (p) { Pair.Both(x, x) => x };
         console.log(n);
       }`,
      'E0216',
      /`x` is already declared in this scope/,
    );
  });

  it('rejects matching non-enum values and incompatible arm types', () => {
    expectOnlyError(
      'function main(): void { const x = (n: number): number => n; const y = match (x) { _ => 0 }; console.log(y); }',
      'E0218',
      /`match` requires an enum, `boolean`, `number`, `string`, object, or array value, found `\(number\) => number`/,
    );
    expectOnlyError(
      `${COLOR}function main(): void {
        const c = Color.Red;
        const s = match (c) {
          Color.Red => 1,
          Color.Green => "g",
          Color.Blue => 3,
        };
        console.log(s);
      }`,
      'E0201',
      /`match` arms have incompatible types: expected `number`, found `string`/,
    );
  });

  it('allows never-typed arms to coerce to the common arm type', () => {
    const result = compileOk(`
      enum Status { Ok(number), Failed }
      function unwrap(status: Status): number {
        return match (status) {
          Status.Ok(value) => value,
          Status.Failed => panic("failed"),
        };
      }
      function main(): void {
        console.log(unwrap(Status.Ok(5)));
      }
    `);
    expect(errorsOf(result.diagnostics)).toEqual([]);
  });
});

describe('checker: arrays, loops, and conditionals', () => {
  it('requires a type for empty array literals without context', () => {
    expectOnlyError(
      'function main(): void { const xs = []; }',
      'E0222',
      /cannot infer the element type of an empty array literal/,
    );
  });

  it('rejects mixed array element types', () => {
    expectOnlyError(
      'function main(): void { const xs = [1, "a"]; }',
      'E0201',
      /array elements have incompatible types: expected `number`, found `string`/,
    );
  });

  it('checks indexing operand types', () => {
    expectOnlyError('function main(): void { const x = 1; const y = x[0]; console.log(y); }', 'E0214', /only arrays can be indexed, found `number`/);
    expectOnlyError('function main(): void { const xs = [1, 2]; const y = xs["0"]; console.log(y); }', 'E0201', /expected `number`, found `string`/);
    expectOnlyError('function main(): void { const xs = [1, 2]; const y: string = xs[0]; console.log(y); }', 'E0201', /expected `string`, found `number`/);
  });

  it('checks for-of iterables and C-style for conditions', () => {
    expectOnlyError(
      'function main(): void { for (const x of 1) { console.log(x); } }',
      'E0214',
      /`for...of` loops iterate over arrays, found `number`/,
    );
    expectOnlyError(
      'function main(): void { for (let i = 0; i; i++) { console.log(i); } }',
      'E0201',
      /expected `boolean`, found `number`/,
    );
    compileOk(`
      function main(): void {
        for (const item of ["a", "b"]) {
          console.log(item + "!");
        }
      }
    `);
  });

  it('rejects break and continue outside loops', () => {
    expectOnlyError('function main(): void { break; }', 'E0215', /`break` can only be used inside a loop/);
    expectOnlyError('function main(): void { continue; }', 'E0215', /`continue` can only be used inside a loop/);
  });

  it('checks conditional expression branch types', () => {
    expectOnlyError(
      'function main(): void { const x = true ? 1 : "a"; console.log(x); }',
      'E0201',
      /conditional branches have incompatible types: `number` and `string`/,
    );
    expectOnlyError(
      'function main(): void { const x: number = true ? "a" : 2; console.log(x); }',
      'E0201',
      /expected `number`, found `string`/,
    );
    expectOnlyError(
      'function main(): void { const x: number = true ? 1 : console.log("a"); console.log(x); }',
      'E0201',
      /expected `number`, found `void`/,
    );
    compileOk(`
      function main(): void {
        const x = true ? 1 : panic("never");
        const y: number = false ? panic("never") : 2;
        console.log(x);
        console.log(y);
      }
    `);
  });
});

describe('checker: warnings', () => {
  it('warns about unused variables, parameters, loop variables, and pattern bindings', () => {
    const unusedVariable = warningsFor('function main(): void { const x = 1; }');
    expect(unusedVariable).toHaveLength(1);
    expect(unusedVariable[0]).toMatchObject({ code: 'W0301', severity: 'warning', message: 'unused variable `x`' });

    const unusedParameter = warningsFor('function f(x: number): number { return 1; } function main(): void { console.log(f(0)); }');
    expect(unusedParameter).toHaveLength(1);
    expect(unusedParameter[0]).toMatchObject({ code: 'W0301', message: 'unused parameter `x`' });

    const unusedLoop = warningsFor('function main(): void { for (const item of [1, 2]) { console.log("y"); } }');
    expect(unusedLoop.map((warning) => warning.message)).toEqual(['unused loop variable `item`']);

    const unusedBinding = warningsFor(`
      enum E { A(number), B }
      function main(): void {
        const e = E.A(5);
        match (e) { E.A(x) => console.log("a"), E.B => console.log("b") };
      }
    `);
    expect(unusedBinding.map((warning) => warning.message)).toEqual(['unused pattern binding `x`']);
  });

  it('suppresses unused-variable warnings for underscore-prefixed names', () => {
    expect(warningsFor('function main(): void { const _x = 1; }')).toEqual([]);
    expect(warningsFor('function f(_x: number): number { return 1; } function main(): void { console.log(f(0)); }')).toEqual([]);
    expect(warningsFor('function main(): void { for (const _item of [1, 2]) { console.log("y"); } }')).toEqual([]);
  });

  it('warns about let bindings that are never reassigned and suggests const', () => {
    const unusedMut = warningsFor('function main(): void { let x = 1; console.log(x); }');
    expect(unusedMut).toHaveLength(1);
    expect(unusedMut[0]).toMatchObject({
      code: 'W0302',
      message: 'variable `x` is declared with `let` but never reassigned',
    });
    expect(unusedMut[0]?.notes?.[0]).toBe('use `const` instead');

    expect(warningsFor('function main(): void { let x = 1; x = 2; console.log(x); }')).toEqual([]);
    expect(warningsFor('function main(): void { let x = 1; x += 2; console.log(x); }')).toEqual([]);
    expect(warningsFor('function main(): void { let x = 1; x++; console.log(x); }')).toEqual([]);
    expect(warningsFor('function main(): void { let p = { x: 1 }; p.x = 2; console.log(p.x); }')).toEqual([]);
    expect(warningsFor('function main(): void { let a = [1]; a[0] = 2; console.log(a[0]); }')).toEqual([]);
  });

  it('warns about unreachable statements after diverging code', () => {
    const afterReturn = warningsFor('function main(): void { return; console.log("x"); }');
    expect(afterReturn.map((warning) => warning.code)).toEqual(['W0303']);

    const afterPanic = warningsFor('function main(): void { panic("x"); console.log("after"); }');
    expect(afterPanic.map((warning) => warning.code)).toEqual(['W0303']);

    expect(
      warningsFor(`
        function f(c: boolean): number {
          if (c) { return 1; } else { return 2; }
        }
        function main(): void { console.log(f(true)); }
      `),
    ).toEqual([]);
  });

  it('denyWarnings blocks code generation without turning warnings into errors', () => {
    const source = 'function main(): void { let x = 1; console.log(x); }';
    const denied = compileFails(source, { denyWarnings: true });
    expect(errorsOf(denied.diagnostics)).toEqual([]);
    expect(warningsOf(denied.diagnostics).map((warning) => warning.code)).toEqual(['W0302']);

    const normal = compile(source, { fileName: 'test.tied' });
    expect(normal.code).not.toBeNull();
    expect(warningsOf(normal.diagnostics).map((warning) => warning.code)).toEqual(['W0302']);
  });
});

describe('checker: generics', () => {
  const OPTION = `enum Option<T> { Some(T), None }\n`;
  const RESULT = `enum Result<T, E> { Ok(T), Err(E) }\n`;

  it('infers generic function type arguments, accepts explicit overrides, and propagates expected types', () => {
    compileOk(`
      ${OPTION}
      function identity<T>(value: T): T {
        return value;
      }

      function wrap<T>(value: T): Option<T> {
        return Option.Some(value);
      }

      function none<T>(): Option<T> {
        return Option.None;
      }

      function nested<T>(value: T): Option<Option<T>> {
        return wrap(wrap(value));
      }

      function main(): void {
        const n = identity(1);
        const s = identity<string>("hi");
        const opt = wrap(n);
        const empty: Option<string> = none();
        const explicit = none<number>();
        const deep = nested(n);
        console.log(n);
        console.log(s);
        console.log(match (opt) { Option.Some(value) => value, Option.None => 0 });
        console.log(match (empty) { Option.Some(value) => value, Option.None => "none" });
        console.log(match (explicit) { Option.Some(value) => value, Option.None => 0 });
        console.log(match (deep) {
          Option.Some(inner) => match (inner) {
            Option.Some(value) => value,
            Option.None => 0,
          },
          Option.None => 0,
        });
      }
    `);
  });

  it('checks generic enum constructors, payload bindings, and expected-type inference', () => {
    compileOk(`
      ${OPTION}
      ${RESULT}
      function main(): void {
        const inferred = Option.Some("value");
        const annotatedEmpty: Option<number> = Option.None;
        const explicit = Option.Some<number>(7);
        const ok: Result<number, string> = Result.Ok(3);
        const err: Result<number, string> = Result.Err("bad");
        const explicitErr = Result.Err<number, string>("bad");
        const items: Option<number>[] = [Option.Some(1), Option.None];
        for (const item of items) {
          console.log(match (item) { Option.Some(value) => value, Option.None => 0 });
        }
        console.log(match (inferred) { Option.Some(value) => value, Option.None => "none" });
        console.log(match (annotatedEmpty) { Option.Some(value) => value, Option.None => 0 });
        console.log(match (explicit) { Option.Some(value) => value, Option.None => 0 });
        console.log(match (ok) { Result.Ok(value) => value, Result.Err(_) => 0 });
        console.log(match (err) { Result.Ok(_) => "none", Result.Err(message) => message });
        console.log(match (explicitErr) { Result.Ok(_) => "none", Result.Err(message) => message });
      }
    `);
  });

  it('substitutes generic payload types in match bindings', () => {
    expectOnlyError(
      `${OPTION}
      function bad(value: Option<string>): number {
        return match (value) {
          Option.Some(text) => text,
          Option.None => 0,
        };
      }
      function main(): void { console.log(bad(Option.Some("x"))); }`,
      'E0201',
      /expected `number`, found `string`/,
    );

    expectOnlyError(
      `${OPTION}
      function missing(value: Option<number>): number {
        return match (value) {
          Option.Some(inner) => inner,
        };
      }
      function main(): void { console.log(missing(Option.Some(1))); }`,
      'E0212',
      /non-exhaustive match: missing `Option\.None`/,
    );
  });

  it('supports generic object aliases in annotations, literals, and function signatures', () => {
    compileOk(`
      ${OPTION}
      type Pair<A, B> = { first: A, second: B };
      type Wrapped<T> = { inner: T };

      function swap<A, B>(pair: Pair<A, B>): Pair<B, A> {
        return { first: pair.second, second: pair.first };
      }

      function wrapPair<A, B>(pair: Pair<A, B>): Wrapped<Pair<A, B>> {
        return { inner: pair };
      }

      function main(): void {
        const pair: Pair<number, string> = { first: 1, second: "one" };
        const swapped: Pair<string, number> = swap(pair);
        const wrapped = wrapPair(pair);
        console.log(swapped.first);
        console.log(swapped.second);
        console.log(wrapped.inner.first);
        console.log(match (Option.Some(swapped)) {
          Option.Some(value) => value.second,
          Option.None => 0,
        });
      }
    `);

    expectOnlyError(
      `type Pair<A, B> = { first: A, second: B };
      function main(): void {
        const pair: Pair<number, string> = { first: 1, second: 2 };
        console.log(pair.first);
      }`,
      'E0201',
      /expected `string`, found `number`/,
    );

    expectOnlyError(
      `type Pair<A, B> = { first: A, second: B };
      function swap<A, B>(pair: Pair<A, B>): Pair<B, A> {
        return { first: pair.second, second: pair.first };
      }
      function main(): void {
        const pair: Pair<number, string> = { first: 1, second: "one" };
        const swapped = swap(pair);
        const bad: Pair<number, number> = swapped;
        console.log(bad.first);
      }`,
      'E0201',
      /expected `Pair<number, number>`, found `Pair<string, number>`/,
    );
  });

  it('supports recursive generic enums and infers type parameters across arguments', () => {
    compileOk(`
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

      function main(): void {
        const values = prepend(1, prepend(2, List.Nil));
        const annotated: List<number> = List.Cons(3, List.Nil);
        const joined = prepend("a", List.Nil);
        console.log(sum(values));
        console.log(sum(annotated));
        console.log(match (joined) {
          List.Cons(head, _) => head,
          List.Nil => "",
        });
      }
    `);

    expectOnlyError(
      `enum List<T> { Cons(T, List<T>), Nil }
      function bad(values: List<string>): number {
        return match (values) {
          List.Cons(head, _) => head,
          List.Nil => 0,
        };
      }
      function main(): void { console.log(bad(List.Nil)); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('checks generic function bodies strictly against type parameters', () => {
    expectOnlyError(
      `function addOne<T>(value: T): T { return value + 1; }
      function main(): void { console.log(addOne(1)); }`,
      'E0209',
      /operator `\+` is not defined for `T` and `number`/,
    );

    expectOnlyError(
      `function first<T>(value: T): number { return value; }
      function main(): void { console.log(first(1)); }`,
      'E0201',
      /expected `number`, found `T`/,
    );
  });

  it('rejects missing inference and conflicting type arguments with targeted diagnostics', () => {
    expectOnlyError(
      `${OPTION}
      function main(): void {
        const value = Option.None;
      }`,
      'E0229',
      /cannot infer type argument `T` for enum variant `Option\.None`/,
    );

    expectOnlyError(
      `${OPTION}
      function none<T>(): Option<T> { return Option.None; }
      function main(): void {
        const value = none();
      }`,
      'E0229',
      /cannot infer type argument `T` for function `none`/,
    );

    expectOnlyError(
      `enum Phantom<T> { Tagged(number) }
      function main(): void {
        const value = Phantom.Tagged(1);
      }`,
      'E0229',
      /cannot infer type argument `T` for enum variant `Phantom\.Tagged`/,
    );

    expectOnlyError(
      `type Same<T> = { a: T, b: T };
      function pick<T>(pair: Same<T>): T { return pair.a; }
      function main(): void {
        const value = pick({ a: 1, b: "x" });
        console.log(value);
      }`,
      'E0229',
      /conflicting types for type parameter `T`: `number` and `string`/,
    );

    expectOnlyError(
      `function pair<T>(a: T, b: T): T { return a; }
      function main(): void { console.log(pair(1, "x")); }`,
      'E0201',
      /expected `number`, found `string`/,
    );
  });

  it('rejects wrong type argument counts and explicit type arguments on non-generic declarations', () => {
    expectOnlyError(
      `${OPTION}
      function main(): void {
        const value: Option = Option.Some(1);
      }`,
      'E0228',
      /type `Option` expects 1 type argument, found 0/,
    );

    expectOnlyError(
      `${OPTION}
      function main(): void {
        const value = Option.Some<number, string>(1);
      }`,
      'E0228',
      /enum `Option` expects 1 type argument, found 2/,
    );

    expectOnlyError(
      `function identity<T>(value: T): T { return value; }
      function main(): void { console.log(identity<number, string>(1)); }`,
      'E0228',
      /function `identity` expects 1 type argument, found 2/,
    );

    expectOnlyError(
      `type Box = { value: number };
      function take(box: Box<number>): void { console.log(box.value); }
      function main(): void { take({ value: 1 }); }`,
      'E0228',
      /type `Box` expects no type arguments, found 1/,
    );

    expectOnlyError(
      `function take<T>(value: T<number>): void { console.log(1); }
      function main(): void { take(1); }`,
      'E0228',
      /type parameter `T` expects no type arguments, found 1/,
    );

    expectOnlyError(
      `function take(value: number<string>): void { console.log(value); }
      function main(): void { take(1); }`,
      'E0228',
      /type `number` expects no type arguments, found 1/,
    );

    expectOnlyError(
      `function identity(x: number): number { return x; }
      function main(): void { console.log(identity<number>(1)); }`,
      'E0231',
      /function `identity` is not generic/,
    );

    expectOnlyError(
      `function main(): void { console.log<number>(1); }`,
      'E0231',
      /builtin `console.log` is not generic/,
    );

    expectOnlyError(
      `enum Box { Full(number) }
      function main(): void {
        const value = Box.Full<number>(1);
        console.log(match (value) { Box.Full(inner) => inner });
      }`,
      'E0231',
      /enum `Box` is not generic/,
    );
  });

  it('rejects invalid type parameter declarations and generic main', () => {
    expectOnlyError(
      `function bad<number>(value: number): number { return value; }
      function main(): void { console.log(bad(1)); }`,
      'E0230',
      /type parameter `number` cannot use a built-in type name/,
    );

    expectOnlyError(
      `type Pair<A, A> = { first: A };
      function main(): void {
        const pair: Pair<number> = { first: 1 };
        console.log(pair.first);
      }`,
      'E0216',
      /duplicate type parameter `A` in type `Pair`/,
    );

    expectOnlyError(
      `function main<T>(): void {}`,
      'E0217',
      /`main` cannot declare type parameters/,
    );
  });

  it('rejects recursive generic type aliases', () => {
    expectOnlyError(
      `type Loop<T> = { value: T, next: Loop<T> };
      function main(): void {}`,
      'E0227',
      /recursive type alias `Loop` is not supported/,
    );
  });

  it('reports unknown types in explicit call type arguments', () => {
    expectOnlyError(
      `function identity<T>(value: T): T { return value; }
      function main(): void { console.log(identity<Missing>(1)); }`,
      'E0202',
      /unknown type `Missing`/,
    );
  });
});

describe('checker: snapshot test for mutable updates', () => {
  it('does not mark let bindings as unused or needlessly mutable when they are used and mutated', () => {
    const result = compileOk(`
      function main(): void {
        let total = 0;
        for (let i = 0; i < 4; i++) {
          total += i;
        }
        console.log(total);
      }
    `);
    expect(result.diagnostics).toEqual([]);
  });
});

describe('checker: forbids nested variable shadowing (E0239)', () => {
  it('rejects shadowing in blocks, if branches, and arrows', () => {
    expectOnlyError(
      `function main(): void {
        const x = 1;
        {
          const x = 2;
          console.log(x);
        }
        console.log(x);
      }`,
      'E0239',
      /shadows a binding from an outer scope/,
    );

    expectOnlyError(
      `function main(): void {
        const x = 1;
        const f = (x: number): number => x + 1;
        console.log(f(x));
      }`,
      'E0239',
      /shadows a binding from an outer scope/,
    );
  });
});

