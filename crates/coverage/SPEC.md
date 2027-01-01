# Code Coverage Engine Specification (`code-review-coverage`)

## 1. Purpose

`code-review-coverage` automates LLVM source-based code coverage collection, reporting, and minimum coverage gating across a Cargo crate or workspace using `cargo-llvm-cov`.

## 2. Contract

- **Library & CLI Surface**: The authoritative public library and CLI surface is tracked in [API.md](API.md).
- **Metrics & Outputs**: Reports workspace-wide and deterministically sorted per-file line, function, branch, and region coverage in console, JSON, and optional LCOV formats.
- **Exit Codes**:
  - `0`: Coverage collection succeeded and line coverage met or exceeded any configured threshold.
  - `1`: Measured line coverage fell below the configured threshold.
  - `2`: Operational failure (missing target path, `cargo-llvm-cov` failure, malformed output, or I/O error).

## 3. Invariants

1. **Centralized Process Execution**: Subprocess invocations of `cargo llvm-cov` are isolated in a dedicated tool module.
2. **Graceful Missing-Branch Handling**: When branch instrumentation is inactive, branch coverage defaults cleanly to `0.0` rather than failing parsing.
3. **No Library Output Side Effects**: Report rendering writes to injected `std::io::Write` streams rather than printing directly in library functions.
4. **Minimal Public API**: The crate root acts strictly as a module declaration and re-export facade tracked in [API.md](API.md).
