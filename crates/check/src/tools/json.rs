use super::file_utils::{find_files_with_extensions, normalize_path};
use super::prettier::{PrettierCommand, PrettierFinding};
use crate::diagnostics::Span;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Diagnostics emitted by the JSON check.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum JsonDiagnostic {
    /// JSON file does not match Prettier formatting rules.
    #[error(
        "JSON formatting in '{}' does not conform to prettier standards",
        span.file.display()
    )]
    #[diagnostic(
        code(fmt::json),
        severity(Warning),
        help("Run 'prettier --write {}' to format", span.file.display())
    )]
    Formatting {
        #[source_code]
        #[label]
        span: Span,
    },

    /// JSON syntax error reported by Prettier or `serde_json`.
    #[error("JSON syntax error in '{}': {details}", span.file.display())]
    #[diagnostic(code(json::syntax), severity(Error))]
    SyntaxError {
        details: String,
        #[source_code]
        #[label]
        span: Span,
    },
}

impl JsonDiagnostic {
    /// Returns the source [`Span`] associated with this diagnostic.
    pub const fn span(&self) -> &Span {
        match self {
            Self::Formatting { span } | Self::SyntaxError { span, .. } => span,
        }
    }
}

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
    pub(crate) fn run(self) -> io::Result<Vec<JsonDiagnostic>> {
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

fn from_prettier_finding(finding: PrettierFinding) -> JsonDiagnostic {
    match finding {
        PrettierFinding::Formatting(span) => JsonDiagnostic::Formatting { span },
        PrettierFinding::SyntaxError { details, span } => {
            JsonDiagnostic::SyntaxError { details, span }
        }
    }
}

fn check_syntax_in_process(files: &[PathBuf], base_dir: &Path) -> Vec<JsonDiagnostic> {
    let mut diagnostics = Vec::new();

    for file in files {
        let Ok(content) = fs::read_to_string(file) else {
            continue;
        };

        if let Err(err) = serde_json::from_str::<serde_json::Value>(&content) {
            let line = err.line();
            let col = err.column();
            let normalized = normalize_path(file, base_dir);
            diagnostics.push(JsonDiagnostic::SyntaxError {
                details: err.to_string(),
                span: Span::new(normalized, line, col, line, col),
            });
        }
    }

    diagnostics
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::{Diagnostic, Severity};
    use crate::tools::prettier::parse_prettier_output;
    use googletest::prelude::*;
    use tempfile::tempdir;

    #[googletest::test]
    fn map_prettier_findings_creates_json_diagnostics() -> Result<(), Box<dyn std::error::Error>> {
        let sample = "\
[warn] package.json
[error] bad.json: SyntaxError: Unexpected token
";
        let diags: Vec<JsonDiagnostic> = parse_prettier_output(sample, Path::new("."))
            .into_iter()
            .map(from_prettier_finding)
            .collect();
        expect_that!(diags.len(), eq(2));
        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("fmt::json")));
        expect_that!(d0.severity(), some(eq(Severity::Warning)));
        let d1 = diags.get(1).ok_or("missing diag 1")?;
        expect_that!(d1.code().map(|c| c.to_string()), some(eq("json::syntax")));
        expect_that!(d1.severity(), some(eq(Severity::Error)));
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
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("json::syntax")));
        expect_that!(d0.severity(), some(eq(Severity::Error)));
        Ok(())
    }
}
