# TiedScript

**A small, strict, Rust-inspired language that compiles to plain JavaScript.**
The compiler is written in TypeScript with every strictness flag enabled.

TiedScript keeps the familiar brace-and-semicolon shape of JavaScript/TypeScript,
but ties values down the way Rust does: immutable bindings are the default,
operators never coerce, `if` and `while` need real booleans, `match` must be
exhaustive, non-void functions must return on every path, and array indexing is
bounds-checked.

```tied
enum Shape {
  Circle(number),
  Rect(number, number),
  Point,
}

struct Point {
  x: number,
  y: number,
}

fn area(shape: Shape) -> number {
  return match shape {
    Shape::Circle(radius) => 3 * radius * radius,
    Shape::Rect(width, height) => width * height,
    Shape::Point => 0,
  };
}

fn main() {
  for shape in [Shape::Circle(2), Shape::Rect(3, 4), Shape::Point] {
    print(area(shape));
  }
}
```

> TiedScript is Rust-**inspired**, not Rust. It has no ownership or borrow
> checker yet; see [Limits and non-goals](#limits-and-non-goals).

## Quick start

Requires Node.js 22 or newer.

```sh
npm install
npm run build

# Run a program from the built CLI
./dist/bin.js run examples/shapes.tied

# Optional: put `tied` on your PATH
npm link
tied run examples/fizzbuzz.tied
```

Other useful commands:

```sh
tied check examples/option.tied          # type-check only
tied build examples/hello.tied           # writes examples/hello.js
node examples/hello.js
tied build examples/hello.tied -o -      # print JavaScript to stdout
tied run examples/hello.tied -- --flag   # arguments after `--` go to Node
tied check examples/shapes.tied --deny-warnings
```

During development, `npm run dev -- run examples/hello.tied` runs the CLI from
source without building.

## A short tour

```tied
enum Option {
  Some(number),
  None,
}

fn firstPositive(values: number[]) -> Option {
  for value in values {
    if value > 0 {
      return Option::Some(value);
    }
  }
  return Option::None;
}

fn describe(value: Option) -> string {
  return match value {
    Option::Some(inner) => if inner > 10 { "big" } else { "small" },
    Option::None => "none",
  };
}

fn main() {
  let mut values: number[] = [4, 8, 15];
  values[1] = 12;

  let found = firstPositive(values);
  print(describe(found));       // big
  print(values.length);         // 3

  for i in 0..=2 {
    print(values[i]);
  }
}
```

More runnable programs live in [`examples/`](examples).

## What “strict” means here

- **Static types, no escape hatch.** There is no `any`, no `unknown`, no implicit
  conversion, and no truthiness. `1 + "1"`, `if 1 {}`, and `1 == "1"` are all
  compile errors.
- **Immutable by default.** `let` bindings cannot be reassigned or mutated.
  `let mut` opts in. Function parameters, `for` loop variables, and `match`
  bindings are always immutable.
- **Exhaustive matching.** A `match` on an enum must cover every variant or end
  with `_`. Duplicate arms and arms after `_` are errors, not warnings.
- **All paths return.** A non-void function must end in an expression of its
  return type or diverge on every path. Missing returns are compile errors.
- **A real `never` type.** `return`, `break`, `continue`, `panic(...)`, and
  conditionals/blocks where every path diverges have type `never`, which fits
  any expected type.
- **Bounds-checked arrays.** Indexing checks for a non-negative integer index
  and throws a `RangeError` when out of bounds.
- **No `null` or `undefined`.** Absence is modelled with enums, as in Rust's
  `Option`.
- **Strict diagnostics.** The lexer and type checker can report multiple
  problems. Unused bindings, needless `mut`, and unreachable code are warnings;
  `--deny-warnings` turns warnings into a failed build.
- **Strict compiler code.** `tsconfig.json` enables `strict`,
  `noUncheckedIndexedAccess`, `exactOptionalPropertyTypes`, `noUnusedLocals`,
  `noUnusedParameters`, `noImplicitReturns`, `noFallthroughCasesInSwitch`,
  `verbatimModuleSyntax`, and friends.

## Language reference

### Program structure

A program is a sequence of top-level declarations:

- `fn` — functions
- `struct` — product types
- `enum` — tagged unions

Declarations may appear in any order, so functions can call functions declared
later and mutual recursion works. Every program must define:

```tied
fn main() {
  // entry point; no parameters, no return type
}
```

The compiler appends the single call to `main` in the generated JavaScript.

Source files use the `.tied` extension. Comments are `// line` and
`/* block */`; block comments nest. Identifiers use ASCII letters, digits, and
underscores, cannot start with a digit or `__tied`, and cannot be `_` (except
as a pattern wildcard), a JavaScript reserved word, `console`, or `globalThis`.

### Types

| Type | Syntax | Notes |
|---|---|---|
| number | `number` | IEEE-754 double; no separate integer type |
| string | `string` | double-quoted; escapes `\\ \" \n \r \t \0 \u{...}` |
| boolean | `boolean` | `true` / `false` |
| array | `T[]` | e.g. `number[]`, `Point[][]`; `.length` is read-only |
| struct | `Point` | declared with `struct`; at least one field |
| enum | `Shape` | declared with `enum`; at least one variant |
| void | `void` | only allowed as a function return type |

Numbers can be written in decimal (`1_000`, `3.14`, `1.5e2`), hexadecimal
(`0xff`), binary (`0b1010`), or octal (`0o17`).

There are no generics, optional types, unions, function types, or `never`
annotations. `never` exists only as an inferred type for diverging
expressions.

### Bindings and mutability

```tied
let x = 1;                    // immutable, type inferred as number
let name: string = "Tied";    // immutable, annotated
let mut total = 0;            // mutable
total += 1;                   // OK
// x = 2;                     // error: cannot assign to immutable binding `x`
```

- Initializers are required and must produce a value (`void` is rejected).
- Type inference only flows forward from the initializer. An empty array needs
  context: `let xs: number[] = [];`, `return []` in a `number[]` function, or a
  matching parameter type at a call site.
- Assignments are expressions with type `void`:
  `=`, `+=`, `-=`, `*=`, `/=`, `%=`.
- Compound assignments are defined only for `number` targets and `number`
  right-hand sides. Use `s = s + t` to build strings.
- Assignments can target a variable, a struct field, or an array element. The
  root variable must be declared with `let mut`, and the target's type cannot
  change.

```tied
struct Point { x: number, y: number }

fn main() {
  let mut p = Point { x: 1, y: 2 };
  p.x += 4;                   // OK
  let mut xs = [1, 2];
  xs[0] = 9;                  // OK
  let q = Point { x: 0, y: 0 };
  // q.x = 1;                 // error: q is immutable
}
```

### Functions and returns

```tied
fn add(a: number, b: number) -> number {
  return a + b;
}

fn max(a: number, b: number) -> number {
  if a > b { a } else { b }      // tail expression is the return value
}

fn greet(name: string) {
  print("hello " + name);        // omitted return type means void
}
```

- Every parameter needs a type annotation; argument counts and types are
  checked exactly.
- A non-void function's body must either evaluate to its return type or diverge
  on every path. `return expr;` works too. In a void function, only `return;`
  is valid.
- `return`, `break`, and `continue` require semicolons.
- Functions are not values: they can only be called directly. There are no
  function types, closures, methods, or operator overloading.
- `fn print` / `fn panic` and shadowing the builtins are rejected.

### Blocks and expressions

A block `{ ... }` contains statements followed by an optional tail expression:

```tied
let y = {
  let x = 2;
  x * 10
};                            // y = 20
```

If there is no tail expression, the block has type `void`. An expression
followed by `;` is a statement and its value is discarded. At the end of a
block, a block-like expression (`if`, `match`, `while`, `for`, `{ ... }`)
without a semicolon is the tail expression; add a semicolon if you want to
evaluate it as a statement and discard any value:

```tied
fn sideEffects() {
  if true { 1 } else { 2 };     // value discarded; statement
  { print("scoped"); };         // value discarded; statement
}
```

Scopes are lexical and shadowing is allowed in nested scopes:

```tied
let x = 1;
let y = { let x = 2; x * 10 };   // y = 20, outer x is still 1
```

Operator precedence, lowest to highest:

1. Assignment: `=`, `+=`, `-=`, `*=`, `/=`, `%=` (right-associative)
2. `||`
3. `&&`
4. `==`, `!=`
5. `<`, `<=`, `>`, `>=`
6. `+`, `-`
7. `*`, `/`, `%`
8. Unary `-`, `!`
9. Calls, field access, indexing

Operator rules are deliberately narrow:

| Operators | Operands | Result |
|---|---|---|
| `+` | two `number`s or two `string`s | same type |
| `-`, `*`, `/`, `%` | two `number`s | `number` |
| `<`, `<=`, `>`, `>=` | two `number`s | `boolean` |
| `==`, `!=` | two primitives of the **same** type (`number`, `string`, or `boolean`) | `boolean` |
| `&&`, `||` | two `boolean`s, short-circuiting | `boolean` |
| unary `-` | `number` | `number` |
| unary `!` | `boolean` | `boolean` |

Equality is not defined for arrays, structs, or enums; compare their primitive
parts explicitly.

### Structs

```tied
struct Point {
  x: number,
  y: number,
}

let origin = Point { x: 0, y: 0 };
print(origin.x);
```

Struct literals must provide every field exactly once, in any order. Unknown,
missing, or duplicate fields are compile errors. Structs are non-empty and
fields are read with `.field`.

Struct literals are ambiguous with block braces in conditions. Parenthesize
them there, just as you often do in Rust:

```tied
if (Point { x: 1, y: 2 }.x > 0) {
  print("positive");
}
```

This applies to `if`/`while` conditions, `match` scrutinees, and the iterable or
bounds in a `for` header.

### Enums and `match`

```tied
enum Shape {
  Circle(number),
  Rect(number, number),
  Point,
}
```

- Unit variants are written without parentheses: `Shape::Point`.
- Payload variants take an exact number of typed arguments:
  `Shape::Circle(2)`, `Shape::Rect(3, 4)`.
- Wrong arity, wrong argument types, `Shape::Point()`, and unknown
  variants/enums are compile errors.

`match` only accepts enum values. A match is exhaustive when every variant is
covered or a `_` arm is present:

```tied
fn area(shape: Shape) -> number {
  return match shape {
    Shape::Circle(radius) => 3 * radius * radius,
    Shape::Rect(width, height) => width * height,
    Shape::Point => 0,
  };
}

fn label(shape: Shape) -> string {
  return match shape {
    Shape::Rect(_, _) => "rectangle",
    _ => "other",
  };
}
```

- Patterns are `Enum::Variant`, `Enum::Variant(binding, _, ...)`, or `_`.
- Use `_` inside a payload to ignore that field. Bindings are immutable and
  scoped to their arm.
- Arms are comma-separated; a trailing comma is allowed, and the comma after a
  block-bodied arm may be omitted.
- All arms must have the same type, unless an arm diverges (its type is
  `never`). A match with no wildcard and every variant covered is known to be
  exhaustive; the compiler still emits a defensive throw in the generated
  JavaScript.

### Control flow

```tied
if condition {
  ...
} else if other {
  ...
} else {
  ...
}
```

- Conditions must have type `boolean`; there is no truthiness.
- `if` with `else` is an expression and can initialize bindings, be returned,
  or be a `match` arm.
- `if` without `else` has type `void`; its body must be `void` (or diverge), so
  it cannot accidentally discard a value.

```tied
while countdown > 0 {
  print(countdown);
  countdown -= 1;
}
```

- The body must be `void` or diverge.
- `break;` and `continue;` are only valid inside a loop. They can appear inside
  value positions as long as that branch is never used as a value (their type
  is `never`).

```tied
for i in 0..3 { ... }      // 0, 1, 2
for i in 1..=3 { ... }     // 1, 2, 3
for item in items { ... }  // each element of an array
```

- Numeric ranges evaluate `start` then `end` once, compare with `<` (or `<=`),
  and step upward by 1. Use integer bounds for predictable results; a start
  greater than or equal to the end produces zero iterations for `..`.
- Array iteration evaluates the array expression once and walks indices
  `0 .. length - 1`. Bindings are immutable `number` values or the array's
  element type.
- Loop bodies must be `void` or diverge. `break` and `continue` work in both
  loop forms.

### Builtins

Only two builtins exist. Both names are reserved and cannot be shadowed or
redeclared.

```tied
print(value)      // value: number | string | boolean; returns void
panic(message)    // message: string; returns never; throws an Error
```

`print` writes a line to standard output (`console.log` in generated code).
`panic` throws; if uncaught, the process exits with a non-zero status.

### Diagnostics

TiedScript prints Rust-style diagnostics:

```text
error[E0201]: expected `number`, found `string`
  --> examples/bad.tied:2:19
  |
2 |   let x: number = "hi";
  |                   ^^^^
```

| Codes | Meaning |
|---|---|
| `E0001`–`E0005` | lexical errors: invalid character, unterminated string, bad escape, unterminated comment, bad number |
| `E0100`, `E0101` | syntax error; reserved identifier |
| `E0200`, `E0202` | unknown name; unknown type |
| `E0201` | type mismatch (binding, argument, field, operator result, condition, branch, return, etc.) |
| `E0203` | assignment to an immutable binding |
| `E0205` | wrong number of arguments (functions, builtins, variants, unit variant with `()`) |
| `E0206` | invalid call: only named functions and builtins can be called |
| `E0207`, `E0208`, `E0219` | unknown field; missing/duplicate struct literal field or enum used as struct; field access on a non-struct |
| `E0209` | operator or compound assignment not defined for the operand types |
| `E0211` | missing return on some path |
| `E0212`, `E0213` | non-exhaustive match; unreachable match arm |
| `E0214` | invalid indexing or `for` iterable |
| `E0215` | `break`/`continue` outside a loop |
| `E0216` | duplicate function, type, field, variant, parameter, or binding |
| `E0217` | missing or invalid `main` |
| `E0218`, `E0221` | invalid match target/pattern; unknown enum, variant, or wrong enum kind |
| `E0220` | invalid assignment target or read-only `length` |
| `E0222` | empty array literal without a known element type |
| `E0223` | `void` used as a value or outside a return type |
| `E0224` | empty struct or enum declaration |
| `E0225` | builtin name redeclared or shadowed |
| `E0226` | function/enum/struct/builtin used as a value or called incorrectly |

Warnings use `W03xx`:

- `W0301` unused variable, parameter, loop variable, or pattern binding
  (prefix the name with `_` to suppress)
- `W0302` variable is `mut` but never mutated
- `W0303` unreachable code or expression

## CLI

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
fn main() {
  print("hi");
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
- **Readable.** Expressions with only inlineable subexpressions stay as
  ordinary JavaScript (`const x = (a + b);`). Control-flow values (`if`,
  `match`, block expressions, complex short-circuit operands) are lowered into
  statements and compiler-owned temporaries (`__tied_0`, ...) so that `return`,
  `break`, and `continue` always map to native JavaScript control flow.
- **Hygienic.** User identifiers cannot start with `__tied`, and names the
  compiler depends on (`console`, `globalThis`, plus JavaScript reserved words)
  are rejected. Runtime helpers appear only when used (`__tiedPanic`,
  `__tiedIndex`, `__tiedSet`) and access globals through `globalThis`.
- **Not minified, no source maps.** `number` literals are normalized, strings
  are JSON-escaped, enums are `{ tag, values }` objects, and structs/arrays are
  plain objects/arrays.

Example output for `fn main() { print("hi"); }`:

```js
// Generated by TiedScript.

"use strict";

(() => {
  function main() {
    {
      console.log("hi");
    }
  }

  main();
})();
```

## Limits and non-goals

These are deliberate v0.1 boundaries, not hidden surprises:

- **No ownership or borrow checking.** Aggregates are JavaScript references at
  runtime, and mutability is checked per binding. Two mutable bindings can share
  the same array or struct; an immutable binding cannot write through itself,
  but can observe writes made through another mutable alias:

  ```tied
  fn main() {
    let mut a = [1, 2];
    let b = a;       // both names refer to the same array
    a[0] = 9;
    print(b[0]);     // 9
  }
  ```

  Passing arrays/structs to functions is by reference too, but parameters are
  immutable bindings, so functions cannot mutate caller aggregates in this
  version. A future ownership/borrow pass or value semantics would close this
  gap.
- **No generics or type parameters.** `Option` above is a concrete enum.
- **No first-class functions or closures**, no methods, no traits/interfaces,
  no operator overloading.
- **No module system.** One file is one program; there are no imports,
  exports, or namespaces.
- **No `null`, `undefined`, optional types, unions, or exceptions in the
  language.** Use enums; `panic` is the only failure mechanism.
- **No standard library** beyond `print` and `panic`, and no JavaScript interop.
  There is no way to read `process.argv`, files, or environment variables from
  TiedScript yet (arguments after `tied run --` reach Node, but not the
  program).
- **`match` is enum-only.** No literal patterns, guards, ranges, or nested
  patterns beyond payload bindings and `_`.
- **Only the first syntax error is reported.** Lexer and type-checker
  diagnostics can be multiple.
- **`number` is a double.** There is no integer type, overflow check, or
  divide-by-zero check; `%` follows JavaScript remainder semantics for negative
  numbers.
- **No source maps, formatter, REPL, or watch mode yet.**

## Project layout

```text
src/
  ast.ts          AST node definitions
  lexer.ts        Source text -> tokens + lexical diagnostics
  parser.ts       Recursive-descent parser -> AST
  types.ts        Type representation and assignability
  checker.ts      Scopes, mutability, type checking, exhaustiveness, warnings
  codegen.ts      AST -> JavaScript (inline fast path + statement lowering)
  compiler.ts     compile() / check() pipeline
  diagnostics.ts  Spans, SourceFile, formatting
  cli.ts          CLI implementation (testable with injected IO)
  bin.ts          Executable entry point for `tied`
  index.ts        Public package API
tests/            Lexer, parser, checker, runtime, CLI, diagnostics, examples
examples/         Runnable .tied programs
docs/             Architecture notes
```

See [`docs/ARCHITECTURE.md`](docs/ARCHITECTURE.md) for the compiler pipeline
and the reasoning behind the code generation strategy.

## Development

```sh
npm run typecheck   # strict TypeScript check
npm test            # Vitest suite
npm run build       # emit dist/ and make dist/bin.js executable
npm run check       # typecheck + tests + build
```

The test suite covers lexical errors, parser precedence and diagnostics, type
checking and warnings, generated-code execution in `node:vm`, compiled output
running under Node, CLI behavior in temporary directories, and all examples.

## License

MIT — see [`LICENSE`](LICENSE).
