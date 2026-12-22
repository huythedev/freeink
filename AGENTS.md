# Rules for AI agents and contributors

Read [docs/DEVELOPING.md](docs/DEVELOPING.md) before changing code: it says what belongs where, how to test, and how notes are stored. Releases follow [docs/GITHUB-RELEASES.md](docs/GITHUB-RELEASES.md). Update these documents instead of adding new ones. These rules apply to every change.

## Codebase Maintainability Rules

- Prefer simplicity over cleverness.
- Reuse existing implementations before introducing new ones.
- Remove obsolete code when replacing an implementation.
- Never introduce unnecessary abstractions, wrappers, or dependencies.
- Keep modules focused and responsibilities clearly separated.
- Fix root causes rather than accumulating workarounds.
- Preserve architectural boundaries between crates.
- Avoid speculative features and premature optimization.
- Require regression tests for behavioral changes.
- Keep architecture documentation synchronized with the implementation.
- Explain significant increases in codebase complexity.
- Treat maintainability as a core requirement, not an optional improvement.

**The goal is not to minimize lines of code, but to minimize unnecessary complexity.**
