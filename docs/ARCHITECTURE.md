# Architecture

TiedScript is a small compiler with a **Rust core behind a thin JavaScript /
TypeScript API**, inspired by Turbopack's native-core + JS-front-end split. The
native core is a Node-API addon crate; the JS/TS layer only loads the addon,
exchanges JSON, rehydrates public result objects, renders diagnostics, and
provides the CLI. One pass per stage:

```text
source text
  └─ crates/tiedscript_native/src/lexer.rs    tokens + lexical diagnostics (E0001–E0005)
       └─ parser.rs       Program AST (returns first syntax diagnostic; JS wrapper throws ParseError)
            └─ modules.rs + stdlib.rs  multi-file resolution & built-in std/* modules
                 └─ checker.rs         typed AST facts + diagnostics (E02xx, W03xx)
                      ├─ codegen.rs    JavaScript (V8/Node, ESM/CJS, source maps, extern schema checks)
                      └─ c_codegen.rs  C11 native backend (arena allocator, TIED_PROMISE, standalone binaries)
```

`compiler.rs` orchestrates the stages and decides whether code generation is
allowed. `lib.rs` exports N-API functions (`lexJson`, `parseTokensJson`,
`compileJson`, `compileBundleJson`, `compileModulesJson`, `compileToCJson`,
`compileBundleToCJson`) behind the optional `napi-binding` feature, while
`crates/tiedc` links `tiedscript_native` directly with `default-features = false`
to ship a zero-Node standalone native compiler binary (`tiedc`). On the
JavaScript side, `src/native.ts` loads `native/tiedscript_native.node` with
`createRequire`, `src/lexer.ts`, `src/parser.ts`, and `src/compiler.ts` are thin
wrappers, `src/lsp.ts` and `src/fmt.ts` provide editor/formatting tooling, and
`src/cli.ts` provides `build`, `check`, `run`, `eval`, `repl`, `fmt`, `watch`,
and `lsp`.

The surface language is deliberately JavaScript-shaped: `function`, `let`,
`const`, `if/else`, `while`, C-style `for`, `for...of`, ternaries, object and
array literals, `return`, `break`, `continue`, and `++`/`--`. Only the strictness
features are additions: static types, object type aliases, enums, exhaustive
expression `match`, `never`, and runtime bounds checks.

## Source of truth

- **`ast.rs`** contains only syntax: spans, names, node shapes, and serialization
  to the JSON shape declared by `src/ast.ts`. Internal expression IDs used by the
  checker/code generator are skipped during serialization, so public AST JSON
  matches the TypeScript declarations exactly. There are no types or resolved
  symbols on AST nodes.
- **`diagnostics.rs`** owns `Span`, `Severity`, `Diagnostic`, notes, and sorting
  in the core. `src/diagnostics.ts` exposes the same shapes and owns
  `SourceFile` (line-start table and line/column lookup) plus Rust-style text
  rendering. Diagnostics are sorted by source offset, with errors before
  warnings at the same offset. Source offsets are UTF-16 code units to match
  JavaScript string indexing.
- **`checker.rs`** returns `{ diagnostics, types, variantUses }`:
  - `types` maps each expression ID to its checked type.
  - `variantUses` maps `Enum.Variant(...)` call nodes and unit `Enum.Variant`
    field-access nodes to their resolved enum variant. This lets code generation
    emit tagged enum objects without re-implementing name resolution.
  The AST itself is not mutated.

## Lexer and parser

The lexer (`lexer.rs`) is hand-written and recovers from lexical errors, so a
file can report several bad characters, malformed numbers, and strings in one
pass. Numbers use strict decimal/base-prefixed syntax with limited underscore
separators and must be finite. Comments are `//` and nested `/* ... */`.

The parser (`parser.rs`) is recursive descent with one small method per
precedence level. It reports the first syntax error. The Rust core returns it
as structured diagnostic data; `src/parser.ts` rethrows it as `ParseError` to
preserve the public API.

Notable grammar decisions:

- **JavaScript statement/expression split.** `if`, `while`, `for`, `for...of`,
  and blocks are statements; conditional values use `? :`; `match` is an
  expression. There are no block expressions or if-expressions, so a block
  never produces a value and functions return explicitly with `return`.
- **Object literals vs blocks.** At expression-start, `{` begins an object
  literal; at statement-start, `{` begins a block. Use parentheses for an
  object literal expression statement: `({ x: 1 });` — the same rule as
  JavaScript.
- **`for` disambiguation.** After `for (let|const name`, a following contextual
  `of` identifier selects `for...of`; otherwise the parser reads a C-style
  header with optional init/condition/update.
- **Strict equality only.** `===` and `!==` are accepted. `==` and `!=` are
  lexed so the parser can reject them with a targeted diagnostic.
- **`++`/`--`.** Prefix update is parsed with unary precedence; postfix update
  is parsed at the end of the postfix chain. Both are void-typed in the checker.
- **Match syntax.** `match (scrutinee) { Pattern => expr, ... }` where patterns
  are `_`, `Enum.Variant`, or `Enum.Variant(binding, _, ...)`.
- **Generics.** Function, enum, and type-alias declarations accept a
  `<T, U, ...>` type parameter list after the name. Type expressions accept
  nested type arguments (`Option<number[]>`, `Pair<Option<string>, number>`).
  At a call site, call type arguments (`identity<number>(1)`,
  `Option.Some<string>("x")`) are parsed speculatively as postfix `<...>`
  followed by `(`; failed speculation restores the token position so `<` still
  parses as comparison. Empty parameter/argument lists are syntax errors. Unit
  variants have no payload from which to infer type arguments and rely on
  expected-type context (for example an annotation).
- **Names.** JavaScript reserved words, `console`, `globalThis`, `__tied*`, and
  `__proto__` are rejected while parsing declarations and bindings. `_` is a
  normal identifier outside pattern wildcards.

## Type checker

The checker runs in phases:

1. Collect type aliases and enums (duplicate/builtin/empty checks), assigning
   fresh IDs to each declaration's type parameters and building its type
   environment.
2. Resolve enum payloads with the enum's type parameters in scope.
3. Resolve type aliases and their fields with the alias's type parameters in
   scope. Aliases may forward-reference other aliases and enums, including
   generic instantiations; recursion is detected with a `resolving` state and
   reported as `E0227` (generic or not).
4. Collect function signatures with function type parameters in scope.
5. Validate `main` (`function main()`, no parameters or type parameters, void
   return).
6. Check each function body with its type parameters in scope.

### Types

`types.rs` has primitives, arrays, enums, structural object types, and type
parameters:

```rust
enum Type {
    Number, String, Boolean, Void, Never, Error,
    TypeParam { id: usize, name: String },
    Array(Box<Type>),
    Object { name: Option<String>, type_args: Vec<Type>, fields: Vec<ObjectFieldType> },
    Enum { name: String, type_args: Vec<Type> },
}
```

- `name` on an object type is only a display label from the alias that created
  it. Equality and assignability are structural and exact: same field names
  and mutually compatible field types. `typeArgs` are kept for display and
  substitution; object compatibility remains field-based. There is no width
  subtyping.
- Type parameters are identified by fresh numeric IDs so same-named parameters
  from different declarations stay distinct. `substituteType` replaces mapped
  type-parameter IDs recursively through arrays, object fields/type arguments,
  and enum type arguments.
- `isAssignable(from, to)` is the single source of truth for compatibility;
  `never` is assignable to everything, and `error` is a recovery type that
  suppresses cascades. Type parameters are compatible only with themselves.
- Object literals check against an expected object type and require every
  field exactly once. Without an expected type, the checker infers an anonymous
  object type from the field expressions.

### Generic inference

- Each declaration points to its type-parameter environment, used when
  resolving its annotations. Function bodies set `currentTypeEnv` so local type
  annotations can reference the function's type parameters.
- A generic call starts with an empty mapping from type-parameter IDs to
  types. Explicit type arguments resolve directly in the caller's environment
  and seed the mapping; their count is checked (`E0228`). Without explicit
  arguments, the expected result type is matched against the declaration's
  return type first (including object/array/generic structure), then arguments
  are checked iteratively.
- Argument inference alternates two passes: concrete parameters (after
  substitution) are checked with an expected type, and one remaining argument
  with an unresolved pattern is checked without context so its type can be
  structurally matched against the pattern. Matching recurses through arrays,
  object fields, and enum type arguments. A second differing binding for the
  same type parameter reports `E0229`.
- When all arguments are processed, unresolved type parameters must be supplied
  by explicit arguments or context, otherwise `E0229` is reported with a
  targeted note. Errors inside a signature or payload suppress cascading
  missing-inference diagnostics, as do explicit calls and arity mismatches.
- Generic enum constructors use the same engine. Expected enum types bind
  constructor type parameters (needed for unit variants such as
  `const x: Option<number> = Option.None;`). Generic type aliases resolve to a
  template object type with symbolic field types and are instantiated by
  substituting the caller's arguments.
- Generic declarations are type-checked once with symbolic parameters, not
  monomorphized. Thus `T` itself has no operators; `x + 1` where `x: T` is
  `E0209`. Explicit type arguments on non-generic functions, builtins, or enums
  report `E0231`; a built-in type name used as a type parameter reports
  `E0230`.

### Scopes and mutability

- A stack of lexical scopes stores `LocalInfo`: type, mutability, kind
  (`let`, `const`, `param`, `loop`, `match`), declared span, used flag, and
  mutated flag.
- Function parameters and the function body share one top-level scope, matching
  JavaScript's rule that `let x` in a function body cannot redeclare parameter
  `x`. Nested blocks push new scopes and allow shadowing.
- `const` bindings are immutable through the binding; `let` bindings and their
  fields/elements are mutable. Parameters, `for (const x of ...)` bindings, and
  match bindings are always immutable; `for (let x of ...)` bindings are
  mutable.
- Assignment targets are resolved through `resolveAssignTarget`, which walks
  identifier/field/index chains to enforce mutability at the root and records
  target types for code generation. `++`/`--` reuse the same path.
- On scope exit, unused bindings (`W0301`) and `let` bindings never reassigned
  (`W0302`, suggesting `const`) are reported.
- Statement checking returns a type so blocks detect divergence: `never` from
  `return`, `break`, `continue`, `panic`, or an `if` where both branches (or a
  loop/condition whose condition/iterable) diverge marks following code
  unreachable (`W0303`).

### Enums and match

- `Enum.Variant` and `Enum.Variant(...)` are parsed as ordinary field access and
  call expressions. The checker recognizes them when the base is an identifier
  that is not shadowed by a local and names an enum; all other calls/fields keep
  ordinary checking.
- `match` exhaustiveness tracks covered variant names per scrutinee enum.
  Duplicate coverage, arms after `_`, wrong enum names, unknown variants, and
  payload binding arity are checked before deciding exhaustiveness.
- For a generic enum scrutinee, the checker maps the enum's type parameters to
  `scrutinee.typeArgs` and substitutes payload types before declaring pattern
  bindings, so matching `Option<string>` binds `string` and matching
  `List<number>` binds `List<number>` recursively.
- Arm bodies are checked in a scope holding their pattern bindings. Their types
  are unified with `never` adapting; expected types propagate into every arm.

### Functions and returns

- Function bodies are checked without an expected type. A body that never
  diverges must end in a `return` on every path; otherwise `E0211` is reported
  at the closing brace. Return statements check their expression against the
  declared return type.
- Call arguments are checked against parameter types in source order. Variadic
  arity mismatches are reported after checking all provided arguments so nested
  errors are not hidden. Generic calls use the inference algorithm above;
  explicit `f<T>(...)` arguments act as an override.

## Code generation

The code generator is statement-oriented. Most constructs map directly to
JavaScript statements and expressions, which keeps the output readable. The
hard cases are expressions that may contain `match` or otherwise require
statements before their value is available.

Two paths handle expressions:

1. **Inline path** (`canInline` + `inlineJs`): literals, identifiers, object
   and array literals, field access, bounds-checked indexing, enum
   constructors, calls with inline arguments, unary/binary operators, ternaries
   with inline branches, update expressions on plain variable/field places,
   and assignments to plain places. These become normal JavaScript expressions.
2. **Complex lowering path** (`lowerExpr` and helpers): `match`, ternaries with
   complex branches, logical operators with complex operands, calls/arrays/
   objects with complex children, and assignments/updates with computed targets
   are lowered to statements using fresh temporaries (`__tied_N`). `materialize`
   evaluates an inline or complex expression once into a `const` or temporary.

Evaluation order is left-to-right throughout:

- Call arguments, array elements, object fields, and enum payloads are
  materialized in source order.
- Logical operators with complex operands lower to `if` statements so the
  right side is only evaluated when required.
- Assignment prepares the target place (including array/index temporaries),
  reads the old value for compound assignments, then evaluates the right side,
  then stores. Bounds checks happen in `__tiedIndex` / `__tiedSet`.

### C-style for loops

- The init declaration/expression is emitted in an enclosing block for scope.
- If the condition is inline, it remains in the native `for` header. If the
  condition is complex, its statements are emitted at the top of the loop body
  and checked with a temp before the body.
- If the update is inline (the common case: `i++`, `i += 1`, a call), it stays
  in the native `for` header, so `continue` runs it automatically.
- If the update is complex (e.g. `i = i + match (...) { ... }`), the generator
  emits `while (true)` with a labeled block around the body. A `continue`
  targeting that loop is lowered to `break <label>;`, after which the update
  statements run before the next iteration. Nested loops push their own context,
  so their `continue` still targets the correct loop.
- `break` remains a normal `break;` and exits the enclosing loop.

### Hygiene

- User identifiers cannot start with `__tied`; the compiler reserves that
  prefix for temporaries, labels, and helpers (`__tiedPanic`, `__tiedIndex`,
  `__tiedSet`).
- Helpers reference `globalThis.Error`, `globalThis.Number`, and
  `globalThis.RangeError`; `globalThis` and `console` cannot be user names.
- The entire output is a strict-mode IIFE. Top-level functions are local to the
  IIFE, so user functions named `Error`, `Number`, or `RangeError` cannot shadow
  the real globals used by helpers, and generated scripts do not pollute the
  global object.

### Enums and objects at runtime

- Enums are `{ tag: "Enum.Variant", values: [...] }` objects. Unit variants use
  an empty `values` array. Match compiles to a tag comparison chain, binds
  payload elements to local constants, and ends with a defensive helper throw
  when every variant is covered and no `_` arm exists.
- Generic type parameters and arguments are completely erased during codegen.
  `Option<number>` and `Option<string>` both compile to the same
  `{ tag: "Option.Some", values: [...] }` shape as a non-generic v0.2 enum, and
  generic functions emit ordinary JavaScript `function` declarations.
- Object shapes are plain objects and arrays are plain arrays. `const` is not
  enforced by `Object.freeze`; it is enforced statically by the checker.

## Testing strategy

- **Lexer tests** check token kinds/values/spans, longest-match equality and
  update operators, and lexical diagnostics.
- **Parser tests** inspect AST shapes for JS-style functions, control flow,
  ternary precedence, object literals, `match`, loose-equality rejection, and
  syntax errors.
- **Checker tests** cover every diagnostic family, const/let/loop/match
  mutability, structural object shapes, match exhaustiveness, void rules,
  generic declaration/type-argument/inference diagnostics, and warning behavior.
- **Runtime tests** compile programs with the public API and execute generated
  JavaScript in `node:vm`, checking output, evaluation order, short-circuiting,
  complex for-update `continue` behavior, runtime bounds checks, panics, helper
  hygiene, recursive generic enums, and generic erasure to tagged objects.
- **CLI tests** exercise `runCli` with injected IO in temporary directories for
  build/check/run, option errors, warnings, and exit codes.
- **Example tests** compile every file in `examples/` with zero diagnostics and
  assert its output.
- **Rust core tests** (`cargo test`) cover lexer token/value/span behavior,
  lexical recovery, AST JSON round-tripping, parser diagnostics, checker
  diagnostics and sorting, warning denial, generic code generation, and lowered
  bounds-checked updates / labeled loop continues directly against the core.
- **Native boundary** is exercised transitively by the full JS suite: wrappers
  call `lexJson`, `parseTokensJson`, and `compileJson`, so parser AST shapes,
  diagnostics, warning behavior, generated JavaScript, CLI output, and runtime
  behavior are all verified through the real `.node` addon.

## Where to extend next

The ordered plan, with scope and exit criteria per release, lives in
[`ROADMAP.md`](../ROADMAP.md). Generic type parameters are implemented in
v0.3. First-class functions (function types, arrows, const-only closures) landed in v0.4. Next in dependency order are modules
and the standard library, data modeling and richer matching, a defined
aliasing/memory model, tooling and explicit JavaScript interop, then a stable
1.0 release.

The checker's expression-to-type map and `variantUses` map are already the
main prerequisites for typed emit tooling such as source maps and a language
server.
