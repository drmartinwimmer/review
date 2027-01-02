use super::file_utils::{find_files_with_extensions, normalize_path};
use super::prettier::{PrettierCommand, PrettierFinding};
use purist::{Diagnostic, Severity, Span};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Parameterized checker for JSON files using `prettier` or in-process `serde_json` validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct JsonCheck {
    target_path: PathBuf,
}

impl JsonCheck {
    /// Creates a new `JsonCheck` targeting the specified directory or file.
    pub(crate) fn new(target_path: impl Into<PathBuf>) -> Self {
        Self {
            target_path: target_path.into(),
        }
    }

    /// Executes JSON checks using `prettier` if available, or in-process syntax validation.
    pub(crate) fn run(self) -> io::Result<Vec<Diagnostic>> {
        let files = find_files_with_extensions(&self.target_path, &["json"]);
        if files.is_empty() {
            return Ok(Vec::new());
        }

        if PrettierCommand::is_available() {
            let findings = PrettierCommand::check(files).run(&self.target_path)?;
            Ok(findings.into_iter().map(from_prettier_finding).collect())
        } else {
            Ok(check_syntax_in_process(&files, &self.target_path))
        }
    }
}

fn from_prettier_finding(finding: PrettierFinding) -> Diagnostic {
    match finding {
        PrettierFinding::Formatting(span) => {
            let display = span.file.display().to_string();
            Diagnostic::new(
                "fmt::json",
                Severity::Warning,
                format!("JSON formatting in '{display}' does not conform to prettier standards"),
            )
            .with_span(span)
            .with_suggested_fix(format!("Run 'prettier --write {display}' to format"))
        }
        PrettierFinding::SyntaxError { details, span } => {
            let display = span.file.display().to_string();
            Diagnostic::new(
                "json::syntax",
                Severity::Error,
                format!("Syntax error in '{display}': {details}"),
            )
            .with_span(span)
        }
    }
}

fn check_syntax_in_process(files: &[PathBuf], base_dir: &Path) -> Vec<Diagnostic> {
    let mut diagnostics = Vec::new();

    for file in files {
        let Ok(content) = fs::read_to_string(file) else {
            continue;
        };

        if let Err(err) = serde_json::from_str::<serde_json::Value>(&content) {
            let line = err.line();
            let col = err.column();
            let normalized = normalize_path(file, base_dir);
            let span = Span::new(normalized, line, col, line, col);
            diagnostics.push(
                Diagnostic::new(
                    "json::syntax",
                    Severity::Error,
                    format!("JSON syntax error in '{}': {err}", file.display()),
                )
                .with_span(span),
            );
        }
    }

    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::prettier::parse_prettier_output;
    use googletest::prelude::*;
    use tempfile::tempdir;

    #[googletest::test]
    fn map_prettier_findings_creates_json_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
        let sample = "\
[warn] package.json
[error] bad.json: SyntaxError: Unexpected token
";
        let diags: Vec<Diagnostic> = parse_prettier_output(sample, Path::new("."))
            .into_iter()
            .map(from_prettier_finding)
            .collect();
        expect_that!(diags.len(), eq(2));
        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(&d0.rule, eq("fmt::json"));
        expect_that!(d0.severity, eq(Severity::Warning));
        let d1 = diags.get(1).ok_or("missing diag 1")?;
        expect_that!(&d1.rule, eq("json::syntax"));
        expect_that!(d1.severity, eq(Severity::Error));
        Ok(())
    }

    #[googletest::test]
    fn in_process_syntax_check_flags_syntax_error() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempdir()?;

        fs::write(temp_dir.path().join("valid.json"), "{\"name\": \"test\"}")?;
        fs::write(temp_dir.path().join("invalid.json"), "{ invalid: json }")?;

        let files = vec![
            temp_dir.path().join("valid.json"),
            temp_dir.path().join("invalid.json"),
        ];
        let diags = check_syntax_in_process(&files, temp_dir.path());

        expect_that!(diags.len(), eq(1));
        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(&d0.rule, eq("json::syntax"));
        expect_that!(d0.severity, eq(Severity::Error));
        Ok(())
    }
}
