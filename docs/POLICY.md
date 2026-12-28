# Compatibility policy

## Semantic versioning

TiedScript follows [semver](https://semver.org) from 1.0.0:

- **Patch**: bug fixes, diagnostics wording, performance; generated JavaScript
  may change as long as observable behaviour does not.
- **Minor**: new syntax, types, builtins, stdlib modules and new diagnostic
  codes. Programs that compiled without errors on 1.x keep compiling.
- **Major**: removal or semantic change of anything documented in the README
  language reference.

New **warnings** may appear in minor releases; they never turn a successful
compile into a failure unless the user opts in with `--deny-warnings`.

## Diagnostic codes

Codes (`E0xxx`, `W0xxx`) are append-only: a code is never reused for a
different problem and never renumbered. Message text and notes may be
improved in any release; tools should match on the code, not the text.
A code may be retired (documented as "no longer emitted") but not recycled.

## Runtime helpers

Generated JavaScript has no runtime dependencies. Helper function names are
prefixed `__tied` and are private implementation details.
