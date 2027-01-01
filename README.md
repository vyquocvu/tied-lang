# TiedScript

**JavaScript's familiar shape, with Rust-style strictness — compiled to plain JavaScript.**

TiedScript keeps the basic JavaScript syntax you already write — `function`,
`let`, `const`, `if/else`, `while`, `for`, `for...of`, ternaries, object and
array literals, `return`, `break`, `continue` — and adds only the parts
JavaScript lacks for safety: static types, immutable-by-default bindings,
strict operators, exhaustive enum matching, all-paths returns, and
bounds-checked arrays.

The compiler core is written in Rust and loaded through a thin Node-API
binding — a Turbopack-inspired split with the compiler in Rust and a small
JavaScript/TypeScript API layer around it. TypeScript consumers still get the
same typed API, strict diagnostics, CLI, and generated JavaScript.

> **JS is freestyle. Tied is first.**  
> TiedScript keeps JavaScript's shape, but correctness comes first: types,
> explicitness, and complete control flow must be known before code runs.

```tied
type Point = { x: number, y: number };

enum Shape {
  Circle(number),
  Rect(number, number),
  Point,
}

function area(shape: Shape): number {
  return match (shape) {
    Shape.Circle(radius) => 3 * radius * radius,
    Shape.Rect(width, height) => width * height,
    Shape.Point => 0,
  };
}

function main(): void {
  let cursor: Point = { x: 1, y: 2 };
  cursor.x += 4;
  console.log(cursor.x);

  const shapes: Shape[] = [Shape.Circle(2), Shape.Rect(3, 4), Shape.Point];
  for (const shape of shapes) {
    console.log(area(shape));
  }

  for (let i = 0; i < 3; i++) {
    console.log(i);
  }
}
```

> TiedScript is Rust-**inspired**, not Rust. It has no ownership or borrow
> checker; see [Limits and non-goals](#limits-and-non-goals).

## Quick start

Requires Node.js 22 or newer.

```sh
npm install
npm run build # builds the TypeScript wrapper/CLI (and native core if needed)

# Run a program from the built CLI
./dist/bin.js run examples/shapes.tied

# Optional: put `tied` on your PATH
npm link
tied run examples/fizzbuzz.tied
```

### Native compiler binary

The compiler core is a Rust N-API addon. Packaged releases include prebuilt
platform binaries (`native/tiedscript_native.<platform>-<arch>.node`), so normal
installs do not require Rust.

- **From a packaged release:** no Rust required.
- **From source / git checkout:** install Rust 1.86+ (Cargo) and run
  `npm run build:native` (or `npm run build`). The postinstall script will
  attempt an automatic source build when no prebuilt binary is present.
- **Supported prebuilt CI targets:** Linux/macOS/Windows (x64 and arm64, per CI
  matrix).

Other useful commands:

```sh
tied check examples/option.tied          # type-check only
tied build examples/hello.tied           # writes examples/hello.js (V8/Node)
node examples/hello.js
tied build examples/hello.tied -o -      # print JavaScript to stdout
tied run examples/hello.tied -- --flag   # arguments after `--` go to Node
tied check examples/shapes.tied --deny-warnings
```

### Native executable target & standalone `tiedc` compiler

TiedScript can compile either to plain JavaScript (for V8 / Node.js) or to a
native executable (via C11 + your system C compiler `cc`/`gcc`/`clang`):

```sh
# Via the Node CLI (`tied`)
tied build examples/shapes.tied --target native -o shapes
./shapes
tied run examples/shapes.tied --target native

# Build and use the standalone Rust compiler binary `tiedc` (no Node.js required)
npm run build:tiedc
./crates/tiedc/target/release/tiedc build examples/shapes.tied -o shapes
./crates/tiedc/target/release/tiedc run examples/shapes.tied
./crates/tiedc/target/release/tiedc eval 'console.log(6 * 7);' --target native
./crates/tiedc/target/release/tiedc fmt examples/shapes.tied --check
./crates/tiedc/target/release/tiedc build examples/shapes.tied --target js -o shapes.mjs
./crates/tiedc/target/release/tiedc build examples/shapes.tied --emit-c -o shapes.c
./crates/tiedc/target/release/tiedc check examples/shapes.tied

# Production JS build flags & interactive commands (`tied`)
tied build examples/shapes.tied --format esm -o shapes.mjs
tied build examples/shapes.tied --minify -o shapes.min.js
tied build examples/modules.tied --emit-modules --format esm -o dist/
tied eval 'const x = 20; console.log(x + 22);'
tied repl
```

### Standard library & v0.9.1 features

- **No nested variable shadowing (`E0239`):** inner scopes cannot shadow bindings from outer scopes.
- **Typed `extern` boundary validation:** JS `extern` return values are validated at runtime against their declared primitive, array, or object shape.
- **`async` / `await` & `Promise<T>`:** checked with `E0240` (`await` outside `async`) and `E0241` (`async` must return `Promise<T>`). Lowered to native V8 `async`/`await`/`Promise` on JS and `TIED_PROMISE` + event-loop drain queue on C11.
- **Dual-target standard library (identical on JS and Native):**
  `std/option` (`isSome`, `isNone`, `unwrapOr`, `map`, `andThen`), `std/result` (`isOk`, `isErr`, `unwrapOr`, `map`, `mapErr`, `andThen`), `std/array` (`isEmpty`, `sum`, `reduce`, `forEach`, `append`, `slice`, `map`, `filter`, `concat`, `reverse`, `find`, `some`, `every`, `flatMap`), `std/string` (`isEmpty`, `repeat`, `join`, `trim`, `startsWith`, `endsWith`, `toUpper`, `toLower`, `len`, `split`, `indexOf`, `replace`, `slice`), `std/math` (`abs`, `min`, `max`, `clamp`, `sign`, `isEven`, `isOdd`), `std/io` (`logLine`, `args`, `readTextFile`), `std/fs` (`exists`, `writeTextFile`, `removeFile`), `std/env` (`getEnv`), `std/time` (`sleep`), `std/async` (`all`, `race`), `std/path` (`join`, `dirname`, `basename`, `extname`), `std/map` (`MapEntry`, `empty`, `size`, `has`, `get`, `set`, `remove`, `keys`, `values`), `std/json` (`JsonValue`, `JsonEntry`, `parseValue`, `stringifyValue`, `stringifyNumber`, `stringifyBool`, `stringifyString`, `parseNumber`, `parseBool`).

During development, `npm run dev -- run examples/hello.tied` runs the CLI from
source without building.

## A short tour

```tied
enum Option<T> {
  Some(T),
  None,
}

function firstPositive(values: number[]): Option<number> {
  for (const value of values) {
    if (value > 0) {
      return Option.Some(value);
    }
  }
  return Option.None;
}

function describe(value: Option<number>): string {
  return match (value) {
    Option.Some(inner) => inner > 10 ? "big" : "small",
    Option.None => "none",
  };
}

function main(): void {
  let values: number[] = [4, 8, 15];
  values[1] = 12;

  const found = firstPositive(values);
  console.log(describe(found));       // big
  console.log(values.length);         // 3

  for (const value of values) {
    console.log(value);
  }
}
```

More runnable programs live in [`examples/`](examples).

## Philosophy

TiedScript's philosophy is **familiar syntax, known-first semantics**:

- **Known types first.** Every value has a type known at compile time. Inference
  is allowed when unambiguous (`const x = 1`); annotations are required at
  boundaries or ambiguity (function parameters, empty arrays, unresolved
  generics).
- **Explicit first.** No implicit coercion, no truthiness, no loose `==`, no
  `null`/`undefined`. Conditions are booleans; absence is modeled with enums.
- **Correctness first.** Exhaustive `match`, all-paths returns, deep `const`
  immutability, and bounds-checked arrays catch bugs before runtime.
- **JS shape, stricter meaning.** Keep JS-readable syntax, but reject ambiguous
  behavior instead of guessing.
- **Small and complete.** No escape hatches (`any`, unchecked casts). Features
  ship only when parser, checker, codegen, diagnostics, tests, and docs agree.

JavaScript lets you write it first and discover problems later. TiedScript makes
it known first — so when it compiles, it means something.

## What “strict” means here

- **JavaScript base syntax.** `function`, `let`, `const`, `if/else`, `while`,
  C-style `for`, `for...of`, ternary `? :`, object/array literals, dot access,
  indexing, `return`, `break`, `continue`, and `++`/`--`.
- **Static types, no escape hatch.** There is no `any`, no `unknown`, no
  implicit conversion, and no truthiness. `1 + "1"`, `if (1) {}`, and
  `1 === "1"` are all compile errors.
- **Strict equality only.** `===` and `!==` are required; loose `==` and `!=`
  are rejected at parse time with an explanation.
- **`const` is deeply immutable.** Reassignment, field writes, element writes,
  and updates through a `const` binding are all errors. Use `let` when a value
  must change.
- **Generics with inference.** Functions, enums, and object type aliases can
  take type parameters. Calls infer type arguments from arguments and expected
  types, with explicit `<...>` arguments as an override. Type arguments are
  erased in generated JavaScript.
- **Exhaustive matching.** A `match` on an enum must cover every variant or end
  with `_`. Duplicate arms and arms after `_` are errors, not warnings.
- **All paths return.** A non-void function must return on every path. Missing
  returns are compile errors.
- **A real `never` type.** `return`, `break`, `continue`, `panic(...)`, and
  every expression whose evaluation diverges have type `never`, which fits any
  expected type.
- **Bounds-checked arrays.** Indexing checks for a non-negative integer index
  and throws a `RangeError` when out of bounds.
- **No `null` or `undefined`.** Absence is modelled with enums, as in Rust's
  `Option`.
- **Strict diagnostics.** Unused bindings, `let` bindings that are never
  reassigned, and unreachable code are warnings; `--deny-warnings` turns
  warnings into a failed build.
- **Strict compiler code.** The lexer, parser, type checker, diagnostics core,
  and code generator are implemented in Rust (`crates/tiedscript_native`). The
  TypeScript wrapper still compiles with `strict`, `noUncheckedIndexedAccess`,
  `exactOptionalPropertyTypes`, `noUnusedLocals`, `noUnusedParameters`,
  `noImplicitReturns`, `noFallthroughCasesInSwitch`, `verbatimModuleSyntax`,
  and friends.

## Language reference

### Program structure

A program is a sequence of top-level declarations:

- `function` — functions
- `type` — object shape aliases
- `enum` — tagged unions

Declarations may appear in any order, so functions can call functions declared
later and mutual recursion works. Every program must define an entry point:

```tied
function main(): void {
  // entry point; no parameters, return type `void` (or omitted)
}
```

The compiler appends a single call to `main` inside the generated output.

Source files use the `.tied` extension. Semicolons are required; there is no
automatic semicolon insertion. Comments are `// line` and `/* block */`; block
comments nest.

Identifiers use ASCII letters, digits, and underscores; they cannot start with
a digit or `__tied`, and cannot be JavaScript reserved words, `console`,
`globalThis`, or `__proto__`. The bare name `_` is a normal identifier outside
match patterns, where it is a wildcard. The builtins `console.log` and `panic` cannot
be declared or shadowed.

### Types

| Type | Syntax | Notes |
|---|---|---|
| number | `number` | IEEE-754 double; no separate integer type |
| string | `string` | double-quoted; escapes `\\ \" \n \r \t \0 \u{...}` |
| boolean | `boolean` | `true` / `false` |
| object shape | `Point`, `Pair<A, B>` | declared with `type Point = { ... };` |
| array | `T[]` | e.g. `number[]`, `Point[][]`; `.length` is read-only |
| enum | `Shape`, `Option<T>` | declared with `enum`; at least one variant |
| type parameter | `T` | declared in `<T, U>` on a function, enum, or type alias |
| void | `void` | only allowed as a function return type |

Numbers can be decimal (`1_000`, `3.14`, `1.5e2`), hexadecimal (`0xff`),
binary (`0b1010`), or octal (`0o17`).

Type parameters are supported on functions, enums, and object type aliases.
Type arguments use angle brackets and nest without special syntax:
`Option<number[]>`, `Pair<Option<string>, Result<number, string>>`. A type
argument list must match the declaration's type parameter count exactly; empty
lists `<>` are rejected. Type parameters are local to their declaration and are
visible in all its type annotations. Generic code is checked once with symbolic
type parameters, so operations that need a concrete type — such as `+` on a
bare `T` — are rejected unless an explicit type flow proves otherwise.

There are no optional types, unions, function types, or `never` annotations.
`never` exists only as an inferred type for diverging expressions. Type aliases
only describe object shapes; primitive aliases are not supported. There are no
trait bounds, higher-kinded types, variance annotations, or specialization.

### Bindings and mutability

```tied
const x = 1;                     // immutable, type inferred as number
const name: string = "Tied";     // immutable, annotated
let total = 0;                   // mutable
total += 1;                      // OK
// x = 2;                        // error: cannot assign to immutable binding `x`
```

- Initializers are required and must produce a value (`void` is rejected).
- Type inference only flows forward from the initializer. An empty array needs
  context: `const xs: number[] = [];`, `return []` in a `number[]` function, or
  a matching parameter type at a call site.
- `const` bindings are fully immutable through that binding. `let` bindings can
  be reassigned and can have their fields/elements updated.
- A `let` binding that is never reassigned triggers a warning suggesting
  `const`.
- Assignments are expressions with type `void`:
  `=`, `+=`, `-=`, `*=`, `/=`, `%=`.
- Compound assignments are defined only for `number` targets and `number`
  right-hand sides. Use `s = s + t` to build strings.
- Assignments can target a variable, an object field, or an array element. The
  root variable must be declared with `let`, and the target's type cannot
  change.
- `++` and `--` work in prefix or postfix form on number variables, fields, and
  array elements. They are **statements, not values**: their type is `void`, so
  `const y = x++;` is a compile error. Use `x += 1` or `const y = x + 1;`.

```tied
type Point = { x: number, y: number };

function main(): void {
  let p: Point = { x: 1, y: 2 };
  p.x += 4;                      // OK
  p.x++;                         // OK
  let xs = [1, 2];
  xs[0] = 9;                     // OK
  xs[1]++;                       // OK

  const q: Point = { x: 0, y: 0 };
  // q.x = 1;                    // error: q is immutable
}
```

### Functions and returns

```tied
function add(a: number, b: number): number {
  return a + b;
}

function max(a: number, b: number): number {
  return a > b ? a : b;
}

function greet(name: string): void {
  console.log("hello " + name);
}
```

- JavaScript `function` declarations with typed parameters and an optional
  return type after the parameter list. Omitting the return type means `void`.
- Every parameter needs a type annotation; argument counts and types are
  checked exactly.
- Functions do not have implicit tail returns. A non-void function must contain
  `return expr;` on every path. `return;` is only valid in a void function.
- `return`, `break`, and `continue` require semicolons.
- Parameters are immutable bindings.
- Functions are not values: they can only be called directly. There are no
  function expressions, arrow functions, closures, methods, default/rest
  parameters, or destructuring.
- `function panic` and shadowing builtin `panic` are rejected. Use
  `console.log(...)` for output.
- Functions may be declared in any order; mutual recursion is supported.

Generic functions declare type parameters after the function name:

```tied
function identity<T>(value: T): T {
  return value;
}

function firstOr<T>(values: T[], fallback: T): T {
  if (values.length === 0) {
    return fallback;
  }
  return values[0];
}

function main(): void {
  const n = identity(1);                 // T inferred as number
  const s = identity<string>("hi");      // explicit type argument
  console.log(firstOr([1, 2], 0));
  console.log(s);
  console.log(n);
}
```

- Type arguments are inferred from argument patterns and from the expected
  result type (variable annotation, argument position, or return type). For
  example, `const empty: Option<number> = Option.None;` supplies `T = number`.
- Explicit type arguments override inference at call sites:
  `identity<number>(1)` and `Option.Some<string>("hi")`.
- A type parameter that cannot be inferred and has no explicit argument is an
  error (`E0229`), as are conflicting inferred types. Use an annotation or an
  explicit type argument.
- Generic function bodies are checked once against the symbolic type
  parameters, not per call. `main` cannot declare type parameters.
- Generic functions and enum constructors are erased in generated JavaScript:
  there is no runtime type argument or reification.

### Function values

Function types are written `(ParamType, ...) => ReturnType`. A non-generic
top-level function can be used as a value: stored in a binding, array, or
object field, passed as an argument, returned, and called through that value.

```tied
function double(x: number): number { return x * 2; }
function apply(f: (number) => number, value: number): number { return f(value); }

function main(): void {
  const f: (number) => number = double;
  const steps: ((number) => number)[] = [double, f];
  console.log(apply(double, 10)); // 20
  console.log(steps[1](4));       // 8
}
```

- Assignability is checked structurally: parameters are contravariant and the
  return type is covariant.
- Generic functions cannot be used as values (`E0226`); call them directly.
- Wrap a function type in parentheses to make an array of it:
  `((number) => number)[]`.
- Calling through a non-function value reports `E0206`; wrong arity reports
  `E0205`.

#### Arrow functions and closures

Arrow functions are fully annotated: every parameter and the return type are
required. The body is either an expression or a block.

```tied
function makeAdder(n: number): (number) => number {
  return (x: number): number => x + n;
}

function main(): void {
  const add = (a: number, b: number): number => a + b;
  const log = (s: string): void => console.log(s);
  const addBase = (x: number): number => {
    if (x > 5) {
      return x + 100;
    }
    return x;
  };
  log("sum");
  console.log(add(1, 2));
  console.log(makeAdder(5)(1));
  console.log(addBase(9));
}
```

- Block bodies must return on every path (`E0211`).
- **Capture rule:** a closure may read bindings from enclosing scopes only when
  they are immutable (`const`, parameters, `for (const ...)`, `match`
  bindings). Capturing a `let` binding is an error (`E0232`); pass the value as
  an argument instead. This keeps closure behavior auditable until a mutation
  model exists (v0.7).
- Arrows compile to plain JavaScript `function` expressions.
- Generic helpers can take function arguments, and type arguments are inferred
  through function-typed parameters (see `examples/closures.tied`).

### Modules

```tied
import { double as twice } from "./math.tied";
function main(): void { console.log(twice(2)); }
```

`export` marks functions, type aliases, and enums public. Std modules:
`std/option`, `std/result`, `std/array`, `std/string`, `std/io` (`logLine`, `args`, `readTextFile`).

### Data modeling, matching, and template literals

```tied
type Profile = { readonly name: string, nick?: string };
```

- **Readonly and optional fields:** writing a `readonly` field is `E0203`.
  Reading an optional field (`field?: T`) without a presence check is `E0237`;
  narrow with `if (has(p.nick))` or match on `{ nick }`.
- **Destructuring:** object (`{ x, y: py }`) and array (`[a, b]`) patterns
  work in `let`/`const`, function/arrow parameters, and `for...of`.
- **Richer `match`:** supports `when` guards, bindings, `boolean`/`number`/`string`
  literals, and nested enum, object, and array patterns. Guarded arms do not
  count toward exhaustiveness (`E0212`).
- **Template literals:** `` `hello ${name}` `` interpolates `string`, `number`,
  or `boolean` expressions (`E0201` otherwise).

### Explicit JavaScript interop (`extern`)

```tied
extern function jsSqrt(x: number): number = "Math.sqrt";
```

`extern function` declares typed bindings to JavaScript functions using
primitives, `void`, arrays, or plain object types (no `any` or TiedScript enums).
Thrown JS exceptions are caught at the boundary and converted to a panic.

### Blocks and statements

Blocks `{ ... }` group statements and create a lexical scope. They do not
produce values. Shadowing is allowed in nested blocks; redeclaring a parameter
or variable in the same scope is an error.

The statements are:

- `const name: Type = expr;` / `let name: Type = expr;`
- `return expr;` / `return;`
- `if (cond) { ... } else if (cond) { ... } else { ... }`
- `while (cond) { ... }`
- `for (init; cond; update) { ... }`
- `for (const item of array) { ... }` / `for (let item of array) { ... }`
- `break;` / `continue;`
- `{ ... }`
- `expr;`
- empty statement `;`

### Values and expressions

Conditional values use JavaScript's ternary operator; `if` is a statement only.

```tied
const sign = n < 0 ? -1 : n === 0 ? 0 : 1;
```

Operator precedence, lowest to highest (same as JavaScript for these
operators):

1. Assignment: `=`, `+=`, `-=`, `*=`, `/=`, `%=` (right-associative)
2. Conditional: `? :` (right-associative)
3. `||`
4. `&&`
5. `===`, `!==`
6. `<`, `<=`, `>`, `>=`
7. `+`, `-`
8. `*`, `/`, `%`
9. Unary `-`, `!`, prefix `++`, `--`
10. Calls, field access, indexing, postfix `++`, `--`

Operator rules are deliberately narrow:

| Operators | Operands | Result |
|---|---|---|
| `+` | two `number`s or two `string`s | same type |
| `-`, `*`, `/`, `%` | two `number`s | `number` |
| `<`, `<=`, `>`, `>=` | two `number`s | `boolean` |
| `===`, `!==` | two primitives of the **same** type (`number`, `string`, or `boolean`) | `boolean` |
| `&&`, `||` | two `boolean`s, short-circuiting | `boolean` |
| `? :` | boolean condition; both branches the same type (or `never`) | that type |
| unary `-` | `number` | `number` |
| unary `!` | `boolean` | `boolean` |
| `++`, `--` | mutable `number` place | `void` |

Equality is not defined for objects, arrays, or enums; compare their primitive
parts explicitly. There is no truthiness: conditions and logical operators
require real `boolean`s.

### Objects and type aliases

```tied
type Point = { x: number, y: number };
type Pair<A, B> = { first: A, second: B };

const origin: Point = { x: 0, y: 0 };
const shifted = { x: origin.x + 1, y: origin.y + 2 };
const labeled: Pair<number, string> = { first: 1, second: "one" };
console.log(shifted.x);
console.log(labeled.second);
```

- `type Name = { field: Type, ... };` declares an object shape. At least one
  field is required, field names are unique, and a trailing comma is allowed.
- A type alias may declare type parameters:
  `type Pair<A, B> = { first: A, second: B };`. Field types are substituted
  when the alias is used with type arguments, and annotations display the
  instantiated arguments (`Pair<number, string>`).
- Type aliases are structural and exact: two object shapes are compatible only
  when they have the same field names and compatible field types. Extra or
  missing fields are errors, not silently ignored.
- Type aliases may reference other aliases (forward references are fine) and
  enums, including with type arguments. Recursive object aliases are not
  supported — generic or not — and produce `E0227`.
- Object literals in a typed context (annotated variable, parameter, return,
  enum payload, conditional branch, and so on) are checked field by field:
  every field exactly once, no unknown fields.
- An object literal without context gets an anonymous structural type inferred
  from its fields, which can later be passed where a matching alias is expected.
- Object literal keys and fields after `.` may be JavaScript keyword names
  such as `type`, `default`, or `class`; `__proto__` is rejected.
- Object literals support `name: value` entries and JavaScript shorthand
  (`{ x, y }`) when the variable name is a valid identifier. There is no
  computed keys, spread, or methods. Empty `{}` is allowed as an inferred empty
  object but cannot be assigned to a non-empty alias.
- Fields are read with `.field`.

### Arrays

```tied
const values = [1, 2, 3];
console.log(values[0]);
console.log(values.length);

let grid: number[][] = [[1, 2], [3, 4]];
grid[1][0] = 9;
```

- Array literals use `[a, b, c]`; trailing commas are allowed.
- Element types must agree; empty arrays need a type from context (`const xs:
  number[] = []`).
- Indexing requires a `number` and checks at runtime that it is a non-negative
  integer within bounds, throwing `RangeError` otherwise.
- `.length` is read-only. Assigning to `length` is an error.
- Arrays are fixed-size in the language; there are no methods (`push`, `map`,
  etc.), spread, slicing, or tuple types.

### Enums and `match`

```tied
enum Shape {
  Circle(number),
  Rect(number, number),
  Point,
}
```

Enums may be generic, and payloads may reference their type parameters:

```tied
enum Option<T> {
  Some(T),
  None,
}

enum List<T> {
  Cons(T, List<T>),
  Nil,
}
```

- Unit variants are written without parentheses: `Shape.Point`, `Option.None`.
- Payload variants take an exact number of typed arguments:
  `Shape.Circle(2)`, `Shape.Rect(3, 4)`, `Option.Some(1)`.
- Generic constructors infer type arguments from payload arguments, from the
  expected type, or accept explicit arguments such as `Option.Some<number>(1)`.
  Unit variants have no payload to infer from, so they need a type from
  context: `const empty: Option<number> = Option.None;`. Missing or conflicting
  inference reports `E0229`.
- Recursive generic enums such as `List<T>` are supported. Matching substitutes
  the scrutinee's type arguments into payload binding types.
- Wrong arity, wrong type-argument counts, wrong argument types, `Shape.Point()`,
  payload variants used without a call (`Shape.Circle`), and unknown
  variants/enums are compile errors.
- Enums cannot be compared with `===` or printed.

`match` is an expression that only accepts enum values. A match is exhaustive
when every variant is covered or a `_` arm is present:

```tied
function area(shape: Shape): number {
  return match (shape) {
    Shape.Circle(radius) => 3 * radius * radius,
    Shape.Rect(width, height) => width * height,
    Shape.Point => 0,
  };
}

function label(shape: Shape): string {
  return match (shape) {
    Shape.Rect(_, _) => "rectangle",
    _ => "other",
  };
}
```

- Syntax: `match (scrutinee) { Pattern => expression, ... }`.
- Patterns are `Enum.Variant`, `Enum.Variant(binding, _, ...)`, or `_`.
- Use `_` inside a payload to ignore that field. Bindings are immutable and
  scoped to their arm. Bindings cannot be redeclared within one pattern.
- Arms are expressions separated by commas; a trailing comma is allowed. Use a
  ternary or a helper function for multi-step logic inside an arm.
- All arms must have the same type, unless an arm diverges (its type is
  `never`). Exhaustive matches with no wildcard are known complete; the
  compiler still emits a defensive throw in the generated JavaScript.

### Control flow

```tied
if (condition) {
  ...
} else if (other) {
  ...
} else {
  ...
}
```

- `if` is a statement; for a value use the ternary operator.
- Conditions require real `boolean`s.
- Braces are required.
- Without `else`, the `if` completes normally; with `else`, an `if` statement
  diverges only when both branches diverge.

```tied
while (countdown > 0) {
  console.log(countdown);
  countdown -= 1;
}
```

```tied
for (let i = 0; i < 3; i++) {
  console.log(i);
}

for (;;) {
  break;
}

for (const item of items) {
  console.log(item);
}

for (let item of items) {
  item += 1;          // loop variable may be reassigned when declared with let
  console.log(item);
}
```

- **C-style `for`**: `init` can be a `let`/`const` declaration, an expression,
  or empty; `cond` is an optional boolean expression; `update` is an optional
  expression. The init binding is scoped to the loop. `continue` still runs the
  update. A complex update expression (for example one containing `match`) is
  lowered so `continue` remains correct.
- **`for...of`**: iterates arrays only, evaluating the iterable once.
  `const` loop bindings are immutable; `let` loop bindings are mutable.
  `for...of` over non-arrays is a compile error.
- `break;` and `continue;` are only valid inside a loop. `return` exits the
  enclosing function.
- There is no `do...while`, `for...in`, labeled statement, `switch`, or
  `try/catch`.

### Builtins

Only two builtins exist. `panic` is reserved and cannot be shadowed or
redeclared; `console.log` is the only supported console call.

```tied
console.log(value)      // value: number | string | boolean; returns void
panic(message)    // message: string; returns never; throws an Error
```

`console.log` writes a line to standard output (maps to JavaScript `console.log`).
`panic` throws; if uncaught, the process exits with a non-zero status.

### Diagnostics

TiedScript prints Rust-style diagnostics:

```text
error[E0201]: expected `number`, found `string`
  --> example.tied:2:21
  |
2 |   const x: number = "hi";
  |                     ^^^^
```

| Codes | Meaning |
|---|---|
| `E0001`–`E0005` | lexical errors: invalid character, unterminated string, bad escape, unterminated comment, bad number |
| `E0100`, `E0101` | syntax error (including loose `==` / `!=`); reserved identifier |
| `E0200`, `E0202` | unknown name/function/enum; unknown type (including an explicit type argument) |
| `E0201` | type mismatch (binding, argument, field, condition, branch, return, operator result, etc.) |
| `E0203` | assignment or update through an immutable (`const`, parameter, loop-const, match) binding |
| `E0205` | wrong number of arguments (functions, builtins, enum variants, unit variant with `()`) |
| `E0206` | invalid call: the callee is not a function value, builtin, or enum variant |
| `E0232` | a closure captures a mutable (`let`) binding |
| `E0233`–`E0236` | modules: import cycle; module not found; missing export; duplicate import name |
| `E0237` | reading or destructuring an optional field without a presence check |
| `E0207`, `E0208`, `E0219` | unknown field/object field; missing/duplicate object literal field; field access on a non-object, non-array |
| `E0209` | operator, compound assignment, or update not defined for the operand types |
| `E0211` | missing return on some path |
| `E0212`, `E0213` | non-exhaustive match; unreachable match arm |
| `E0214` | invalid indexing or `for...of` iterable |
| `E0215` | `break`/`continue` outside a loop |
| `E0216` | duplicate function, type, field, variant, type parameter, parameter, or binding |
| `E0217` | missing or invalid `main` |
| `E0218`, `E0221` | invalid match target/pattern; unknown enum, variant, or non-enum variant path |
| `E0220` | invalid assignment target or read-only `length` |
| `E0222` | empty array literal without a known element type |
| `E0223` | `void` used as a value or outside a return type |
| `E0224` | empty type alias or enum declaration |
| `E0225` | builtin name redeclared or shadowed |
| `E0226` | function/type/enum/builtin used as a value or called incorrectly |
| `E0227` | recursive object type alias |
| `E0228` | wrong number of type arguments on a type, type parameter, enum constructor, or function call |
| `E0229` | missing or conflicting type-argument inference |
| `E0230` | built-in type name used as a type parameter |
| `E0231` | explicit type arguments supplied to a non-generic function, builtin, or enum |

Warnings use `W03xx`:

- `W0301` unused variable, parameter, loop variable, or pattern binding
  (prefix the name with `_` to suppress)
- `W0302` `let` variable never reassigned — use `const` instead
- `W0303` unreachable code after a diverging statement

## CLI

`tied fmt <file.tied> [--check]` formats a file (or verifies formatting).

```text
tied build <file.tied> [-o <out.js>] [--deny-warnings]
tied check <file.tied> [--deny-warnings]
tied run <file.tied> [--deny-warnings] [-- <args>...]
tied --help
tied --version
```

- **`build`** writes `<name>.js` next to the input by default. `-o <path>` /
  `--output <path>` selects another path; `-o -` writes JavaScript to stdout.
  It refuses to overwrite the input file.
- **`check`** reports diagnostics without writing output.
- **`run`** compiles in memory, writes a temporary file, runs it with the same
  Node.js binary, forwards stdio and the exit code, and cleans up.
- **`--deny-warnings`** makes any warning fail the build/check/run with exit
  code 1, even though no error was reported.

Exit codes: `0` success, `1` compilation/I/O/program failure, `2` invalid
command-line usage. Warnings and errors go to stderr; only `-o -` JavaScript,
help, version, and program output go to stdout.

## Compiler API

```ts
import { compile, check, formatDiagnostics } from 'tiedscript';

const source = `
function main(): void {
  console.log("hi");
}
`;

const result = compile(source, { fileName: 'main.tied' });
if (result.code === null) {
  console.error(formatDiagnostics(result.diagnostics, result.sourceFile, true));
} else {
  console.log(result.code);
}

const diagnostics = check(source, { denyWarnings: true });
```

Exports from the package root:

- `compile(source, options?)` → `{ code, diagnostics, program, sourceFile }`.
  `code` is `null` when there are errors, or when `denyWarnings` is true and
  there are warnings. `diagnostics` always contains every error and warning.
- `check(source, options?)` → diagnostics only.
- `formatDiagnostic` / `formatDiagnostics` — Rust-style rendering with optional
  ANSI colors.
- `SourceFile`, `hasErrors`, `hasWarnings`, `VERSION`, and TypeScript types
  (`Diagnostic`, `Severity`, `Span`, `CompileOptions`, `CompileResult`).

## Generated JavaScript

The emitted JavaScript is:

- **Strict-mode, single-file, and dependency-free.** It is wrapped in one IIFE
  so top-level declarations do not leak into the global scope and cannot
  clobber built-ins. It runs in Node.js or a browser `<script>`.
- **JavaScript-shaped.** Functions become `function` declarations, bindings
  become `const`/`let`, `if`/`while`/`for`/`for...of` map to their JavaScript
  counterparts, ternaries and short-circuit expressions stay expressions when
  possible, and object/array literals become plain objects/arrays.
- **Statement-lowered only where needed.** A `match` expression or a ternary
  containing complex branches is lowered into `if`/`else` statements with
  compiler-owned temporaries (`__tied_0`, ...), so native `return`, `break`, and
  `continue` semantics are preserved. A `for` loop whose update expression is
  not inlineable uses a labeled block so `continue` still runs the update.
- **Hygienic.** User identifiers cannot start with `__tied`, and names the
  compiler depends on (`console`, `globalThis`, plus JavaScript reserved words)
  are rejected. Runtime helpers appear only when used (`__tiedPanic`,
  `__tiedIndex`, `__tiedSet`) and access globals through `globalThis`.
- **Readable, not minified, no source maps.** Numbers are normalized, strings
  are JSON-escaped, enums are `{ tag, values }` objects, and object shapes are
  plain objects. Generic type arguments are erased, so `Option<number>` and
  `Option<string>` emit the same tagged representation as non-generic enums.

Example output for `function main(): void { console.log("hi"); }`:

```js
// Generated by TiedScript.

"use strict";

(() => {
  function main() {
    console.log("hi");
  }

  main();
})();
```

## Limits and non-goals

These are deliberate 1.0 boundaries, not hidden surprises:

- **Value semantics, no borrow checking.** Objects and arrays behave like
  values: reading one from an existing binding and storing it elsewhere
  (initializer, assignment, literal element, argument, return) copies it, so
  aliases never observe each other's writes:

  ```tied
  function main(): void {
    let a = [1, 2];
    let b = a;        // b is a copy
    a[0] = 9;
    console.log(b[0]);     // 1
  }
  ```

  See [docs/MEMORY_MODEL.md](docs/MEMORY_MODEL.md).
- **No constrained generics.** Type parameters are unconstrained and erased at
  codegen; there are no traits/bounds, higher-kinded types, variance annotations,
  or specialization.
- **No methods or `this`.** Function types, function values, typed arrow
  functions, and closures over `const` bindings exist (see
  [Function values](#function-values)); closures cannot capture mutable
  (`let`) bindings, and there are no methods, optional/default/rest
  parameters, or overloads.
- **Modules are relative-file bundles or emitted CommonJS modules.**
  `import { a as b } from "./x.tied";` and `export` on functions, types, and
  enums; `tied build` bundles by default and `--emit-modules` emits per-module
  CommonJS files. There is no package resolution.
- **No `null`, `undefined`, optional types, unions, or exceptions in the
  language.** Use enums and optional object fields (`field?: T`); `panic` is
  the only failure mechanism.
- **Standard library and explicit JS interop.** `std/option`, `std/result`,
  `std/array`, `std/string`, `std/io` (`logLine`, `args`, `readTextFile`) are
  ordinary TiedScript. `extern function` provides typed JS interop with a
  boundary panic policy for thrown JS exceptions.
- **`const` is stronger than JavaScript's `const`.** It forbids field/element
  mutation through that binding as well as reassignment.
- **Strict, small JavaScript subset.** No loose equality, single-quoted
  strings, regex literals, spread/rest, default parameters, optional chaining,
  nullish coalescing, `do...while`, `switch`, labels, `try/catch`, or ASI.
  Template literals, destructuring, and `match` are supported.
- **`match` covers enums, primitives, objects, and arrays** with `when` guards
  and nested patterns; exhaustiveness is checked statically.
- **Object shapes are exact and non-recursive.** `readonly` and optional
  (`field?: T`) fields are supported; no index signatures or structural width
  subtyping.
- **`++` and `--` are void-valued** to avoid hidden value reads; use `x += 1`.
- **Only the first syntax error is reported.** Lexer and type-checker
  diagnostics can be multiple.
- **`number` is a double.** There is no integer type, overflow check, or
  divide-by-zero check; `%` follows JavaScript remainder semantics for negative
  numbers.
- **Tooling:** `tied fmt [--check]`, `tied watch`, `tied lsp`, and v3 source
  maps (`tied build --source-map` and `.tied` stack traces in `tied run`). Interactive REPL is available via `tied repl` (still experimental).

## Project layout

```text
crates/tiedscript_native/
  Cargo.toml      N-API addon crate (napi + serde)
  src/lib.rs      N-API exports: lexJson, parseTokensJson, compileJson
  src/lexer.rs    Source text -> tokens + lexical diagnostics
  src/parser.rs   Recursive-descent JavaScript-style parser -> AST
  src/ast.rs      AST node definitions and JSON serialization
  src/types.rs    Type representation (structural object shapes, generics)
  src/checker.rs  Scopes, const/let checking, types, exhaustiveness, warnings
  src/codegen.rs  AST -> JavaScript (native statements + targeted lowering)
  src/compiler.rs compile() / check() pipeline and diagnostic sorting
  src/diagnostics.rs Diagnostic data, severity, notes, sorting
scripts/
  build-native.mjs  cargo build --release + copy addon to native/
native/           Generated native addon (.node); gitignored, built on demand
src/
  native.ts       Loads native/tiedscript_native.node via createRequire
  ast.ts          TypeScript AST type definitions for public/parser APIs
  lexer.ts        Thin wrapper over the Rust lexer
  parser.ts       Thin wrapper over the Rust parser (ParseError)
  compiler.ts     Thin wrapper over the Rust compile pipeline
  diagnostics.ts  SourceFile positions, sorting, Rust-style diagnostic rendering
  cli.ts          CLI implementation (testable with injected IO)
  bin.ts          Executable entry point for `tied`
  index.ts        Public package API
tests/            Lexer, parser, checker, runtime, CLI, diagnostics, examples
examples/         Runnable .tied programs
docs/             Architecture notes
```

## Documentation

- [Usage guide](docs/GUIDE.md) — install, CLI, workflow, API, and common pitfalls
- [Syntax reference](docs/SYNTAX.md) — full v0.3 syntax and language rules
- [Architecture](docs/ARCHITECTURE.md) — compiler pipeline and implementation notes
- [Memory model](docs/MEMORY_MODEL.md), [policy](docs/POLICY.md), [migration](docs/MIGRATION.md), [benchmarks](docs/BENCHMARKS.md), [changelog](CHANGELOG.md)
- [Roadmap](ROADMAP.md) — planned language and tooling work

## Development

To test Tied code on both backends, put zero-argument functions
named `test_*` in a `.tied` file. The file can import local and `std/*` modules,
but must not define `main`. A test fails when it calls `panic` or terminates
with an error. Each test runs in a separate process, so later tests still run
after a failure. Async tests return `Promise<void>`; the generated runner awaits
them. With `--target both`, the command also compares each test's exit status
and stdout across JS and Native.

```sh
tied test tests/math_test.tied --target both
tied test tests/math_test.tied --target both --json
```

Use `--target js` or `--target native` to run one backend. The command exits
with status 1 when any test fails. `--json` returns each test's target, result,
duration, stdout, and stderr for other runners.

To register Tied tests in Jest, create a TypeScript test file next to the
`.tied` file:

```ts
import { fileURLToPath } from 'node:url';
import { defineTiedTests } from 'tiedscript/jest';

defineTiedTests(fileURLToPath(new URL('./math_test.tied', import.meta.url)), test);
```

Jest displays each Tied test once per target. The sample in
`tests/tied_jest_adapter.test.ts` runs this integration on both backends.

```sh
npm run build:native # cargo build --release the Rust core into native/
npm run typecheck    # strict TypeScript check of the JS wrapper/CLI
npm test             # builds native addon + Vitest suite
npm run test:rust    # Rust unit tests for the compiler core
npm run build        # build native addon, emit dist/, chmod dist/bin.js
npm run check        # typecheck + JS tests + Rust tests + build
```

The JS test suite covers lexical errors, parser precedence and diagnostics, type
checking and warnings, generated-code execution in `node:vm`, compiled output
running under Node, CLI behavior in temporary directories, and all examples.
The same tests exercise the Rust core through the thin wrappers, while `cargo
test` covers native core behavior directly.

## License

MIT — see [`LICENSE`](LICENSE).
