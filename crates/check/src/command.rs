use crate::tools::{
    ApiError, ApiRunner, CargoAuditCommand, CargoClippyCommand, CargoFmtCommand, JjCommand,
    JjError, JsonCheck, MarkdownCheck, PuristRunner, TomlCheck,
    filter_diagnostics_by_changed_files,
};
use clap::Args;
use purist::{DiagnosticReport, OutputFormat, render_report};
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
    Api(#[from] ApiError),

    #[error("I/O error during check execution: {0}")]
    Io(#[from] std::io::Error),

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

    /// Executes all configured checking tools and returns the aggregated diagnostic report.
    pub fn execute(self) -> Result<DiagnosticReport, CheckError> {
        let target_dir = self.path.as_deref().unwrap_or_else(|| Path::new("."));

        if !target_dir.exists() {
            return Err(CheckError::PathNotFound(target_dir.to_path_buf()));
        }

        let mut all_diags = Vec::new();

        if self.fmt {
            all_diags.extend(CargoFmtCommand::new(target_dir).run()?);
        }

        if self.clippy {
            all_diags.extend(CargoClippyCommand::new(target_dir).run()?);
        }

        if self.purist {
            all_diags.extend(PuristRunner::new(target_dir).run()?.diagnostics);
        }

        if self.audit {
            all_diags.extend(CargoAuditCommand::new(target_dir).run()?);
        }

        if self.markdown {
            all_diags.extend(MarkdownCheck::new(target_dir).run()?);
        }

        if self.toml {
            all_diags.extend(TomlCheck::new(target_dir).run()?);
        }

        if self.json {
            all_diags.extend(JsonCheck::new(target_dir).run()?);
        }

        if self.api {
            all_diags.extend(ApiRunner::new(target_dir).run()?);
        }

        let aggregated = DiagnosticReport::new(all_diags);

        if self.changed_only {
            let changed_files = JjCommand::diff_summary(target_dir).run()?;
            Ok(filter_diagnostics_by_changed_files(
                aggregated,
                &changed_files,
                target_dir,
            ))
        } else {
            Ok(aggregated)
        }
    }

    /// Runs the check aggregator, rendering reports and returning violation errors.
    pub fn run(self) -> Result<(), CheckError> {
        let format = self.format.unwrap_or(OutputFormat::Console);
        let fail_on = self.fail_on;
        let report = self.execute()?;

        render_report(&report, format, &mut std::io::stdout())?;

        let fails = match fail_on {
            FailOn::Warnings => report.has_errors() || report.warning_count() > 0,
            FailOn::Errors => report.has_errors(),
        };

        if fails {
            let count = match fail_on {
                FailOn::Warnings => report.error_count() + report.warning_count(),
                FailOn::Errors => report.error_count(),
            };
            Err(CheckError::ViolationsFound { count })
        } else {
            Ok(())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
    fn execute_with_all_checks_skipped_returns_empty_report()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let report = disabled_cmd(temp_dir.path().to_path_buf()).execute()?;
        assert_that!(report.is_empty(), is_true());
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
    fn run_with_violation_and_fail_on_warnings_fails() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let src_dir = temp_dir.path().join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(
            temp_dir.path().join("Cargo.toml"),
            "[package]\nname = \"check-viol-warn\"\nversion = \"0.1.0\"\n",
        )?;
        let bad_file = src_dir.join("lib.rs");
        fs::write(
            &bad_file,
            "pub fn fail() -> Result<(), String> { Err(\"bad\".to_string()) }\n",
        )?;

        let mut cmd = disabled_cmd(temp_dir.path().to_path_buf());
        cmd.purist = true;
        cmd.fail_on = FailOn::Warnings;

        match cmd.run() {
            Err(CheckError::ViolationsFound { count }) => {
                assert_that!(count, eq(1));
            }
            other => return Err(format!("Expected ViolationsFound, got {other:?}").into()),
        }
        Ok(())
    }

    #[googletest::test]
    fn run_with_warning_and_fail_on_errors_succeeds() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempfile::tempdir()?;
        let src_dir = temp_dir.path().join("src");
        fs::create_dir_all(&src_dir)?;
        fs::write(
            temp_dir.path().join("Cargo.toml"),
            "[package]\nname = \"check-viol-err\"\nversion = \"0.1.0\"\n",
        )?;
        let bad_file = src_dir.join("lib.rs");
        fs::write(
            &bad_file,
            "pub fn fail() -> Result<(), String> { Err(\"bad\".to_string()) }\n",
        )?;

        let mut cmd = disabled_cmd(temp_dir.path().to_path_buf());
        cmd.purist = true;
        cmd.fail_on = FailOn::Errors;

        assert_that!(cmd.run(), ok(anything()));
        Ok(())
    }
}
