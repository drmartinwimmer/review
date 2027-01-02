use super::file_utils::{
    VersionProbeCommand, command_error_to_io, find_files_with_extensions, normalize_path,
};
use crate::diagnostics::Span;
use clapback::{Command, CommandExt as _};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use toml_edit::DocumentMut;

/// Diagnostics emitted by the TOML check.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum TomlDiagnostic {
    /// TOML file does not match Taplo formatting rules.
    #[error(
        "TOML formatting in '{}' does not conform to taplo standards",
        span.file.display()
    )]
    #[diagnostic(
        code(fmt::toml),
        severity(Warning),
        help("Run 'taplo fmt {}' to format", span.file.display())
    )]
    Formatting {
        #[source_code]
        #[label]
        span: Span,
    },

    /// TOML syntax error reported by Taplo or `toml_edit`.
    #[error("TOML syntax error in '{}': {details}", span.file.display())]
    #[diagnostic(code(toml::syntax), severity(Error))]
    SyntaxError {
        details: String,
        #[source_code]
        #[label]
        span: Span,
    },
}

impl TomlDiagnostic {
    /// Returns the source [`Span`] associated with this diagnostic.
    pub const fn span(&self) -> &Span {
        match self {
            Self::Formatting { span } | Self::SyntaxError { span, .. } => span,
        }
    }
}

/// Subcommands supported by `taplo`.
#[derive(clapback::Subcommand, Debug, Clone, PartialEq, Eq)]
pub(crate) enum TaploSubcommand {
    Fmt {
        #[arg(long)]
        check: bool,
        files: Vec<PathBuf>,
    },
}

/// Declarative `taplo` CLI command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
#[command(program = "taplo")]
pub(crate) struct TaploCommand {
    #[command(subcommand)]
    subcommand: TaploSubcommand,
}

impl TaploCommand {
    /// Creates a `taplo fmt --check <files...>` command.
    pub(crate) fn fmt_check(files: Vec<PathBuf>) -> Self {
        Self {
            subcommand: TaploSubcommand::Fmt { check: true, files },
        }
    }

    /// Probes whether `taplo` is available in `PATH`.
    pub(crate) fn is_available() -> bool {
        VersionProbeCommand::new("taplo").run()
    }

    /// Executes `taplo fmt --check` and parses formatting and syntax diagnostics.
    pub(crate) fn run(self, base_dir: &Path) -> io::Result<Vec<TomlDiagnostic>> {
        let output = self.output_unchecked().map_err(command_error_to_io)?;
        let combined = format!("{}\n{}", output.stdout_lossy(), output.stderr_lossy());
        Ok(parse_taplo_output(&combined, base_dir))
    }
}

/// Parameterized checker for TOML files using `taplo` or in-process `toml_edit` validation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TomlCheck {
    target_path: PathBuf,
}

impl TomlCheck {
    /// Creates a new `TomlCheck` targeting the specified directory or file.
    pub(crate) fn new(target_path: impl Into<PathBuf>) -> Self {
        Self {
            target_path: target_path.into(),
        }
    }

    /// Executes TOML checks using `taplo` if available, or in-process syntax validation.
    pub(crate) fn run(self) -> io::Result<Vec<TomlDiagnostic>> {
        let files = find_files_with_extensions(&self.target_path, &["toml"]);
        if files.is_empty() {
            return Ok(Vec::new());
        }

        if TaploCommand::is_available() {
            TaploCommand::fmt_check(files).run(&self.target_path)
        } else {
            Ok(check_syntax_in_process(&files, &self.target_path))
        }
    }
}

fn check_syntax_in_process(files: &[PathBuf], base_dir: &Path) -> Vec<TomlDiagnostic> {
    let mut diagnostics = Vec::new();

    for file in files {
        let Ok(content) = fs::read_to_string(file) else {
            continue;
        };

        if let Err(err) = content.parse::<DocumentMut>() {
            let normalized = normalize_path(file, base_dir);
            diagnostics.push(TomlDiagnostic::SyntaxError {
                details: err.to_string(),
                span: Span::new(normalized, 1, 1, 1, 1),
            });
        }
    }

    diagnostics
}

/// Parses the output of `taplo fmt --check` or `taplo check`.
pub(crate) fn parse_taplo_output(output: &str, base_dir: &Path) -> Vec<TomlDiagnostic> {
    let mut diagnostics = Vec::new();

    for line in output.lines() {
        let trimmed = line.trim();

        // Taplo fmt output: "error: file not formatted: /path/to/file.toml"
        if let Some(rest) = trimmed.strip_prefix("error: file not formatted: ") {
            let normalized = normalize_path(Path::new(rest.trim()), base_dir);
            diagnostics.push(TomlDiagnostic::Formatting {
                span: Span::new(normalized, 1, 1, 1, 1),
            });
        } else if let Some(rest) = trimmed.strip_prefix("error: ")
            && let Some((file_str, msg)) = rest.split_once(':')
            && file_str.ends_with(".toml")
        {
            let normalized = normalize_path(Path::new(file_str.trim()), base_dir);
            diagnostics.push(TomlDiagnostic::SyntaxError {
                details: msg.trim().to_string(),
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
    use googletest::prelude::*;
    use tempfile::tempdir;

    #[googletest::test]
    fn taplo_command_builds_expected_display() {
        let cmd = TaploCommand::fmt_check(vec![PathBuf::from("Cargo.toml")]);
        expect_that!(cmd.to_string(), eq("taplo fmt --check Cargo.toml"));
    }

    #[googletest::test]
    fn parse_taplo_output_parses_unformatted_and_syntax_errors()
    -> Result<(), Box<dyn std::error::Error>> {
        let sample = "\
error: file not formatted: Cargo.toml
error: invalid.toml: unexpected symbol at line 5
";
        let diags = parse_taplo_output(sample, Path::new("."));
        expect_that!(diags.len(), eq(2));
        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("fmt::toml")));
        expect_that!(d0.severity(), some(eq(Severity::Warning)));
        let d1 = diags.get(1).ok_or("missing diag 1")?;
        expect_that!(d1.code().map(|c| c.to_string()), some(eq("toml::syntax")));
        expect_that!(d1.severity(), some(eq(Severity::Error)));
        Ok(())
    }

    #[googletest::test]
    fn in_process_toml_check_flags_syntax_error() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempdir()?;

        fs::write(
            temp_dir.path().join("valid.toml"),
            "[package]\nname = \"demo\"\n",
        )?;
        fs::write(
            temp_dir.path().join("invalid.toml"),
            "[package\nname = demo\n",
        )?;

        let files = vec![
            temp_dir.path().join("valid.toml"),
            temp_dir.path().join("invalid.toml"),
        ];
        let diags = check_syntax_in_process(&files, temp_dir.path());

        expect_that!(diags.len(), eq(1));
        let d0 = diags.first().ok_or("missing diag 0")?;
        expect_that!(d0.code().map(|c| c.to_string()), some(eq("toml::syntax")));
        expect_that!(d0.severity(), some(eq(Severity::Error)));
        Ok(())
    }
}
