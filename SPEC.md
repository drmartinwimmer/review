# Code Review Toolkit Specification

## 1. Overview

**`code-review`** is a modular Rust quality, static analysis, API drift auditing, coverage gating, and AI-assisted review toolkit. It pairs focused CLI/library crates with curated developer review skills and an automated evaluation suite to give both human developers and AI coding agents fast, deterministic quality feedback.

## 2. Goals

1. **Unified Quality Gate (`check`)**: Coordinate formatting, compiler/Clippy lints, architectural AST analysis, dependency security auditing, Markdown/TOML/JSON verification, and public API drift checks behind one CLI and embeddable library.
2. **Standardized Diagnostics**: Represent check findings using concrete, strongly typed `miette` diagnostics with source locations, severities, stable codes, and actionable remediation guidance, supporting console, JSON, and Markdown output.
3. **Composable Hygiene Tooling**: Provide focused subcommands for strict `Cargo.toml` lint configuration (`configure-lints`), AST linting (`purist`), public API manifest auditing (`api`), and source-based coverage gating (`coverage`).
4. **Minimal, Maintainable Codebase**: Keep dependencies lean, internal modules private, and public APIs minimal and tracked via checked-in `API.md` manifests.
5. **Review Skills & Evaluations**: Maintain composable thematic review skills (`skills/`) and an evaluation harness (`evals/`) to measure and improve agentic review quality.
6. **Self-Compliance**: The repository dogfoods its own toolkit and quality checks with zero violations.

## 3. Non-Goals

- **Replacing standard Rust tooling**: `code-review` orchestrates and supplements `rustc`, Clippy, and `rustfmt` rather than reimplementing compiler checks.
- **Preserving deprecated pre-1.0 API shims**: Pre-1.0 crates favor clean, minimal APIs over backwards-compatibility aliases.
- **Dynamic plugin runtimes**: Subcommands and checkers are statically integrated workspace crates and well-known external CLI tools.

## 4. User-Facing Contract

### Subcommands

- **`code-review check`**: Runs configured quality checks, optionally scoped to modified files in the active VCS working copy (Jujutsu; Git support planned, not yet implemented), and fails on threshold-exceeding findings.
- **`code-review configure-lints`**: Injects or removes strict Rust, Cargo, and Clippy lint presets in `Cargo.toml`.
- **`code-review purist`**: Runs AST-based architectural and style lints.
- **`code-review api`**: Generates and verifies public API manifests (`API.md` / `API.json`).
- **`code-review coverage`**: Collects LLVM source-based coverage metrics and enforces minimum coverage thresholds.

### Exit Codes

| Exit Code | Meaning                                                                   |
| --------- | ------------------------------------------------------------------------- |
| `0`       | Command succeeded with no threshold-exceeding violations or drift.        |
| `1`       | Quality violations, lint findings, API drift, or coverage gate failure.   |
| `2`       | Operational failure (missing path, invalid arguments, VCS, or I/O error). |

## 5. Core Invariants

1. **Direct Upstream Integration**: Upstream `miette` diagnostics from `purist` and `api-manifest` are embedded directly without lossy adapter layers or duplicated diagnostic structs.
2. **Centralized Process Execution**: External subprocess invocations are isolated in dedicated tool modules rather than scattered across domain logic.
3. **Graceful Degradation**: Missing optional external tools degrade cleanly instead of crashing quality runs.
4. **Minimal, Tracked Public APIs**: Every workspace crate maintains a minimal crate-root facade tracked by its checked-in `API.md` and verified in CI.
5. **Optional Terminal Rendering**: Rich terminal rendering is gated behind a default feature required only by binaries, keeping library builds lightweight when opted out.
6. **Zero-Violation Quality Bar**: All workspace crates pass formatting, strict lints, AST rules, API drift checks, tests, security audits, and Nix flake verification.

## 6. Crate Specifications & Design Decisions

### Crate Specifications

- [Umbrella CLI (`crates/code-review/SPEC.md`)](crates/code-review/SPEC.md)
- [Check Aggregator (`crates/check/SPEC.md`)](crates/check/SPEC.md)
- [Lint Configurator (`crates/configure-lints/SPEC.md`)](crates/configure-lints/SPEC.md)
- [Code Coverage Engine (`crates/coverage/SPEC.md`)](crates/coverage/SPEC.md)

### Other Specifications

- [Release Pipeline (`docs/release_pipeline.spec.md`)](docs/release_pipeline.spec.md)
- [Feedback Distillation Skill (`skills/distilling-feedback/SPEC.md`)](skills/distilling-feedback/SPEC.md)

### Workspace Design Decisions

- [0001 — Modular Workspace and Subcommand Crates](decisions/0001-modular-workspace-and-subcommand-crates.md)
- [0002 — Minimal Public API Facade Tracked by `API.md`](decisions/0002-minimal-public-api-tracked-by-api-md.md)
