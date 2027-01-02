use crate::diagnostics::{CheckDiagnostic, OutputFormat, count_by_severity, render_diagnostics};
use crate::tools::JjError;
use crate::tools::cargo_audit::CargoAuditCommand;
use crate::tools::cargo_clippy::CargoClippyCommand;
use crate::tools::cargo_fmt::CargoFmtCommand;
use crate::tools::json::JsonCheck;
use crate::tools::markdown::MarkdownCheck;
use crate::tools::toml::TomlCheck;
use crate::tools::vcs_jj::{JjCommand, filter_by_changed_files};
use api_manifest::{ApiManifest, ApiManifestError};
use clap::Args;
use purist::PuristEngine;
use std::io;
use std::path::{Path, PathBuf};

/// Severity threshold triggering non-zero exit code.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    Default,
    clap::ValueEnum,
    serde::Serialize,
    serde::Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum FailOn {
    /// Fail if any warnings or errors are found.
    #[default]
    Warnings,
    /// Fail only if errors are found.
    Errors,
}

/// Error type for check aggregator execution.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error("Target path '{0}' was not found")]
    PathNotFound(PathBuf),

    #[error("Jujutsu VCS error: {0}")]
    Vcs(#[from] JjError),

    #[error("API manifest check error: {0}")]
    Api(#[from] ApiManifestError),

    #[error("I/O error during check execution: {0}")]
    Io(#[from] io::Error),

    #[error("Check violations found ({count} issues exceed failure threshold)")]
    ViolationsFound { count: usize },
}

/// Arguments for the check aggregator subcommand.
#[derive(Args, Debug, Clone, PartialEq, Eq)]
pub struct CheckCommand {
    /// Path to target workspace or crate directory
    #[arg(long)]
    path: Option<PathBuf>,

    /// Output format for reports and diagnostics
    #[arg(long, value_enum)]
    format: Option<OutputFormat>,

    /// Severity threshold triggering non-zero exit code
    #[arg(long, value_enum, default_value_t = FailOn::Warnings)]
    fail_on: FailOn,

    /// Filter diagnostics to only files modified in Jujutsu working copy
    #[arg(long)]
    changed_only: bool,

    /// Run cargo fmt checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    fmt: bool,

    /// Run cargo clippy checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    clippy: bool,

    /// Run purist AST linter checks (enabled by default; set to false to skip)
    #[arg(
        long,
        alias = "opinionated",
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    purist: bool,

    /// Run cargo audit dependency security scan (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    audit: bool,

    /// Run markdown format/lint checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    markdown: bool,

    /// Run TOML format/lint checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    toml: bool,

    /// Run JSON format/lint checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    json: bool,

    /// Run API manifest drift checks (enabled by default; set to false to skip)
    #[arg(
        long,
        default_value_t = true,
        action = clap::ArgAction::Set,
        num_args(0..=1),
        default_missing_value = "true"
    )]
    api: bool,

    /// Silence non-essential logging output
    #[arg(short, long)]
    quiet: bool,
}

impl Default for CheckCommand {
    fn default() -> Self {
        Self {
            path: None,
            format: None,
            fail_on: FailOn::Warnings,
            changed_only: false,
            fmt: true,
            clippy: true,
            purist: true,
            audit: true,
            markdown: true,
            toml: true,
            json: true,
            api: true,
            quiet: false,
        }
    }
}

impl CheckCommand {
    /// Creates a new `CheckCommand` instance with default options.
    pub fn new(path: Option<PathBuf>, quiet: bool) -> Self {
        Self {
            path,
            quiet,
            ..Default::default()
        }
    }

    /// Sets the output format.
    pub fn with_format(mut self, format: OutputFormat) -> Self {
        self.format = Some(format);
        self
    }

    /// Returns the configured output format, if specified.
    pub fn format(&self) -> Option<OutputFormat> {
        self.format
    }

    /// Executes all configured checking tools and returns the aggregated diagnostics.
    pub fn execute(self) -> Result<Vec<CheckDiagnostic>, CheckError> {
        let target_dir = self.path.as_deref().unwrap_or_else(|| Path::new("."));

        if !target_dir.exists() {
            return Err(CheckError::PathNotFound(target_dir.to_path_buf()));
        }

        let mut diagnostics = Vec::new();

        if self.fmt {
            diagnostics.extend(
                CargoFmtCommand::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.clippy {
            diagnostics.extend(
                CargoClippyCommand::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.purist {
            let purist_diags = PuristEngine::new().check_path(target_dir)?.diagnostics;
            diagnostics.extend(purist_diags.into_iter().map(Into::into));
        }

        if self.audit {
            diagnostics.extend(
                CargoAuditCommand::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.markdown {
            diagnostics.extend(
                MarkdownCheck::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.toml {
            diagnostics.extend(
                TomlCheck::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.json {
            diagnostics.extend(
                JsonCheck::new(target_dir)
                    .run()?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.api {
            diagnostics.extend(
                ApiManifest::check_path(target_dir)?
                    .into_iter()
                    .map(Into::into),
            );
        }

        if self.changed_only {
            let changed_files = JjCommand::diff_summary(target_dir).run()?;
            Ok(filter_by_changed_files(
                diagnostics,
                &changed_files,
                target_dir,
            ))
        } else {
            Ok(diagnostics)
        }
    }

    /// Runs the check aggregator, rendering diagnostics and returning violation errors.
    pub fn run(self) -> Result<(), CheckError> {
        let format = self.format.unwrap_or(OutputFormat::Console);
        let fail_on = self.fail_on;
        let diagnostics = self.execute()?;

        render_diagnostics(&diagnostics, format, &mut io::stdout())?;

        let (errors, warnings, _) = count_by_severity(&diagnostics);
        let count = match fail_on {
            FailOn::Warnings => errors + warnings,
            FailOn::Errors => errors,
        };

        if count > 0 {
            Err(CheckError::ViolationsFound { count })
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::Diagnostic;
    use clap::Parser;
    use googletest::prelude::*;
    use std::fs;

    #[derive(Parser, Debug)]
    struct TestCli {
        #[command(flatten)]
        cmd: CheckCommand,
    }

    fn disabled_cmd(path: PathBuf) -> CheckCommand {
        CheckCommand {
            path: Some(path),
            quiet: true,
            fmt: false,
            clippy: false,
            purist: false,
            audit: false,
            markdown: false,
            toml: false,
            json: false,
            api: false,
            ..Default::default()
        }
    }

    #[googletest::test]
    fn parse_check_command_with_flags_populates_fields() -> Result<(), Box<dyn std::error::Error>> {
        let cli = TestCli::try_parse_from([
            "check",
            "--path",
            "crates/check",
            "--format",
            "json",
            "--fail-on",
            "errors",
            "--changed-only",
            "--fmt=false",
            "--clippy=false",
            "--purist=false",
            "--audit=false",
            "--markdown=false",
            "--toml=false",
            "--json=false",
            "--api=false",
            "--quiet",
        ])?;

        assert_that!(cli.cmd.path.as_deref(), eq(Some(Path::new("crates/check"))));
        assert_that!(cli.cmd.format(), eq(Some(OutputFormat::Json)));
        assert_that!(cli.cmd.fail_on, eq(FailOn::Errors));
        assert_that!(cli.cmd.changed_only, is_true());
        assert_that!(cli.cmd.fmt, is_false());
        assert_that!(cli.cmd.clippy, is_false());
        assert_that!(cli.cmd.purist, is_false());
        assert_that!(cli.cmd.audit, is_false());
        assert_that!(cli.cmd.markdown, is_false());
        assert_that!(cli.cmd.toml, is_false());
        assert_that!(cli.cmd.json, is_false());
        assert_that!(cli.cmd.api, is_false());
        assert_that!(cli.cmd.quiet, is_true());
        Ok(())
    }

    #[googletest::test]
    fn parse_check_command_supports_opinionated_alias() -> Result<(), Box<dyn std::error::Error>> {
        let cli = TestCli::try_parse_from(["check", "--opinionated=false"])?;
        assert_that!(cli.cmd.purist, is_false());
        Ok(())
    }

    #[googletest::test]
    fn execute_on_missing_path_returns_path_not_found() -> Result<(), Box<dyn std::error::Error>> {
        let missing = PathBuf::from("non_existent_dir_99999");
        let cmd = CheckCommand::new(Some(missing.clone()), true);

        match cmd.execute() {
            Err(CheckError::PathNotFound(p)) => {
                assert_that!(p, eq(&missing));
            }
            other => return Err(format!("Expected PathNotFound, got {other:?}").into()),
        }
        Ok(())
    }

    #[googletest::test]
    fn execute_with_all_checks_skipped_returns_empty_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let diagnostics = disabled_cmd(temp_dir.path().to_path_buf()).execute()?;
        assert_that!(diagnostics.is_empty(), is_true());
        Ok(())
    }

    #[googletest::test]
    fn run_with_skipped_checks_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        assert_that!(
            disabled_cmd(temp_dir.path().to_path_buf()).run(),
            ok(anything())
        );
        Ok(())
    }

    #[googletest::test]
    fn run_with_purist_violation_respects_fail_on_threshold()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let src_dir = temp_dir.path().join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(
            temp_dir.path().join("Cargo.toml"),
            "[package]\nname = \"check-viol\"\nversion = \"0.1.0\"\n",
        )?;
        fs::write(
            src_dir.join("lib.rs"),
            "pub fn fail() -> Result<(), String> { Err(\"bad\".to_string()) }\n",
        )?;

        let mut warn_cmd = disabled_cmd(temp_dir.path().to_path_buf());
        warn_cmd.purist = true;
        warn_cmd.fail_on = FailOn::Warnings;

        match warn_cmd.run() {
            Err(CheckError::ViolationsFound { count }) => {
                assert_that!(count, eq(1));
            }
            other => return Err(format!("Expected ViolationsFound, got {other:?}").into()),
        }

        let mut err_cmd = disabled_cmd(temp_dir.path().to_path_buf());
        err_cmd.purist = true;
        err_cmd.fail_on = FailOn::Errors;
        assert_that!(err_cmd.run(), ok(anything()));
        Ok(())
    }

    #[googletest::test]
    fn execute_with_api_drift_emits_api_manifest_diagnostic()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let src_dir = temp_dir.path().join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(
            temp_dir.path().join("Cargo.toml"),
            "[package]\nname = \"drift-crate\"\nversion = \"0.1.0\"\n",
        )?;
        fs::write(src_dir.join("lib.rs"), "// removed\n")?;
        fs::write(
            temp_dir.path().join("API.md"),
            "# Public API Manifest: drift-crate (v0.1.0)\n\n## 1. Library API\n\n### Functions\n\n- `pub fn original()`\n",
        )?;

        let mut cmd = disabled_cmd(temp_dir.path().to_path_buf());
        cmd.api = true;
        let diagnostics = cmd.execute()?;

        assert_that!(diagnostics.len(), eq(1));
        let first = diagnostics.first().ok_or("expected diagnostic")?;
        assert_that!(
            first.code().map(|c| c.to_string()),
            some(eq("api::drift::removal"))
        );
        assert_that!(first.severity(), some(eq(miette::Severity::Error)));
        Ok(())
    }
}
