# 0001: Adopt `miette::Diagnostic` Directly

## Status

Accepted

## Context

Previously, `code-review-check` relied on legacy string-typed `purist::Diagnostic` and `purist::DiagnosticReport` structs as its universal diagnostic representation. Every tool runner mapped findings into untyped string fields (`rule`, `message`, `suggested_fix`), and downstream consumers could not pattern-match structured tool diagnostics or integrate with the standard Rust `miette` ecosystem.

Meanwhile, both `purist` (0.12+) and `api-manifest` (0.5+) migrated to concrete `miette::Diagnostic` enums (`PuristDiagnostic` and `ApiManifestDiagnostic`). Wrapping those types in custom adapter structs, copying fields between diagnostic types, or duplicating `DiagnosticReport` / `annotate-snippets` rendering pipelines inside `code-review-check` would introduce substantial boilerplate and unnecessary dependencies.

## Decision

Adopt `miette::Diagnostic` directly in `code-review-check` as a deliberate breaking change:

1. **Concrete per-tool `miette::Diagnostic` enums flattened into `CheckDiagnostic`**:
   - Define lightweight, concrete diagnostic enums deriving `thiserror::Error` and `miette::Diagnostic` for tools orchestrated by `code-review-check` (`FmtDiagnostic`, `ClippyDiagnostic`, `AuditDiagnostic`, `MarkdownDiagnostic`, `TomlDiagnostic`, `JsonDiagnostic`), avoiding redundant fields (such as duplicating file paths alongside `Span`).
   - Embed `purist::PuristDiagnostic` and `api_manifest::ApiManifestDiagnostic` directly as transparent variants of `CheckDiagnostic` (`#[error(transparent)]`, `#[diagnostic(transparent)]`) with zero wrapper structs or field copying.
2. **Return `Vec<CheckDiagnostic>` directly**:
   - `CheckCommand::execute` returns `Result<Vec<CheckDiagnostic>, CheckError>` directly, eliminating bespoke `DiagnosticReport`, `ReportSummary`, and `SerializedDiagnostic` wrapper structs.
3. **Render with `miette` natively**:
   - Console output renders via `miette::Report` (with `miette/fancy`, `purist/fancy`, and `api-manifest/fancy` gated behind the default `fancy` feature and `required-features = ["fancy"]` on binary targets).
   - JSON output renders via `miette::JSONReportHandler`.
   - Markdown output renders a concise summary table reading metadata exclusively through the `miette::Diagnostic` trait.
   - Avoid pulling in `annotate-snippets`, `anstyle`, or `anstyle-query` in `code-review-check`.

## Consequences

### Positive

- **Minimal, readable codebase**: Eliminates hundreds of lines of duplicated report containers, JSON serialization adapters, `api-manifest` conversion boilerplate, and custom terminal rendering code.
- **Zero-copy upstream integration**: `PuristDiagnostic` and `ApiManifestDiagnostic` preserve their full `miette` source snippets, codes, severities, and help metadata directly inside `CheckDiagnostic`.
- **Lean library footprint**: Downstream library callers can disable default features (`default-features = false`) to receive structured `miette::Diagnostic` values without terminal rendering dependencies.

### Negative / Trade-offs

- **Breaking library API change**: Replaces `purist::DiagnosticReport` and legacy untyped diagnostic APIs with `Vec<CheckDiagnostic>` and `render_diagnostics`.
- **Changed console and JSON wire formats**: Console output uses `miette`'s graphical handler and JSON output uses `miette::JSONReportHandler` arrays rather than the legacy `annotate-snippets` / custom summary schema.
