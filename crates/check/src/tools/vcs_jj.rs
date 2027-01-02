use crate::diagnostics::CheckDiagnostic;
use clapback::{Command, CommandError, CommandExt as _};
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
pub(crate) fn parse_jj_diff_summary(output: &str, base_dir: &Path) -> HashSet<PathBuf> {
    let mut files = HashSet::new();

    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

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
                let rest: Vec<&str> = parts.collect();
                if let Some(pos) = rest.iter().position(|&s| s == "->")
                    && let Some(target_path) = rest.get(pos + 1)
                {
                    insert_normalized_path(&mut files, target_path, base_dir);
                }
            }
            _ => {}
        }
    }

    files
}

fn insert_normalized_path(set: &mut HashSet<PathBuf>, path_str: &str, base_dir: &Path) {
    let raw = PathBuf::from(path_str);
    set.insert(raw.clone());

    if base_dir != Path::new(".") && !base_dir.as_os_str().is_empty() {
        set.insert(base_dir.join(&raw));
    }
}

/// Filters diagnostics to only those referencing changed files, preserving span-less diagnostics.
pub(crate) fn filter_by_changed_files(
    diagnostics: Vec<CheckDiagnostic>,
    changed_files: &HashSet<PathBuf>,
    base_dir: &Path,
) -> Vec<CheckDiagnostic> {
    if changed_files.is_empty() {
        return diagnostics
            .into_iter()
            .filter(|diag| diag.file_path().is_none())
            .collect();
    }

    diagnostics
        .into_iter()
        .filter(|diag| is_diagnostic_in_changed_files(diag, changed_files, base_dir))
        .collect()
}

fn is_diagnostic_in_changed_files(
    diag: &CheckDiagnostic,
    changed_files: &HashSet<PathBuf>,
    base_dir: &Path,
) -> bool {
    let Some(file) = diag.file_path() else {
        return true;
    };

    if changed_files.contains(file) {
        return true;
    }

    if let Ok(rel) = file.strip_prefix(base_dir)
        && changed_files.contains(rel)
    {
        return true;
    }

    changed_files
        .iter()
        .any(|changed| file.ends_with(changed) || changed.ends_with(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagnostics::{Diagnostic, Span};
    use crate::tools::{ClippyDiagnostic, FmtDiagnostic};
    use googletest::prelude::*;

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

        let diagnostics = vec![
            CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
                span: Span::new("src/main.rs", 10, 1, 10, 1),
            }),
            CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
                span: Span::new("src/other.rs", 5, 1, 5, 1),
            }),
            CheckDiagnostic::from(ClippyDiagnostic::ExecutionFailure {
                details: "workspace global".to_string(),
            }),
        ];

        let filtered = filter_by_changed_files(diagnostics, &changed, Path::new("."));

        assert_that!(filtered.len(), eq(2));
        let first = filtered.first().ok_or("expected first diagnostic")?;
        let second = filtered.get(1).ok_or("expected second diagnostic")?;
        assert_that!(
            first.code().map(|c| c.to_string()),
            some(eq("fmt::formatting"))
        );
        assert_that!(
            second.code().map(|c| c.to_string()),
            some(eq("clippy::execution"))
        );
        Ok(())
    }

    #[googletest::test]
    fn filter_diagnostics_with_empty_changed_set_drops_file_diagnostics()
    -> Result<(), Box<dyn std::error::Error>> {
        let empty_changed = HashSet::new();
        let diagnostics = vec![
            CheckDiagnostic::from(FmtDiagnostic::FormattingDiff {
                span: Span::new("src/lib.rs", 1, 1, 1, 1),
            }),
            CheckDiagnostic::from(ClippyDiagnostic::ExecutionFailure {
                details: "global diagnostic".to_string(),
            }),
        ];

        let filtered = filter_by_changed_files(diagnostics, &empty_changed, Path::new("."));
        assert_that!(filtered.len(), eq(1));
        let first = filtered.first().ok_or("expected diagnostic")?;
        assert_that!(
            first.code().map(|c| c.to_string()),
            some(eq("clippy::execution"))
        );
        Ok(())
    }
}
