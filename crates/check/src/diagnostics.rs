use crate::tools::{
    AuditDiagnostic, ClippyDiagnostic, FmtDiagnostic, JsonDiagnostic, MarkdownDiagnostic,
    TomlDiagnostic,
};
use api_manifest::ApiManifestDiagnostic;
pub use miette::{Diagnostic, Severity};
use miette::{JSONReportHandler, LabeledSpan, Report, SourceSpan};
pub use purist::{OutputFormat, PuristDiagnostic, Span};
use std::io::{self, Write};
use std::path::Path;

pub(crate) fn span_labels(span: &Span) -> Box<dyn Iterator<Item = LabeledSpan> + '_> {
    Box::new(std::iter::once(LabeledSpan::underline(SourceSpan::from(
        span,
    ))))
}

/// Top-level `miette::Diagnostic` enum encompassing all findings produced by `code-review-check`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum CheckDiagnostic {
    /// Formatting violation from `cargo fmt`.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Fmt(#[from] FmtDiagnostic),

    /// Compiler, Clippy, or Cargo manifest lint diagnostic from `cargo clippy`.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Clippy(#[from] ClippyDiagnostic),

    /// AST static analysis diagnostic from `purist`.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Purist(#[from] PuristDiagnostic),

    /// Dependency security advisory or warning from `cargo audit`.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Audit(#[from] AuditDiagnostic),

    /// Markdown formatting or syntax diagnostic.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Markdown(#[from] MarkdownDiagnostic),

    /// TOML formatting or syntax diagnostic.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Toml(#[from] TomlDiagnostic),

    /// JSON formatting or syntax diagnostic.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Json(#[from] JsonDiagnostic),

    /// Public API manifest drift diagnostic from `api-manifest`.
    #[error(transparent)]
    #[diagnostic(transparent)]
    Api(#[from] ApiManifestDiagnostic),
}

impl CheckDiagnostic {
    /// Returns the file path associated with this diagnostic, if anchored to a file.
    pub fn file_path(&self) -> Option<&Path> {
        if let Some(span) = self.span() {
            return Some(span.file.as_path());
        }
        if let Self::Api(diag) = self {
            let name = api_manifest_name(diag);
            if !name.is_empty() {
                return Some(Path::new(name));
            }
        }
        None
    }

    fn span(&self) -> Option<&Span> {
        let span = match self {
            Self::Fmt(diag) => diag.span(),
            Self::Clippy(diag) => diag.span(),
            Self::Purist(diag) => Some(diag.span()),
            Self::Audit(diag) => diag.span(),
            Self::Markdown(diag) => Some(diag.span()),
            Self::Toml(diag) => Some(diag.span()),
            Self::Json(diag) => Some(diag.span()),
            Self::Api(_) => None,
        }?;

        if span.file.as_os_str().is_empty() {
            None
        } else {
            Some(span)
        }
    }

    fn markdown_location(&self) -> String {
        if let Some(span) = self.span() {
            format!(
                "`{}:{}:{}`",
                span.file.display(),
                span.start_line,
                span.start_col
            )
        } else if let Some(file) = self.file_path() {
            format!("`{}`", file.display())
        } else {
            "-".to_string()
        }
    }
}

fn api_manifest_name(diag: &ApiManifestDiagnostic) -> &str {
    match diag {
        ApiManifestDiagnostic::Removal { manifest, .. }
        | ApiManifestDiagnostic::BreakingModification { manifest, .. }
        | ApiManifestDiagnostic::Modification { manifest, .. }
        | ApiManifestDiagnostic::Addition { manifest, .. } => manifest.name(),
    }
}

pub(crate) fn count_by_severity(diagnostics: &[CheckDiagnostic]) -> (usize, usize, usize) {
    let mut errors = 0;
    let mut warnings = 0;
    let mut advice = 0;

    for diag in diagnostics {
        match diag.severity().unwrap_or(Severity::Warning) {
            Severity::Error => errors += 1,
            Severity::Warning => warnings += 1,
            Severity::Advice => advice += 1,
        }
    }

    (errors, warnings, advice)
}

/// Renders a slice of [`CheckDiagnostic`] findings to the given writer in the requested format.
pub fn render_diagnostics(
    diagnostics: &[CheckDiagnostic],
    format: OutputFormat,
    writer: &mut dyn Write,
) -> io::Result<()> {
    match format {
        OutputFormat::Console => render_console(diagnostics, writer),
        OutputFormat::Json => render_json(diagnostics, writer),
        OutputFormat::Markdown => render_markdown(diagnostics, writer),
    }
}

fn render_console(diagnostics: &[CheckDiagnostic], writer: &mut dyn Write) -> io::Result<()> {
    if diagnostics.is_empty() {
        return writeln!(writer, "No issues found.");
    }

    for diag in diagnostics {
        writeln!(writer, "{:?}", Report::new(diag.clone()))?;
    }

    Ok(())
}

fn render_json(diagnostics: &[CheckDiagnostic], writer: &mut dyn Write) -> io::Result<()> {
    let handler = JSONReportHandler::new();
    write!(writer, "[")?;
    for (idx, diag) in diagnostics.iter().enumerate() {
        if idx > 0 {
            write!(writer, ",")?;
        }
        let mut entry = String::new();
        handler
            .render_report(&mut entry, diag)
            .map_err(io::Error::other)?;
        write!(writer, "{entry}")?;
    }
    writeln!(writer, "]")
}

fn render_markdown(diagnostics: &[CheckDiagnostic], writer: &mut dyn Write) -> io::Result<()> {
    writeln!(writer, "# Diagnostic Report\n")?;

    if diagnostics.is_empty() {
        return writeln!(writer, "No issues found.");
    }

    writeln!(
        writer,
        "| Severity | Rule | Location | Message | Suggestion |"
    )?;
    writeln!(writer, "| --- | --- | --- | --- | --- |")?;

    for diag in diagnostics {
        let severity = diag.severity().unwrap_or(Severity::Warning);
        let code = diag
            .code()
            .map_or_else(|| "check::unknown".to_string(), |c| c.to_string());
        let location = diag.markdown_location();
        let message = diag.to_string().replace('|', "\\|").replace('\n', " ");
        let help = match diag.help().map(|h| h.to_string()) {
            Some(fix) => format!("`{}`", fix.replace('|', "\\|").replace('\n', " ")),
            None => "-".to_string(),
        };

        writeln!(
            writer,
            "| {severity:?} | `{code}` | {location} | {message} | {help} |"
        )?;
    }

    let (errors, warnings, advice) = count_by_severity(diagnostics);
    writeln!(
        writer,
        "\n**Summary**: {errors} error(s), {warnings} warning(s), {advice} advice"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use api_manifest::NamedSource;
    use googletest::prelude::*;
    use std::sync::Arc;

    #[googletest::test]
    fn flattened_check_diagnostic_delegates_miette_protocol() -> googletest::Result<()> {
        let audit = CheckDiagnostic::from(AuditDiagnostic::Vulnerability {
            package: "demo@0.1.0".to_string(),
            id: "RUSTSEC-2026-0001".to_string(),
            title: "demo vulnerability".to_string(),
            url: "https://rustsec.org/advisories/RUSTSEC-2026-0001".to_string(),
            fix: "Upgrade 'demo' to >=0.2.0".to_string(),
            span: Span::new("Cargo.lock", 1, 1, 1, 1),
        });

        verify_that!(
            audit.code().map(|c| c.to_string()),
            some(eq("audit::vulnerability"))
        )?;
        verify_that!(audit.severity(), some(eq(Severity::Error)))?;
        verify_that!(
            audit.help().map(|h| h.to_string()),
            some(eq("Upgrade 'demo' to >=0.2.0"))
        )?;
        verify_that!(
            audit.url().map(|u| u.to_string()),
            some(eq("https://rustsec.org/advisories/RUSTSEC-2026-0001"))
        )?;
        verify_that!(audit.file_path(), some(eq(Path::new("Cargo.lock"))))?;
        verify_that!(audit.source_code().is_some(), is_true())?;
        verify_that!(audit.labels().map(Iterator::count), some(eq(1)))?;

        let api = CheckDiagnostic::from(ApiManifestDiagnostic::Addition {
            surface: "Library".to_string(),
            name: "hello".to_string(),
            detail: "New function".to_string(),
            manifest: NamedSource::new("API.md", Arc::from("# API\n")),
            span: SourceSpan::new(0.into(), 0),
        });
        verify_that!(api.file_path(), some(eq(Path::new("API.md"))))?;
        verify_that!(
            api.code().map(|c| c.to_string()),
            some(eq("api::drift::addition"))
        )?;
        Ok(())
    }

    #[googletest::test]
    fn render_console_empty_diagnostics_reports_no_issues() -> Result<(), Box<dyn std::error::Error>>
    {
        let mut buffer = Vec::new();
        render_diagnostics(&[], OutputFormat::Console, &mut buffer)?;
        let output = String::from_utf8(buffer)?;
        expect_that!(output, contains_substring("No issues found."));
        Ok(())
    }

    #[googletest::test]
    fn render_console_formats_all_diagnostic_variants() -> Result<(), Box<dyn std::error::Error>> {
        let diags = vec![
            CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
                span: Span::new("src/main.rs", 12, 1, 12, 1),
            }),
            CheckDiagnostic::from(ClippyDiagnostic::CompilerMessage {
                code: "clippy::unwrap_used".to_string(),
                severity: Severity::Warning,
                message: "used `unwrap()` on an `Option` value".to_string(),
                span: Some(Span::new("src/main.rs", 5, 9, 5, 17)),
                suggested_fix: Some("use `?` instead".to_string()),
            }),
            CheckDiagnostic::from(TomlDiagnostic::SyntaxError {
                details: "unexpected character".to_string(),
                span: Span::new("Cargo.toml", 4, 2, 4, 2),
            }),
            CheckDiagnostic::from(AuditDiagnostic::Skipped {
                reason: "No Cargo.lock found".to_string(),
            }),
        ];

        let mut buffer = Vec::new();
        render_diagnostics(&diags, OutputFormat::Console, &mut buffer)?;
        let output = String::from_utf8(buffer)?;

        expect_that!(output, contains_substring("fmt::formatting"));
        expect_that!(output, contains_substring("clippy::unwrap_used"));
        expect_that!(output, contains_substring("toml::syntax"));
        expect_that!(output, contains_substring("audit::skipped"));
        expect_that!(output, contains_substring("cargo fmt"));
        Ok(())
    }

    #[googletest::test]
    fn render_json_outputs_valid_miette_json_array() -> Result<(), Box<dyn std::error::Error>> {
        let diags = vec![
            CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
                span: Span::new("src/lib.rs", 5, 1, 5, 1),
            }),
            CheckDiagnostic::from(AuditDiagnostic::Skipped {
                reason: "No Cargo.lock found".to_string(),
            }),
        ];

        let mut json_buf = Vec::new();
        render_diagnostics(&diags, OutputFormat::Json, &mut json_buf)?;
        let parsed: serde_json::Value = serde_json::from_slice(&json_buf)?;
        let items = parsed.as_array().ok_or("expected JSON array")?;
        expect_that!(items.len(), eq(2));

        let first = items.first().ok_or("missing first entry")?;
        expect_that!(
            first.get("code").and_then(serde_json::Value::as_str),
            some(eq("fmt::formatting"))
        );
        expect_that!(
            first.get("severity").and_then(serde_json::Value::as_str),
            some(eq("warning"))
        );
        expect_that!(
            first.get("filename").and_then(serde_json::Value::as_str),
            some(eq("src/lib.rs"))
        );

        let second = items.get(1).ok_or("missing second entry")?;
        expect_that!(
            second.get("code").and_then(serde_json::Value::as_str),
            some(eq("audit::skipped"))
        );
        expect_that!(
            second.get("severity").and_then(serde_json::Value::as_str),
            some(eq("advice"))
        );
        Ok(())
    }

    #[googletest::test]
    fn render_markdown_outputs_table_and_summary() -> Result<(), Box<dyn std::error::Error>> {
        let diags = vec![CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
            span: Span::new("src/lib.rs", 5, 1, 5, 1),
        })];

        let mut md_buf = Vec::new();
        render_diagnostics(&diags, OutputFormat::Markdown, &mut md_buf)?;
        let md = String::from_utf8(md_buf)?;
        expect_that!(
            md,
            contains_substring("| Warning | `fmt::formatting` | `src/lib.rs:5:1` |")
        );
        expect_that!(md, contains_substring("`Run 'cargo fmt' to format"));
        expect_that!(
            md,
            contains_substring("**Summary**: 0 error(s), 1 warning(s), 0 advice")
        );
        Ok(())
    }
}
