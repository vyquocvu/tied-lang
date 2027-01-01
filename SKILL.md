---
name: tiedscript
description: Guide for writing, checking, and testing TiedScript (.tied) programs across V8 JavaScript and Native C11 targets.
---
# TiedScript Coding Agent Guide

## Core Language Rules
- **JavaScript-shaped, Rust/Blood-strict:** No `any`, `unknown`, `null`, `undefined`, classes, `this`, `==`/`!=`, or nested variable shadowing (`E0239`).
- **Deep `const` & `readonly` soundness (`E0242`):** `const` bindings are deeply immutable; `readonly` object fields cannot be assigned to mutable object types.
- **Error & Option Ergonomics:**
  - Use `?` to propagate `Result<T, E>` or `Option<T>` (`E0245`, `E0246`).
  - Use `??` for lazy fallback unwrapping on `Option<T>` or `Result<T, E>`.
  - Chain functions cleanly with pipe `|>`: `xs |> filter(...) |> map(...) |> sum`.
- **Explicit Numerics (`E0243`):** `number` (`f64`), `i32`, `i64`, `u32`, `u64`. No implicit mixing; convert explicitly via `i32(x)`, `i64(x)`, `u32(x)`, `u64(x)`, `f64(x)`. Integer arithmetic is checked for overflow and division by zero on both JS and C11.
- **Ownership without Lifetimes (`E0250`) & `defer`:**
  - Transfer ownership explicitly with `move x`; use-after-move is rejected (`E0250`) unless reassigned.
  - Use `defer { ... }` for LIFO cleanup on scope exit, `return`, and `?` early returns.
- **Typed Effects (`E0260`, `W0306`):** Declare capabilities with `function f(): T needs { Fs, Clock } { ... }`.
- **Refinement Types (`E0270`, `E0271`):** Constrain domains with `type Port = i32 where self >= 1 && self <= 65535;`.

## Fast Verification Commands
- `tied check <file.tied>` — type-check with Rust-style diagnostics
- `tied run <file.tied> --target native` — compile & run native C11 binary
- `tied test <file.tied> --target both` — verify JS & Native parity
- `tied guide [topic]` — offline reference (`syntax`, `ownership`, `effects`, `refinements`, `numerics`, `traps`)
