# 0002: Centralized Tool Execution and Graceful Degradation

## Status

Accepted

## Context

`code-review-check` orchestrates both required Rust toolchain commands (`cargo fmt`, `cargo clippy`) and optional external tools (`cargo audit`, `prettier`, `mdformat`, `taplo`, `jj`, and planned `git`). Scattering `std::process::Command::new` calls across command orchestration logic makes process handling inconsistent and violates `purist::centralized_command_execution`. At the same time, developer environments and sandboxes may lack optional formatters or network access for security advisory fetches.

## Decision

1. **Centralized tool modules**: Isolate all `std::process::Command::new` invocations inside `crates/check/src/tools/` (`cargo_fmt`, `cargo_clippy`, `cargo_audit`, `markdown`, `toml`, `json`, `vcs_jj`, and shared helpers in `file_utils`). In-process library checks (`purist::PuristEngine` and `api_manifest::ApiManifest`) are invoked directly without subprocess wrappers.
2. **Graceful degradation for optional tools**:
   - Probe optional binaries (`prettier`, `mdformat`, `taplo`) before invoking them.
   - Fall back to in-process syntax validation (`toml_edit` for TOML, `serde_json` for JSON) when external formatters are absent, and skip Markdown formatting cleanly when neither `prettier` nor `mdformat` is installed.
   - When `cargo audit` fails with empty output (e.g., offline or lock contention), automatically retry with `--no-fetch`; when `Cargo.lock` or `cargo-audit` is missing, emit an `Advice` diagnostic (`AuditDiagnostic::Skipped`) rather than failing the check run.
3. **VCS `--changed-only` filtering**: Scope file-anchored diagnostics to files modified, added, copied, or renamed in the active working copy while preserving span-less workspace diagnostics. Currently implemented for Jujutsu via `jj --no-pager diff --summary`; Git (`git`) support is planned and not yet implemented.

## Consequences

### Positive

- **Predictable environment behavior**: Runs reliably in offline sandboxes, CI containers, and minimal developer setups.
- **Testable parsing**: Each tool module separates pure output parsing from subprocess invocation so parsers are unit-tested deterministically without spawning external binaries.
- **Static hygiene compliance**: Satisfies `purist::centralized_command_execution` and avoids unbuffered library stdout/stderr side effects.

### Negative / Trade-offs

- Missing optional formatters only catch syntax errors (for TOML/JSON) or skip checks (for Markdown), so full formatting enforcement still relies on having those tools installed in CI and the Nix devShell.
