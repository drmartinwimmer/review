use super::file_utils::{VersionProbeCommand, command_error_to_io, normalize_path};
use crate::diagnostics::Span;
use clapback::{Command, CommandExt as _};
use std::io;
use std::path::{Path, PathBuf};

/// A parsed finding emitted by `prettier --check`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PrettierFinding {
    Formatting(Span),
    SyntaxError { details: String, span: Span },
}

/// Declarative `prettier` CLI command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
#[command(program = "prettier")]
pub(crate) struct PrettierCommand {
    #[arg(long)]
    check: bool,
    files: Vec<PathBuf>,
}

impl PrettierCommand {
    /// Creates a `prettier --check <files...>` invocation.
    pub(crate) fn check(files: Vec<PathBuf>) -> Self {
        Self { check: true, files }
    }

    /// Probes whether `prettier` is available in `PATH`.
    pub(crate) fn is_available() -> bool {
        VersionProbeCommand::new("prettier").run()
    }

    /// Executes `prettier` and parses reported warnings and syntax errors relative to `base_dir`.
    pub(crate) fn run(self, base_dir: &Path) -> io::Result<Vec<PrettierFinding>> {
        let output = self.output_unchecked().map_err(command_error_to_io)?;
        let combined = format!("{}\n{}", output.stdout_lossy(), output.stderr_lossy());
        Ok(parse_prettier_output(&combined, base_dir))
    }
}

/// Parses `prettier --check` output into formatting and syntax findings.
pub(crate) fn parse_prettier_output(output: &str, base_dir: &Path) -> Vec<PrettierFinding> {
    let mut findings = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();

        if let Some((_, rest)) = trimmed.split_once("[warn] ") {
            if rest.starts_with("Code style issues found") {
                continue;
            }
            let file_str = rest.trim();
            if file_str.is_empty() {
                continue;
            }

            let normalized = normalize_path(Path::new(file_str), base_dir);
            findings.push(PrettierFinding::Formatting(Span::new(
                normalized, 1, 1, 1, 1,
            )));
        } else if let Some((_, rest)) = trimmed.split_once("[error] ")
            && let Some((file_part, err_msg)) = rest.split_once(':')
        {
            let normalized = normalize_path(Path::new(file_part.trim()), base_dir);
            findings.push(PrettierFinding::SyntaxError {
                details: err_msg.trim().to_string(),
                span: Span::new(normalized, 1, 1, 1, 1),
            });
        }
    }

    findings
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;

    #[googletest::test]
    fn prettier_command_builds_expected_display() {
        let cmd = PrettierCommand::check(vec![PathBuf::from("README.md"), PathBuf::from("a.json")]);
        expect_that!(cmd.to_string(), eq("prettier --check README.md a.json"));
    }

    #[googletest::test]
    fn parse_prettier_output_parses_warnings_and_syntax_errors()
    -> Result<(), Box<dyn std::error::Error>> {
        let sample = "\
Checking formatting...
AGENTS.md[warn] AGENTS.md
[warn] /workspace/SPEC.md
[warn] Code style issues found in 2 files. Run Prettier with --write to fix.
[error] /workspace/broken.md: SyntaxError: Unexpected token
";
        let findings = parse_prettier_output(sample, Path::new("/workspace"));
        expect_that!(findings.len(), eq(3));
        expect_that!(
            findings.first(),
            some(eq(&PrettierFinding::Formatting(Span::new(
                "AGENTS.md",
                1,
                1,
                1,
                1
            ))))
        );
        expect_that!(
            findings.get(1),
            some(eq(&PrettierFinding::Formatting(Span::new(
                "SPEC.md", 1, 1, 1, 1
            ))))
        );
        expect_that!(
            findings.get(2),
            some(eq(&PrettierFinding::SyntaxError {
                details: "SyntaxError: Unexpected token".to_string(),
                span: Span::new("broken.md", 1, 1, 1, 1),
            }))
        );
        Ok(())
    }
}
