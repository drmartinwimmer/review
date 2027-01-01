# 0002: Minimal Public API Facade Tracked by `API.md`

## Status

Accepted

## Context

Workspace crates in `code-review` serve both as CLI binaries and as Rust libraries. Exporting internal tool runners, output parsers, VCS helpers, deprecated aliases, and dozens of trivial getters/setters inflates `API.md`, couples callers to internal orchestration details, and creates unnecessary SemVer maintenance burden.

## Decision

1. **Minimal crate-root facade**: Keep internal modules private and selectively `pub use` only the essential entry points, error types, and diagnostic/report types needed by embedders and CLI consumers.
2. **Free functions over single-field wrapper structs**: Prefer crate-private functions (or direct calls to upstream libraries like `purist` and `api-manifest`) over public single-field `*Runner` wrapper structs.
3. **Automated manifest enforcement**: Track every workspace crate's public library and CLI surface in a checked-in `API.md` verified in CI via `code-review api check`.

## Consequences

### Positive

- **Freedom to refactor internals**: Internal tool invocations, parsers, and helper modules can evolve without breaking SemVer compatibility.
- **Concise, reviewable `API.md`**: Pull request diffs surface genuine contract changes rather than internal churn.
- **Consistent across the ecosystem**: Matches the minimal facade conventions established in `purist` and `api-manifest`.

### Negative / Trade-offs

- External callers cannot invoke internal tool parsers or runners directly without an intentional public API expansion.
- Intentional public API or CLI changes require regenerating `API.md` before CI passes.
