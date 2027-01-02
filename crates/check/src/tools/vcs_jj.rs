use clapback::{Command, CommandError, CommandExt as _};
use purist::{Diagnostic, DiagnosticReport};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::process::ExitStatus;

/// Error type for Jujutsu VCS operations.
#[derive(Debug, thiserror::Error)]
pub enum JjError {
    #[error("Failed to execute 'jj --no-pager diff --summary': {0}")]
    Execution(#[source] io::Error),

    #[error("Jujutsu command exited with status {status}: {message}")]
    CommandFailed { status: ExitStatus, message: String },
}

impl From<CommandError> for JjError {
    fn from(err: CommandError) -> Self {
        match err {
            CommandError::ProgramNotFound(program) => Self::Execution(io::Error::new(
                io::ErrorKind::NotFound,
                format!("Executable '{program}' not found in PATH"),
            )),
            CommandError::ExecutionFailed {
                status,
                stdout,
                stderr,
                ..
            } => {
                let message = if stderr.trim().is_empty() {
                    stdout.trim().to_string()
                } else {
                    stderr.trim().to_string()
                };
                Self::CommandFailed { status, message }
            }
            CommandError::Io(io_err) => Self::Execution(io_err),
            other => Self::Execution(io::Error::other(other)),
        }
    }
}

/// Subcommands supported by `jj`.
#[derive(clapback::Subcommand, Debug, Clone, PartialEq, Eq)]
pub(crate) enum JjSubcommand {
    Diff {
        #[arg(long)]
        summary: bool,
    },
}

/// Declarative `jj --no-pager` CLI command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
#[command(program = "jj", arg = "--no-pager", ensure_user_path)]
pub(crate) struct JjCommand {
    #[command(current_dir)]
    current_dir: Option<PathBuf>,
    #[command(subcommand)]
    subcommand: JjSubcommand,
}

impl JjCommand {
    /// Creates a `jj --no-pager diff --summary` command rooted at `repo_root`.
    pub(crate) fn diff_summary(repo_root: impl Into<PathBuf>) -> Self {
        Self {
            current_dir: Some(repo_root.into()),
            subcommand: JjSubcommand::Diff { summary: true },
        }
    }

    /// Executes `jj --no-pager diff --summary` and returns the set of modified or added files.
    pub(crate) fn run(self) -> Result<HashSet<PathBuf>, JjError> {
        let output = self.output()?;
        let base_dir = self
            .current_dir
            .as_deref()
            .unwrap_or_else(|| Path::new("."));
        Ok(parse_jj_diff_summary(&output.stdout_lossy(), base_dir))
    }
}

/// Parses the output of `jj --no-pager diff --summary` into a set of file paths.
pub fn parse_jj_diff_summary(output: &str, base_dir: &Path) -> HashSet<PathBuf> {
    let mut files = HashSet::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        // Summary format:
        // M path/to/file
        // A path/to/file
        // D path/to/file (deleted - ignored for linting)
        // R old/path -> new/path
        // C old/path -> new/path
        let mut parts = trimmed.split_whitespace();
        let Some(status) = parts.next() else {
            continue;
        };

        match status {
            "M" | "A" => {
                if let Some(path_str) = parts.next() {
                    insert_normalized_path(&mut files, path_str, base_dir);
                }
            }
            "R" | "C" => {
                // Find target path after "->"
                let rest: Vec<&str> = parts.collect();
                if let Some(pos) = rest.iter().position(|&s| s == "->")
                    && let Some(target_path) = rest.get(pos + 1)
                {
                    insert_normalized_path(&mut files, target_path, base_dir);
                }
            }
            // Deletions and other statuses do not produce modified files for linting
            _ => {}
        }
    }

    files
}

fn insert_normalized_path(set: &mut HashSet<PathBuf>, path_str: &str, base_dir: &Path) {
    let raw = PathBuf::from(path_str);
    set.insert(raw.clone());

    // Also insert relative to base_dir if base_dir is non-empty
    if base_dir != Path::new(".") && !base_dir.as_os_str().is_empty() {
        set.insert(base_dir.join(&raw));
    }
}

/// Filters diagnostics in a `DiagnosticReport` to only those referencing changed files.
/// Diagnostics without source code spans (e.g. workspace-wide errors) are preserved.
pub fn filter_diagnostics_by_changed_files(
    report: DiagnosticReport,
    changed_files: &HashSet<PathBuf>,
    base_dir: &Path,
) -> DiagnosticReport {
    if changed_files.is_empty() {
        // Retain only span-less diagnostics
        let spanless: Vec<Diagnostic> = report
            .diagnostics
            .into_iter()
            .filter(|d| d.span.is_none())
            .collect();
        return DiagnosticReport::new(spanless);
    }

    let filtered: Vec<Diagnostic> = report
        .diagnostics
        .into_iter()
        .filter(|diag| {
            let Some(span) = &diag.span else {
                return true;
            };

            let file = &span.file;

            // Direct match
            if changed_files.contains(file) {
                return true;
            }

            // Relative match against base_dir
            if let Ok(rel) = file.strip_prefix(base_dir)
                && changed_files.contains(rel)
            {
                return true;
            }

            // Match if any changed file ends with this file path
            for changed in changed_files {
                if file.ends_with(changed) || changed.ends_with(file) {
                    return true;
                }
            }

            false
        })
        .collect();

    DiagnosticReport::new(filtered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;
    use purist::{Severity, Span};

    #[googletest::test]
    fn jj_command_builds_expected_display_and_cwd() {
        let cmd = JjCommand::diff_summary("/workspace");
        expect_that!(cmd.to_string(), eq("jj --no-pager diff --summary"));
        expect_that!(cmd.current_dir_path(), some(eq(Path::new("/workspace"))));
        expect_that!(cmd.ensure_user_path(), is_true());
    }

    #[googletest::test]
    fn parse_jj_diff_summary_extracts_modified_and_added_files()
    -> Result<(), Box<dyn std::error::Error>> {
        let diff = r#"
M src/lib.rs
A src/new_module.rs
D src/deleted.rs
R old_name.rs -> new_name.rs
C template.rs -> generated.rs
"#;
        let files = parse_jj_diff_summary(diff, Path::new("."));

        assert_that!(files.contains(&PathBuf::from("src/lib.rs")), is_true());
        assert_that!(
            files.contains(&PathBuf::from("src/new_module.rs")),
            is_true()
        );
        assert_that!(files.contains(&PathBuf::from("src/deleted.rs")), is_false());
        assert_that!(files.contains(&PathBuf::from("new_name.rs")), is_true());
        assert_that!(files.contains(&PathBuf::from("generated.rs")), is_true());
        Ok(())
    }

    #[googletest::test]
    fn parse_jj_diff_summary_empty_output_returns_empty_set()
    -> Result<(), Box<dyn std::error::Error>> {
        let files = parse_jj_diff_summary("", Path::new("."));
        assert_that!(files.is_empty(), is_true());
        Ok(())
    }

    #[googletest::test]
    fn filter_diagnostics_retains_changed_files_and_spanless_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut changed = HashSet::new();
        changed.insert(PathBuf::from("src/main.rs"));

        let report = DiagnosticReport::new(vec![
            Diagnostic::new("rule::keep", Severity::Warning, "in changed file")
                .with_span(Span::new("src/main.rs", 10, 1, 10, 1)),
            Diagnostic::new("rule::drop", Severity::Warning, "in unchanged file")
                .with_span(Span::new("src/other.rs", 5, 1, 5, 1)),
            Diagnostic::new("rule::global", Severity::Error, "workspace global"),
        ]);

        let filtered = filter_diagnostics_by_changed_files(report, &changed, Path::new("."));

        assert_that!(filtered.diagnostics.len(), eq(2));
        let first = filtered
            .diagnostics
            .first()
            .ok_or("expected first diagnostic")?;
        let second = filtered
            .diagnostics
            .get(1)
            .ok_or("expected second diagnostic")?;
        assert_that!(&first.rule, eq("rule::keep"));
        assert_that!(&second.rule, eq("rule::global"));
        assert_that!(filtered.warning_count(), eq(1));
        assert_that!(filtered.error_count(), eq(1));
        Ok(())
    }

    #[googletest::test]
    fn filter_diagnostics_with_empty_changed_set_drops_file_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let empty_changed = HashSet::new();
        let report = DiagnosticReport::new(vec![
            Diagnostic::new("rule::file", Severity::Warning, "file diagnostic")
                .with_span(Span::new("src/lib.rs", 1, 1, 1, 1)),
            Diagnostic::new("rule::global", Severity::Error, "global diagnostic"),
        ]);

        let filtered = filter_diagnostics_by_changed_files(report, &empty_changed, Path::new("."));
        assert_that!(filtered.diagnostics.len(), eq(1));
        let first = filtered.diagnostics.first().ok_or("expected diagnostic")?;
        assert_that!(&first.rule, eq("rule::global"));
        Ok(())
    }
}
