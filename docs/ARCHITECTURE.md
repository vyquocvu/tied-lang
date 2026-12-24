# Architecture

TiedScript is a single-pass-per-stage compiler:

```text
source text
  └─ lexer.ts      tokens + lexical diagnostics (E0001–E0005)
       └─ parser.ts       Program AST (throws ParseError on first syntax error)
            └─ checker.ts     typed AST facts + diagnostics (E02xx, W03xx)
                 └─ codegen.ts    JavaScript text
```

`compiler.ts` orchestrates the stages and is the only place that decides
whether code generation is allowed. `index.ts` is the public API; `cli.ts` and
`bin.ts` are thin layers over it.

## Source of truth

- **`ast.ts`** contains only syntax: spans, names, and node shapes. There are no
  types or resolved symbols on AST nodes.
- **`diagnostics.ts`** owns `Span`, `SourceFile` (line-start table and
  line/column lookup), `Diagnostic`, and Rust-style rendering. Diagnostics are
  sorted by source offset, with errors before warnings at the same offset.
- **`checker.ts`** returns `{ diagnostics, types }` where `types` maps each
  expression node to its checked type. Code generation consumes that map; the
  AST itself is not mutated.

## Lexer and parser

The lexer is hand-written and recovers from lexical errors, so a file can
report several bad characters, malformed numbers, and strings in one pass.
Numbers use strict decimal/base-prefixed syntax with limited underscore
separators and must be finite. `1..2` is deliberately tokenized as
`number(1)`, `..`, `number(2)`, not as a malformed float.

The parser is recursive descent with precedence climbing written as one small
method per precedence level. It throws a `ParseError` carrying a single
diagnostic; there is no recovery inside the parser.

Notable grammar decisions:

- Blocks have statements plus an optional tail expression. A block-like
  expression without a semicolon at the end of a block is the tail; the same
  expression followed by a statement or `;` is a statement.
- `for name in expr { ... }` is a for-each loop; `for name in start..end { ... }`
  and `start..=end` are numeric range loops. Both are recognized after parsing
  the first header expression.
- Struct literals are suppressed while parsing condition/scrutinee/loop-header
  expressions. Parentheses re-enable them, avoiding the classic
  `if x { ... }` ambiguity without a fully context-sensitive parser.
- Reserved names (JavaScript reserved words, `console`, `globalThis`,
  `__tied*`, `__proto__`) are rejected while parsing declarations and bindings.

## Type checker

The checker runs in phases:

1. Collect struct/enum names (duplicate and empty checks).
2. Resolve struct field and enum payload types (forward references work
   because all type names were collected first).
3. Collect function signatures.
4. Validate `main` (`fn main()`, no parameters, no return type).
5. Check each function body.

Type representation (`types.ts`) is intentionally tiny: primitives, arrays, and
named struct/enum references. `isAssignable(from, to)` is the single source of
truth for compatibility; `never` is assignable to everything and `error` is a
recovery type that suppresses cascades.

Scope and mutability live entirely in the checker:

- A stack of lexical scopes holds `LocalInfo`: type, mutability, kind
  (`let`/`param`/`for`/`match`), declared span, used flag, mutated flag.
- Assignment targets are resolved through `resolveAssignTarget`, which walks
  identifier/field/index chains to find the root binding, enforces `let mut`,
  and records types for target subexpressions so code generation can use them.
- On scope exit, unused-binding (`W0301`) and unnecessary-`mut` (`W0302`) warnings
  are emitted.
- Statement checking returns a type so blocks detect divergence: `never` from
  `return`, `break`, `continue`, `panic`, or control flow where every branch
  diverges marks the rest of a block unreachable (`W0303`).

Specific semantic checks worth knowing:

- `match` exhaustiveness tracks covered variant names per scrutinee enum.
  Duplicate coverage, arms after `_`, wrong enum names, unknown variants, and
  payload binding arity are all checked before deciding exhaustiveness.
- `if` with `else` unifies branch types (with `never` adapting); without `else`
  the body must be `void`/diverging and the result is `void`.
- Function bodies are checked without an expected type, then compared against
  the return type. This keeps “missing return” (`E0211`) distinct from ordinary
  type mismatches (`E0201`).
- `break`/`continue` check a loop-depth counter. For `while`, it is active while
  checking the condition and body; for range and for-each loops it becomes
  active only after the header expressions, so `break` in an endpoint cannot
  target the loop being defined.

## Code generation

The code generator is statement-oriented rather than an expression printer.
Its central problem is preserving native `return`, `break`, and `continue` when
they appear inside expressions (`let x = if c { break; } else { 1 };`,
`match` arms, block expressions). Wrapping expressions in immediately-invoked
arrow functions would break those constructs, so the generator lowers complex
expressions into statements instead.

There are two paths:

1. **Inline path** (`canInline` + `inlineJs`): literals, identifiers, field
   access, bounds-checked indexing, calls with inline arguments, struct/enum/
   array literals, unary/binary operators, and assignments to plain variable or
   field references are emitted as normal JavaScript expressions. This keeps
   common code readable.
2. **Complex lowering path** (`lowerExpr` and helpers): control flow (`if`,
   `while`, loops, `match`, block expressions), calls/arrays/structs with
   complex children, logical operators with complex operands, and assignments
   with computed targets are lowered to statements using fresh temporaries
   (`__tied_N`). Calls like `materialize(expr)` emit code that evaluates an
   expression once, in order, into a `const` or a lowered temporary.

Evaluation order is left-to-right throughout:

- Call arguments, array elements, struct fields, and enum payloads are
  materialized in source order before constructing the result.
- Logical operators with complex operands lower to `if` statements so the
  right side is only evaluated when required.
- Assignment prepares the target place (including array/index temporaries),
  reads the old value for compound assignments, then evaluates the right side,
  then stores. Bounds checks happen in `__tiedIndex` / `__tiedSet`.

Generated top-level names are namespaced/hygienic:

- User identifiers cannot start with `__tied`; the compiler reserves that
  prefix for temporaries and helpers (`__tiedPanic`, `__tiedIndex`,
  `__tiedSet`).
- Helpers reference `globalThis.Error`, `globalThis.Number`, and
  `globalThis.RangeError`, and `globalThis`/`console` cannot be user names.
- The entire output is a strict-mode IIFE, so top-level function declarations
  cannot pollute or clobber the real global object.

Scopes in generated JavaScript mirror language scopes with explicit braces:
function bodies get an inner block (allowing shadowing of parameters), loop
bodies get their own block, match arms are blocks for pattern bindings, and
block expressions emit their own braces.

## Testing strategy

- **Lexer tests** check token kinds/values/spans and lexical diagnostics.
- **Parser tests** inspect AST shapes for precedence, conditions, loops, match
  patterns, and syntax-error messages.
- **Checker tests** cover every diagnostic family, mutability rule, match
  exhaustiveness, void rules, and warning behavior.
- **Runtime tests** compile programs with the public API and execute generated
  JavaScript in `node:vm`, checking output, evaluation order, short-circuiting,
  runtime bounds checks, panics, and helper hygiene.
- **CLI tests** exercise `runCli` with injected IO in temporary directories for
  build/check/run, option errors, warnings, and exit codes.
- **Example tests** compile every file in `examples/` with zero diagnostics and
  assert its output.

## Where to extend next

- Ownership/borrow checking or copy-on-write value semantics for aggregates
  (the largest gap versus Rust).
- Warnings for unused functions/types, match ergonomics, and nested patterns.
- A module/import system and a small standard library.
- Integer types or range-bound validation for numeric `for` loops.
- Source maps and a formatter. The checker’s expression-to-type map is already
  the main prerequisite for typed emit tooling.
