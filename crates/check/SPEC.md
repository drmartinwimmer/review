# Check Aggregator Specification (`code-review-check`)

## 1. Purpose

`code-review-check` is the unified quality aggregator of the `code-review` toolkit. It coordinates formatting, compiler/Clippy lints, `purist` AST analysis, dependency security auditing, Markdown/TOML/JSON checks, and `api-manifest` drift verification across a Cargo crate or workspace, returning structured `miette` diagnostics.

## 2. Covered Checks

1. **Rust Formatting**: Verifies rustfmt compliance (`cargo fmt`).
2. **Compiler, Clippy & Cargo Lints**: Runs `cargo clippy` across all targets and features, capturing both compiler/Clippy diagnostics and Cargo manifest lints.
3. **Purist AST Rules**: Runs `purist` static analysis rules in-process.
4. **Dependency Security Audit**: Scans `Cargo.lock` via `cargo audit` (with automatic offline retry when fetching fails).
5. **Markdown, TOML & JSON**: Runs external formatters (`prettier`, `mdformat`, `taplo`) when available, falling back to in-process syntax validation for TOML/JSON or skipping cleanly for Markdown.
6. **Public API Drift**: Verifies checked-in `API.md` / `API.json` manifests via `api-manifest` in-process.
7. **VCS Changed-File Filtering**: Optionally scopes reported diagnostics to files modified, added, copied, or renamed in the active VCS working copy while preserving span-less workspace diagnostics. Supports Jujutsu (`jj`); Git (`git`) support is planned and not yet implemented.

## 3. Contract

- **Library & CLI Surface**: The authoritative public library and CLI surface is tracked in [API.md](API.md).
- **Output Formats**: Supports `console`, `json`, and `markdown` rendering via `miette` and a Markdown summary table.
- **Exit Codes**:
  - `0`: Completed with no findings meeting or exceeding the configured failure threshold (`warnings` or `errors`).
  - `1`: One or more findings met or exceeded the failure threshold.
  - `2`: Operational failure (missing target path, API manifest error, VCS failure, or I/O error).

## 4. Invariants

1. **Direct `miette` Diagnostics**: All tool findings are concrete `miette::Diagnostic` types flattened into a single top-level enum, embedding upstream `purist` and `api-manifest` diagnostics directly without adapter wrappers or duplicated fields.
2. **Centralized Subprocess Execution**: All external command invocations are isolated in dedicated tool modules.
3. **Graceful Degradation**: Missing optional tools (`prettier`, `mdformat`, `taplo`, `cargo-audit`) or missing `Cargo.lock` degrade cleanly without crashing the aggregator.
4. **No Library Output Side Effects**: Library execution returns diagnostics or writes only to an injected writer rather than printing directly to stdout/stderr.
5. **Optional Fancy Rendering**: Terminal rendering dependencies are gated behind the default `fancy` feature (required only by the binary target).

## 5. Design Decisions

- [0001 — Adopt `miette::Diagnostic` Directly](decisions/0001-adopt-miette-diagnostics-directly.md)
- [0002 — Centralized Tool Execution and Graceful Degradation](decisions/0002-centralized-tool-execution-and-graceful-degradation.md)
