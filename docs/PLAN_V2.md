# TiedScript v2 Improvement Plan (TS Ergonomics + Rust & Blood Safety)

## Goals
1. **TypeScript-level Ergonomics:** Contextual typing for arrows, `?` / `??` operators, UFCS/pipe chaining, error-recovering parser, and type-aware multi-file LSP.
2. **Rust-level Type Safety:** Sound `readonly` enforcement (`E0242`), explicit integer/float numeric types, trait bounds on generics, and C11 monomorphization.
3. **Blood-inspired Safety & Verification:** Call-site ownership without `'a` lifetimes (`x`, `mut x`, `move x`), linear types with `defer`/`errdefer`, typed effects (`needs`/`provide`), refinement types (`where`), incremental checking, and property-based testing with shrinking (`--replay`).

## Phases
- **Phase 0 (v0.9.2) — Soundness & Modularization:**
  - Enforce `readonly` in `types.rs` (`same_type`, `is_assignable`) with `E0242`.
  - Modularize `crates/tiedscript_native/src/checker.rs` into `crates/tiedscript_native/src/checker/{mod,env,resolve,stmt,expr,calls,ops,pat_match}.rs`.
  - Sync `README.md`, `ROADMAP.md`, and `docs/ARCHITECTURE.md`.
- **Phase 1 (v0.10.0) — TS-like DX & Tooling:**
  - Error-recovering parser (`parser.rs`).
  - Type-aware symbol/expression query API (`lib.rs`) + upgraded `src/lsp.ts` (local hover, scope-aware references/rename, dot-completion).
  - Contextual arrow typing, `?` error propagation, `??` fallback, and UFCS/pipe chaining.
- **Phase 2 (v0.11.0) — Rust-grade Numerics & Traits:**
  - `i32`, `i64`, `u32`, `u64`, `f64` (`number` alias) with checked arithmetic (`E0243`).
  - `trait` declarations, generic bounds (`E0244`), `@derive(Eq, Display, Clone)`, C11 monomorphization.
- **Phase 3 (v0.12.0) — Ownership without `'a` & Linear Types:**
  - `f(x)` read borrow, `f(mut x)` exclusive borrow, `f(move x)` ownership transfer (`E0250`–`E0253`).
  - `linear type` + `defer`/`errdefer`; replace C11 global bump arena with deterministic scope-based drop.
- **Phase 4 (v0.13.0) — Typed Effects & Refinement Types:**
  - `capability` + `needs { ... }` / `provide { ... }` (`E0260`–`E0262`) over `std/fs`, `std/time`, `std/env`, `std/io`, `std/async`, and `Ffi`.
  - Refinement types `where` (`E0270`–`E0272`), auto-generated `.check()` integrated with `__tiedCheckSchema`, and refined exhaustive `match`.
- **Phase 5 (v1.0.0) — Incremental Engine & Built-in Verification:**
  - Query-based incremental compilation (`InterfaceHash` / `BodyHash`) and selective `tied test --changed`.
  - Property-based testing with shrinking + `--replay`, `std/verify`, and offline `tied guide`.
