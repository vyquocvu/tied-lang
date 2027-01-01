# TiedScript Roadmap

**Current baseline:** v0.9.1 (pre-1.0) — JavaScript-shaped syntax with strict
types, no OOP/classes/shadowing/`any`, deep `const`, value semantics, generics,
closures, `async`/`await` + `Promise<T>`, dual targets (V8 JS and Native C11 via
`tiedc`), 13 `std/*` modules, LSP with completion, formatter, REPL, `eval`, and
cross-platform CI.

The roadmap is ordered by dependency: language foundations come before the
standard library, and tooling comes after the semantics it needs to describe.
Versions below are themes, not release dates.

## Guiding rules

1. **Keep JavaScript's shape.** `function`, `let`, `const`, `if`, `for`,
   `while`, `? :`, objects, and arrays stay recognizable. New features should
   look like small, strict additions rather than a new syntax family.
2. **Strictness is never optional.** No `any`, no implicit coercion, no
   truthiness, and no silent `null`/`undefined`. Recovery types are for the
   compiler only; user code always gets a real type.
3. **Every feature is complete.** A feature ships with parser, checker, codegen,
   runtime tests, diagnostics, documentation, and at least one example. Partial
   syntax without checking or codegen does not ship.
4. **Output stays plain JavaScript.** No runtime library and no dependency in
   generated programs. Runtime helpers are emitted only when used.
5. **Diagnostics are stable.** New diagnostic codes are appended; existing codes
   are never reused for a different meaning. Before 1.0, minor releases may
   change syntax with a changelog and migration note.

## At a glance

| Version | Theme | Main deliverable |
|---|---|---|
| v0.3 | Generics | Type parameters on functions, enums, and type aliases |
| v0.4 | First-class functions | Typed function values, arrows, and closures |
| v0.5 | Modules and standard library | Multi-file programs, imports/exports, core modules |
| v0.6 | Data modeling and matching | Optional/readonly fields, richer patterns, destructuring |
| v0.7 | Aliasing and runtime safety | A defined memory model that closes the alias hole |
| v0.8 | Tooling and interop | Source maps, formatter, LSP, explicit JS boundary |
| v1.0 | Stable release | Frozen semantics, compatibility policy, conformance suite |

## v0.3 — Generics

**Status:** shipped in v0.3.0.

**Why first:** generic `Option<T>`, `Result<T, E>`, and collection helpers are
blocked on type parameters. Every later library feature depends on this.

**Scope**

- Generic functions over concrete parameter types, such as
  `function firstOr<T>(values: T[], fallback: T): T`; higher-order generic
  helpers such as `map<T, U>(values: T[], f: (T) => U)` arrive with function
  types in v0.4.
- Generic enums: `enum Option<T> { Some(T), None }`.
- Generic object aliases: `type Pair<A, B> = { first: A, second: B };`.
- Type arguments at call sites and constructor sites (`Option.Some(1)` infers
  `Option<number>`; `Option.None` needs context).
- Type-argument inference with explicit arguments as an override.
- Generic `match` exhaustiveness and payload binding types.
- Clear errors for missing/wrong type arguments and unconstrained inference.

**Out of scope:** traits/constraints, higher-kinded types, specialization,
variance annotations, runtime reification. Type parameters are erased in the
emitted JavaScript.

**Exit criteria**

- Recursive generic enums such as `List<T>` work.
- Inference succeeds for nested generic calls and fails with a targeted
  diagnostic when ambiguous.
- `Option` and `Result` can be written in TiedScript itself, not builtins.
- Generic code compiles to the same plain tagged objects as v0.2.

## v0.4 — First-class functions

**Status:** shipped (function types, function values, typed arrow functions,
closures over `const` bindings, generic inference through function-typed
parameters). Capture rule: closures may capture only immutable bindings (`E0232`).

**Why next:** callbacks and higher-order functions make user code and the
coming standard library expressive without adding methods or classes.

**Scope**

- Function types: `(number, string) => boolean`.
- Typed arrow functions: `const add = (a: number, b: number): number => a + b;`.
- Function declarations usable as values; function arguments and returns.
- Closures over outer bindings with a documented capture rule.
- Immediate calls and passing functions to generic helpers.
- Non-void returns still require explicit `return` on every path inside arrows
  with block bodies.

**Design decision required before implementation:** capture semantics. The
default proposal is that closures capture `const` bindings read-only and reject
mutable capture until references are designed; this keeps strictness auditable
and avoids hidden shared mutation.

**Out of scope:** `this`, methods, prototypes, classes, optional/default/rest
parameters, overloads, function declarations inside blocks for the first cut.

**Exit criteria**

- Functions can be stored in arrays/objects and passed as arguments.
- Closures do not bypass `const` or introduce untyped JavaScript callbacks.
- Generated JavaScript uses ordinary functions with no wrapper allocation for
  non-capturing function references where possible.

## v0.5 — Modules and the standard library

**Status:** shipped (relative `.tied` `import`/`export`, whole-program bundling
and `--emit-modules`, AST-based import discovery, cycle detection `E0233`,
module-private checks `E0235`, and `std/option`, `std/result`, `std/array`,
`std/string`, `std/io` with `args()` and `readTextFile()`).

**Why next:** the standard library should be ordinary TiedScript split across
files, not a growing list of compiler builtins.

**Scope**

- Multi-file programs with `import` / `export` declarations and `.tied`
  specifiers.
- Whole-program checking across the module graph, including cycle diagnostics
  and module-private declarations.
- One entry module with `main`; compilation can bundle modules into a single
  script or emit modules, with bundle output as the default.
- Standard library modules written in TiedScript:
  - `std/option` and `std/result` (generic after v0.3);
  - `std/string` and `std/array` helper functions (after v0.4);
  - basic formatting/output helpers on top of `console.log`.
- Minimal program I/O that does not leak JavaScript interop: command-line
  arguments and basic file reads returning `Result<T, string>` (or an enum
  error type).

**Out of scope:** package registry/resolution, async I/O, environment-dependent
APIs beyond the documented minimal surface, conditional compilation.

**Exit criteria**

- Examples can be split into multiple files and compiled with one command.
- The standard library has no compiler magic beyond the documented builtins.
- Circular imports are rejected with a readable chain of module names.

## v0.6 — Data modeling and richer matching

**Status:** shipped (`readonly` fields `E0203`, optional fields `field?: T` with
`has()` narrowing `E0237`, object/array destructuring, `when` guards, nested
patterns, literal/boolean matching, and strictly typed template literals).

**Why here:** generics, closures, and modules provide the foundations; this
phase fills the day-to-day ergonomics gaps that users will hit next.

**Scope**

- Optional object fields (`field?: T`) with explicit presence checks and
  exhaustiveness at construction sites.
- Readonly fields (`readonly field: T`) enforced by the checker, separable from
  `const` binding mutability.
- Generic standard enums (`Option<T>`, `Result<T, E>`) and helper functions
  used consistently in examples.
- Destructuring for objects and arrays in bindings and parameters.
- Richer `match` patterns: literal patterns, boolean exhaustiveness, guards
  (`when`), and nested patterns, while keeping enum matching exhaustive.
- String interpolation or another strictly typed formatting form, chosen to
  stay close to JavaScript template literals.

**Out of scope:** classes, prototype inheritance, arbitrary structural unions,
implicit truthiness, `switch` statements.

**Exit criteria**

- Optional and readonly fields have no runtime representation beyond ordinary
  plain objects.
- `match` exhaustiveness is still checked statically for every supported
  pattern domain.
- The README language reference is updated in the same change as each syntax
  addition.

## v0.7 — Aliasing and runtime safety

**Status:** shipped (value semantics via `__tiedClone` on initializers, assignment, literals, arguments, returns; numeric model and design in `docs/MEMORY_MODEL.md`).

**Why this is its own phase:** v0.2 deliberately chooses per-binding
mutability, so a mutable alias can observe writes made through another binding.
Before 1.0 the language must choose a real memory model rather than leave that
gap implicit.

**Scope**

- Write a short design note comparing:
  - **value semantics / copy-on-write** for objects and arrays, where
    assignment creates value-like isolation and mutations do not leak through
    aliases;
  - **ownership and borrow checking**, Rust-style, with static alias rules;
  - a documented, narrower version of reference semantics with explicit
    aliasing operations.
- Implement the chosen model and update the checker, codegen, diagnostics, and
  documentation.
- Improve runtime error reporting: panics and bounds failures carry meaningful
  messages, and unexpected helper throws are covered by tests.
- Decide and document the intended numeric model; if an integer type is added,
  it must have explicit overflow and division semantics.

**Out of scope:** concurrency/threads, garbage-collection controls, unsafe
escape hatches.

**Exit criteria**

- The alias example in the README either behaves according to a documented
  value model or is rejected statically.
- The chosen model has a public design note and a dedicated test suite for
  aliasing, assignment, parameter passing, and field/element mutation.
- No performance claim is made without measurements in the repository.

## v0.8 — Tooling and JavaScript interop

**Status:** shipped (v3 source maps and `.tied` stack traces in `tied run`,
token/comment-aware `tied fmt [--check]`, `tied watch` incremental compiler,
stdio `tied lsp` server, and `extern function` JS interop with boundary panic
policy).

**Why here:** tooling needs stable source locations and type information; JS
interop needs a clear boundary policy so it cannot weaken the language.

**Scope**

- **Source maps** for generated JavaScript, including mapping `tied run` stack
  traces back to `.tied` locations.
- **Formatter** (`tied fmt`) with a canonical style and `--check` mode.
- **LSP server** for diagnostics, hover types, go-to-definition, references,
  rename, and formatting; usable from an editor extension.
- **Watch mode** and incremental recompilation for the CLI.
- **Explicit JS interop:** typed `extern` / `declare` declarations for calling
  JavaScript, with no implicit `any` and explicit conversions at the boundary.
- **Error policy for interop:** exceptions thrown by JavaScript are either
  converted to `Result`/`panic` at the boundary or documented as uncaught.

**Out of scope:** a full TypeScript compatibility layer, decorators, dynamic
`eval`, arbitrary prototype manipulation, automatic npm dependency loading.

**Exit criteria**

- A broken program produced by `tied run` shows a `.tied` stack trace.
- The formatter is idempotent and tested against every example.
- Interop examples show both success and failure paths without introducing
  `any` into user types.

## v0.9.x — Dual-target runtime, async & stdlib (current)

**Status:** active on `0.9.1` (still pre-1.0; no release tag yet).

- **Native C11 backend (`tiedc`):** standalone compiler emitting portable C11
  with chunked bump arena allocator (`tied_alloc` / `tied_arena_free`),
  `const`-to-`const` clone elision, LF binary output on Windows, and octal
  UTF-8 string escaping.
- **No shadowing & strict JS interop:** nested variable shadowing forbidden
  (`E0239`), runtime schema validation at `extern` boundaries
  (`__tiedCheckSchema`).
- **Async/await:** `async function`, `await`, `Promise<T>` checking (`E0240`,
  `E0241`), generic `Promise<T>` inference, `std/async.all`, and `std/time.sleep`
  working on both V8 (JS) and Native (C11).
- **Standard library (13 modules):** `std/option`, `std/result`, `std/array`,
  `std/string`, `std/io`, `std/math`, `std/fs`, `std/env`, `std/time`,
  `std/json`, `std/async`, `std/path`, `std/map`.
- **Tooling & parity:** `--format esm|cjs`, `--minify`, `tied repl`,
  `tied eval`, `tiedc eval`, `tiedc fmt [--check]`, LSP completion,
  dual-target conformance suite, differential fuzzing, and 6-job CI matrix.

## v1.0 — Stable release (planned)

**Why last:** 1.0 is a compatibility promise, not a feature list.

**Scope**

- Freeze the language grammar and type system; document every deliberate
  non-goal.
- Publish a semver policy and a diagnostic-code stability policy.
- Provide a conformance suite and a migration guide from v0.2-era examples.
- Publish the compiler package and CLI installation instructions.
- Fuzz the lexer/parser and add robustness tests for malformed input.
- Document performance characteristics (compile time, output size, runtime
  helpers) with benchmarks.

**Exit criteria**

- No planned breaking changes remain for the 1.x line.
- All documented features are covered by checker and runtime tests, and every
  feature appears in the README reference.
- `npm run check` passes (strict TypeScript wrapper, JS suite, Rust tests, and
  native build).

## Deliberate non-goals (through 1.0)

- `any`, `unknown`, implicit conversions, or truthiness as an escape hatch.
- `null` and `undefined` as user-visible types; absence is modelled with
  `Option`, `Result`, and optional fields.
- Classes, `this`, prototype inheritance, and decorators.
- `switch`, `do...while`, `for...in`, labels, and automatic semicolon insertion.
- Macros, metaprogramming, decorators, and compile-time code execution.
- Generators and multi-threaded shared-memory concurrency (`async`/`await` + `Promise<T>` shipped in v0.9.x).
- Full JavaScript/TypeScript compatibility; interop is explicit and typed.

## Definition of done for every roadmap item

- Parser and checker diagnostics include spans, codes, and suggestions where a
  fix is obvious.
- Code generation preserves evaluation order, short-circuiting, and `break`/
  `continue`/`return` behavior.
- Tests cover success, compile-time failures, runtime behavior, and interaction
  with `const`/`let` mutability.
- `docs/ARCHITECTURE.md`, `README.md`, and examples are updated when semantics
  or syntax change.
- `npm run check` passes, including strict typechecking, all tests, and the
  production build.
