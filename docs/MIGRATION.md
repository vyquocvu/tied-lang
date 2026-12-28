# Migrating from v0.2-era programs

Programs written for v0.2 compile unchanged on 1.0 with these differences:

1. **Value semantics**: assigning an object/array to another binding now copies
   it (`b = a; b.x = 1` no longer changes `a`). Remove code that relied on
   aliasing. See [MEMORY_MODEL.md](MEMORY_MODEL.md).
2. **Primitive `match`**: `match` on `number`/`string`/`boolean` is now valid
   (exhaustiveness is enforced), so tests that expected an error for it must
   change.
3. **`readonly` fields** are new syntax; existing type aliases are unaffected.
4. **Contextual keywords** `import`, `export`, `from`, `as` can still be used as
   identifiers outside import/export declarations.
5. Generic functions cannot be used as first-class values (`E0226`); wrap them
   in an annotated arrow function.
