# 0001: Modular Workspace and Subcommand Crates

## Status

Accepted

## Context

The `code-review` toolkit spans several distinct concerns: lint configuration in `Cargo.toml`, unified check aggregation, source-based coverage reporting, AST hygiene linting (`purist`), and public API manifest auditing (`api-manifest`). Putting all functionality into a single monolithic crate would bloat compile times, entangle dependencies (such as `toml_edit`, `clapback`, and `miette`), and prevent reuse of individual subcommands as standalone libraries or binaries.

## Decision

Organize the repository as a Cargo workspace with focused subcommand crates assembled under a thin umbrella crate (`crates/code-review`):

- `crates/code-review-check` (`crates/check`): Quality check aggregator and unified diagnostic model.
- `crates/code-review-configure-lints` (`crates/configure-lints`): `Cargo.toml` lint preset injector/remover.
- `crates/code-review-coverage` (`crates/coverage`): `cargo-llvm-cov` coverage runner and threshold gate.
- External standalone crates (`purist`, `api-manifest`): Consumed as regular versioned dependencies rather than vendored duplicates, and exposed directly as subcommands of `code-review`.

## Consequences

### Positive

- **Clear boundaries**: Each subcommand owns its dependencies, tests, `SPEC.md`, and `API.md`.
- **Composability**: Downstream Rust tools can depend on an individual crate (e.g., `code-review-check`) without pulling in unrelated subcommands.
- **Shared upstream improvements**: Enhancements to `purist` and `api-manifest` flow into `code-review` through standard Cargo dependency upgrades.

### Negative / Trade-offs

- Workspace dependency management requires coordinating versions across `Cargo.toml`, `Cargo.lock`, and Release Please configuration.
- Breaking changes in upstream crates (`purist`, `api-manifest`) require coordinated updates in `code-review-check` and `code-review`.
