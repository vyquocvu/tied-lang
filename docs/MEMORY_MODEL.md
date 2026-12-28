# TiedScript Memory & Aliasing Model (v0.7)

## Options Considered

1. **Value semantics (clone on alias):**
   Assigning an object or array from an existing binding/field/element produces an independent copy (`__tiedClone`). Mutations through one `let` binding never leak through another binding.
2. **Ownership and borrow checking (Rust-style):**
   Static affine types with `&T` / `&mut T` lifetimes. Strongest zero-copy guarantees, but adds significant syntax and complexity to a JavaScript-shaped language.
3. **Explicit reference semantics:**
   Shared mutable references by default, with explicit `clone()` calls. Leaves the alias hole open by default.

## Decision

TiedScript v0.7 adopts **value semantics** for objects and arrays:
- Primitives (`number`, `string`, `boolean`) and functions are already value/immutable.
- Copying an `Object` or `Array` from an existing binding, field, or index expression into a new variable (`let b = a;`) clones the aggregate via `__tiedClone`.
- Literals (`{ ... }`, `[ ... ]`) are freshly allocated and do not need cloning.
- `__tiedClone` is emitted only when used, keeping generated JavaScript dependency-free.

## Where copies happen

Aggregates (objects and arrays) are copied with `__tiedClone` whenever a value is
read from an existing place (identifier, field, or element) and then stored
somewhere else: variable initializers, plain assignment (`b = a`,
`xs[i] = a`), array/object literal elements, enum payloads, call arguments and
`return`. Fresh values (literals, call results) are never copied twice.

## Numeric model

TiedScript has a single `number` type backed by a JS IEEE-754 double. There is
no integer type; integer-looking results are only exact up to 2^53. Division by
zero follows JS (`Infinity`/`NaN`); array indexing is bounds-checked at runtime
and panics with a descriptive message.
