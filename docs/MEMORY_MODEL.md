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
