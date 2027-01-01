# Umbrella CLI Specification (`code-review`)

## 1. Purpose

`code-review` is the thin umbrella binary and library crate that assembles the workspace subcommands (`check`, `configure-lints`, `coverage`) alongside upstream standalone tools (`purist`, `api-manifest`) into a single consistent CLI.

## 2. Contract

- **Library & CLI Surface**: The authoritative public library and CLI surface is tracked in [API.md](API.md).
- **Global Options**: Propagates top-level output format selection (`console`, `json`, `markdown`) to subcommands that do not override it explicitly.
- **Uniform Exit Codes**:
  - `0`: Subcommand completed cleanly.
  - `1`: Quality violations, lint findings, API drift, or coverage threshold failures.
  - `2`: Operational, configuration, VCS, or I/O errors.

## 3. Invariants

1. **Thin Delegation Layer**: `code-review` contains no domain-specific analysis logic of its own; it delegates directly to subcommand crates and maps their typed errors to consistent exit codes.
2. **Optional Terminal Rendering**: Rich diagnostic rendering is gated behind the default `fancy` feature (required only by the binary target) so library consumers can opt out.
3. **Minimal Public API**: Only the top-level CLI parser, subcommand dispatch enum, and error enum are exported and tracked in [API.md](API.md).
