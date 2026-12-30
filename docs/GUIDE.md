# TiedScript Guide

This guide shows how to install, run, and use TiedScript in day-to-day work.
For the complete language reference, see [`SYNTAX.md`](./SYNTAX.md). For compiler
internals, see [`ARCHITECTURE.md`](./ARCHITECTURE.md).

## What TiedScript is

TiedScript is a small, statically typed language with JavaScript-shaped syntax
that compiles to plain JavaScript.

> **JS is freestyle. Tied is first.**

You write familiar constructs like `function`, `let`, `const`, `if`, `for`,
`while`, object literals, and arrays. The compiler adds strictness:

- static types (no `any`, no implicit coercion)
- deep `const` immutability
- strict `===` / `!==` (loose equality is rejected)
- exhaustive enum `match`
- all-paths return checking
- bounds-checked array indexing
- no `null` / `undefined` (use enums like `Option<T>`)

The compiler core is implemented in Rust and exposed through a thin Node.js/TypeScript
API (Node-API addon).

## Philosophy

TiedScript follows a **known-first** philosophy:

- **Known types first.** Every value's type must be known at compile time.
  You don't have to hand-write every annotation: inference is fine when
  unambiguous (`const x = 1`). But if type information is missing or ambiguous,
  the program does not compile.
- **Explicit first.** No truthiness, no implicit conversion, no loose equality,
  no silent missing values.
- **Correctness first.** Exhaustive matches, all-paths returns, and checked
  mutation catch bugs before runtime.
- **Familiar, not loose.** JS-shaped syntax stays readable, but ambiguous JS
  behavior becomes a compile error.

In short: JavaScript lets you discover problems later. TiedScript makes code
known first.

## Prerequisites

- **Node.js 22+** (required to run the CLI and JS API)
- **Rust toolchain 1.86+ with Cargo** (only required when building from source
  or when no prebuilt native binary is available for your platform)

Check your tools:

```sh
node --version
cargo --version   # only needed for source builds
rustc --version   # only needed for source builds
```

Packaged releases include prebuilt native compiler binaries for supported
platforms. Source installs automatically try to build the native core during
`npm install` if Cargo is available.

## Install and build

From the repository root:

```sh
npm install
npm run build
```

`npm run build` does two things:

1. builds the Rust native addon (`native/tiedscript_native.node`)
2. compiles the TypeScript wrapper/CLI into `dist/`

You can also build just the native core:

```sh
npm run build:native
```

## Run the CLI

After building, use the local binary:

```sh
./dist/bin.js --help
./dist/bin.js --version
```

Common commands:

```sh
# Type-check only (no output file)
./dist/bin.js check examples/hello.tied

# Compile to JavaScript (writes examples/hello.js by default)
./dist/bin.js build examples/hello.tied

# Compile to a specific output path
./dist/bin.js build examples/hello.tied -o out/hello.js

# Print generated JavaScript to stdout
./dist/bin.js build examples/hello.tied -o -

# Compile and run with Node.js
./dist/bin.js run examples/hello.tied

# Pass arguments to the Node process after `--`
./dist/bin.js run examples/hello.tied -- --flag value

# Treat warnings as errors
./dist/bin.js check examples/shapes.tied --deny-warnings
```

During development (without building `dist/` first), run from source:

```sh
npm run dev -- run examples/hello.tied
npm run dev -- check examples/option.tied
```

### Optional: install `tied` on your PATH

```sh
npm link
tied run examples/fizzbuzz.tied
```

### CLI exit codes

- `0` — success
- `1` — compile/type error, I/O error, or program/runtime failure (`run`)
- `2` — invalid command-line usage

Diagnostics and warnings are printed to stderr. Generated JS goes to stdout only
when you use `-o -`.

## Write your first program

Create a file named `hello.tied`:

```tied
function main(): void {
  console.log("Hello from TiedScript!");
}
```

Run it:

```sh
./dist/bin.js run hello.tied
```

Notes:

- Source files use the `.tied` extension.
- Every program must define `main()`.
- `main` must take no parameters and return `void` (or omit the return type).

## A small typed example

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

  const shapes: Shape[] = [Shape.Circle(2), Shape.Rect(3, 4), Shape.Point];
  for (const shape of shapes) {
    console.log(area(shape));
  }
}
```

This example shows the core model:

- `type` declares an exact object shape
- `enum` declares a tagged union
- `match` must cover every enum variant
- `let` allows mutation; `const` is deeply immutable
- arrays and object fields are statically typed

## Common language rules (the important ones)

- **Types must be known.** Inference is allowed when clear (`const x = 1`), but
  ambiguous/missing types fail compilation (e.g. `const xs = [];` needs
  `number[]` context). Function parameters always need type annotations.
- **Semicolons are required.** There is no automatic semicolon insertion.
- **No truthiness.** Conditions must be `boolean` (`if (count > 0)`, not `if (count)`).
- **Strict equality only.** Use `===` / `!==`; `==` / `!=` are parse errors.
- **No implicit conversions.** `"a" + 1` is a type error.
- **`const` is deep.** You cannot reassign or mutate through a `const` binding.
- **Assignments/updates are statements in effect.** `x = 1`, `x += 1`, `x++` have
  type `void` (you can't use `x++` as a value).
- **No `null`/`undefined`.** Model absence with an enum:
  `enum Option<T> { Some(T), None }`.
- **Functions are not values.** No callbacks, closures, or function expressions.
- **Only arrays are iterable with `for...of`.**
- **`console.log` and `panic` are the only builtins.**

## Working with generics

TiedScript v0.3 supports generic functions, enums, and object type aliases.

```tied
enum Option<T> {
  Some(T),
  None,
}

function unwrapOr<T>(value: Option<T>, fallback: T): T {
  return match (value) {
    Option.Some(inner) => inner,
    Option.None => fallback,
  };
}

function main(): void {
  const name: Option<string> = Option.Some("Tied");
  console.log(unwrapOr(name, "anonymous"));

  const missing: Option<number> = Option.None;
  console.log(unwrapOr(missing, 0));
}
```

Tips:

- Type arguments are usually inferred from arguments or expected type.
- You can write explicit type arguments when needed: `identity<number>(1)`.
- If inference is ambiguous or missing, add a type annotation or explicit type args.
- Generic type arguments are erased in generated JavaScript.

## Understanding diagnostics

The compiler reports Rust-style diagnostics with source spans:

```text
error[E0201]: expected `number`, found `string`
  --> hello.tied:2:24
  |
2 |   const x: number = "hi";
  |                        ^^^^
```

Useful flags:

- `--deny-warnings` fails the command when warnings are present.

Common warnings:

- `W0301` unused variable/binding (prefix with `_` to silence)
- `W0302` `let` never reassigned (use `const`)
- `W0303` unreachable code

Common errors to expect early on:

- missing `main`
- using `==` instead of `===`
- missing type context for `[]`
- mutating a `const` binding
- non-exhaustive `match`

## JavaScript API

The package exports a small API from `src/index.ts` / the package entry:

```ts
import { compile, check, formatDiagnostics } from "tiedscript";

const source = `
function main(): void {
  console.log("hi");
}
`;

const result = compile(source, { fileName: "main.tied", denyWarnings: false });

if (result.code === null) {
  console.error(formatDiagnostics(result.diagnostics, result.sourceFile, true));
  process.exit(1);
}

console.log(result.code);

const diagnostics = check("function main(): void {}", { denyWarnings: true });
console.log(diagnostics);
```

API surface:

- `compile(source, options?)` → `{ code, diagnostics, program, sourceFile }`
- `check(source, options?)` → diagnostics array
- `formatDiagnostic` / `formatDiagnostics`
- `SourceFile`, `hasErrors`, `hasWarnings`, `VERSION`
- TypeScript types (`Diagnostic`, `CompileOptions`, `CompileResult`, etc.)

`compile()` returns `code: null` when there are errors, or when `denyWarnings`
is enabled and warnings exist.

## Generated JavaScript

TiedScript emits readable, dependency-free JavaScript:

- wrapped in a strict-mode IIFE
- native JS control flow where possible
- small runtime helpers only when needed (`__tiedPanic`, `__tiedIndex`, `__tiedSet`)
- enums lowered to plain objects like `{ tag: "Option.Some", values: [1] }`

Example:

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

## Project workflow

Useful scripts:

```sh
npm run build:native  # build Rust native core into native/
npm run typecheck     # strict TypeScript checks for wrapper/CLI
npm test              # build native addon + run Vitest suite
npm run test:rust     # run Rust core tests
npm run build         # build native addon + dist/
npm run check         # typecheck + JS tests + Rust tests + build
```

Recommended local loop:

1. edit compiler/runtime/docs
2. `npm run typecheck`
3. `npm test` or a focused `npx vitest run tests/<file>.test.ts`
4. `npm run test:rust` when changing `crates/tiedscript_native/`
5. `npm run check` before committing

## Limits (v0.9.1)

TiedScript intentionally does **not** include:

- ownership/borrow checking (objects & arrays use value semantics / deep copy)
- classes, interfaces, methods, `this`, prototypes, or OOP inheritance
- `null`/`undefined`, `any`, union types, or implicit type coercion
- nested variable shadowing (`E0239`)
- closures that capture mutable (`let`) bindings (`E0232`)

Modules (`import`/`export`), standard library (`std/*`), `async`/`await`,
`Promise<T>`, source maps, formatter (`fmt`), LSP (`lsp`), REPL (`repl`),
`eval`, and dual targets (`--target js` on V8 and `--target native` via C11 /
`tiedc`) are all supported.

See the full list in [README.md](../README.md#limits-and-non-goals) and the
language details in [SYNTAX.md](./SYNTAX.md).
