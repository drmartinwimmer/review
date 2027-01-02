use super::file_utils::{
    VersionProbeCommand, command_error_to_io, find_files_with_extensions, normalize_path,
};
use super::prettier::{PrettierCommand, PrettierFinding};
use crate::diagnostics::Span;
use clapback::{Command, CommandExt as _};
use std::io;
use std::path::{Path, PathBuf};

/// Diagnostics emitted by the Markdown check.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum MarkdownDiagnostic {
    /// Markdown file does not match formatter standards (`prettier` or `mdformat`).
    #[error(
        "Markdown formatting in '{}' does not conform to {tool} standards",
        span.file.display()
    )]
    #[diagnostic(code(fmt::markdown), severity(Warning))]
    Formatting {
        tool: &'static str,
        #[help]
        fix: String,
        #[source_code]
        #[label]
        span: Span,
    },

    /// Markdown syntax error reported by Prettier.
    #[error("Syntax error in '{}': {details}", span.file.display())]
    #[diagnostic(code(fmt::markdown), severity(Error))]
    SyntaxError {
        details: String,
        #[source_code]
        #[label]
        span: Span,
    },
}

impl MarkdownDiagnostic {
    /// Returns the source [`Span`] associated with this diagnostic.
    pub const fn span(&self) -> &Span {
        match self {
            Self::Formatting { span, .. } | Self::SyntaxError { span, .. } => span,
        }
    }
}

/// Declarative `mdformat --check` CLI command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
#[command(program = "mdformat")]
pub(crate) struct MdformatCommand {
    #[arg(long)]
    check: bool,
    files: Vec<PathBuf>,
}

impl MdformatCommand {
    /// Creates an `mdformat --check <files...>` command.
    pub(crate) fn check(files: Vec<PathBuf>) -> Self {
        Self { check: true, files }
    }

    /// Probes whether `mdformat` is available in `PATH`.
    pub(crate) fn is_available() -> bool {
        VersionProbeCommand::new("mdformat").run()
    }

    /// Executes `mdformat --check` and parses unformatted file diagnostics.
    pub(crate) fn run(self, base_dir: &Path) -> io::Result<Vec<MarkdownDiagnostic>> {
        let output = self.output_unchecked().map_err(command_error_to_io)?;
        let combined = format!("{}\n{}", output.stdout_lossy(), output.stderr_lossy());
        Ok(parse_mdformat_output(&combined, base_dir))
    }
}

/// Parameterized checker for Markdown files using `prettier` or `mdformat` when available.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MarkdownCheck {
    target_path: PathBuf,
}

impl MarkdownCheck {
    /// Creates a new `MarkdownCheck` targeting the specified directory or file.
    pub(crate) fn new(target_path: impl Into<PathBuf>) -> Self {
        Self {
            target_path: target_path.into(),
        }
    }

    /// Executes Markdown checks using the first available tool (`prettier` or `mdformat`).
    pub(crate) fn run(self) -> io::Result<Vec<MarkdownDiagnostic>> {
        let files = find_files_with_extensions(&self.target_path, &["md"]);
        if files.is_empty() {
            return Ok(Vec::new());
        }

        if PrettierCommand::is_available() {
            let findings = PrettierCommand::check(files).run(&self.target_path)?;
            Ok(findings.into_iter().map(from_prettier_finding).collect())
        } else if MdformatCommand::is_available() {
            MdformatCommand::check(files).run(&self.target_path)
        } else {
            Ok(Vec::new())
        }
    }
}

fn from_prettier_finding(finding: PrettierFinding) -> MarkdownDiagnostic {
    match finding {
        PrettierFinding::Formatting(span) => {
            let fix = format!("Run 'prettier --write {}' to format", span.file.display());
            MarkdownDiagnostic::Formatting {
                tool: "prettier",
                fix,
                span,
            }
        }
        PrettierFinding::SyntaxError { details, span } => {
            MarkdownDiagnostic::SyntaxError { details, span }
        }
    }
}

/// Parses the output of `mdformat --check`.
pub(crate) fn parse_mdformat_output(output: &str, base_dir: &Path) -> Vec<MarkdownDiagnostic> {
    let mut diagnostics = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();
        // Format: Error: File "/path/to/file.md" is not formatted.
        if let Some(rest) = trimmed.strip_prefix("Error: File \"")
            && let Some((file_str, _)) = rest.split_once("\" is not formatted")
        {
            let normalized = normalize_path(Path::new(file_str), base_dir);
            let fix = format!("Run 'mdformat {}' to format", normalized.display());
            diagnostics.push(MarkdownDiagnostic::Formatting {
                tool: "mdformat",
                fix,
                span: Span::new(normalized, 1, 1, 1, 1),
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

    #[googletest::test]
    fn mdformat_command_builds_expected_display() {
        let cmd = MdformatCommand::check(vec![PathBuf::from("README.md")]);
        expect_that!(cmd.to_string(), eq("mdformat --check README.md"));
    }

    #[googletest::test]
    fn map_prettier_findings_creates_markdown_diagnostics() -> Result<(), Box<dyn std::error::Error>>
    {
        let sample = "\
[warn] /workspace/SPEC.md
[error] /workspace/broken.md: SyntaxError: Unexpected token
";
        let diags: Vec<MarkdownDiagnostic> = parse_prettier_output(sample, Path::new("/workspace"))
            .into_iter()
            .map(from_prettier_finding)
            .collect();
        expect_that!(diags.len(), eq(2));

        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("fmt::markdown")));
        expect_that!(d0.severity(), some(eq(Severity::Warning)));
        expect_that!(d0.span().file, eq(Path::new("SPEC.md")));

        let d1 = diags.get(1).ok_or("missing diag 1")?;
        expect_that!(d1.code().map(|c| c.to_string()), some(eq("fmt::markdown")));
        expect_that!(d1.severity(), some(eq(Severity::Error)));
        expect_that!(d1.span().file, eq(Path::new("broken.md")));
        Ok(())
    }

    #[googletest::test]
    fn parse_mdformat_output_parses_unformatted_files() -> Result<(), Box<dyn std::error::Error>> {
        let sample = "\
Error: File \"/workspace/README.md\" is not formatted.
Error: File \"/workspace/AGENTS.md\" is not formatted.
";
        let diags = parse_mdformat_output(sample, Path::new("/workspace"));
        expect_that!(diags.len(), eq(2));

        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("fmt::markdown")));
        expect_that!(d0.span().file, eq(Path::new("README.md")));
        expect_that!(
            d0.help().map(|h| h.to_string()),
            some(eq("Run 'mdformat README.md' to format"))
        );

        let d1 = diags.get(1).ok_or("missing diag 1")?;
        expect_that!(d1.code().map(|c| c.to_string()), some(eq("fmt::markdown")));
        expect_that!(d1.span().file, eq(Path::new("AGENTS.md")));
        Ok(())
    }
}
