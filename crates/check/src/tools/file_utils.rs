use clapback::{Command, CommandError, CommandExt as _};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// Declarative `<program> --version` probe command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
pub(crate) struct VersionProbeCommand {
    #[command(program)]
    program: String,
    #[arg(long)]
    version: bool,
}

impl VersionProbeCommand {
    /// Creates a new version probe for the specified executable.
    pub(crate) fn new(program: impl Into<String>) -> Self {
        Self {
            program: program.into(),
            version: true,
        }
    }

    /// Executes `<program> --version` and returns whether the tool exited successfully.
    pub(crate) fn run(self) -> bool {
        self.output().is_ok()
    }
}

/// Converts a [`clapback::CommandError`] into an [`io::Error`].
pub(crate) fn command_error_to_io(err: CommandError) -> io::Error {
    match err {
        CommandError::ProgramNotFound(program) => io::Error::new(
            io::ErrorKind::NotFound,
            format!("Executable '{program}' not found in PATH"),
        ),
        CommandError::Io(io_err) => io_err,
        other => io::Error::other(other),
    }
}

/// Normalizes a file path relative to the base target directory.
pub(crate) fn normalize_path(path: &Path, base_dir: &Path) -> PathBuf {
    if path.is_absolute() {
        path.trim_prefix(base_dir).to_path_buf()
    } else {
        path.to_path_buf()
    }
}

/// Recursively discovers files with matching extensions, ignoring hidden directories and build artifacts.
pub(crate) fn find_files_with_extensions(root: &Path, extensions: &[&str]) -> Vec<PathBuf> {
    if root.is_file() {
        if let Some(ext) = root.extension().and_then(|s| s.to_str())
            && extensions.iter().any(|e| ext.eq_ignore_ascii_case(e))
        {
            return vec![root.to_path_buf()];
        }
        return Vec::new();
    }

    let mut results = Vec::new();
    crawl_directory(root, extensions, &mut results);
    results.sort();
    results
}

fn crawl_directory(dir: &Path, extensions: &[&str], results: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|s| s.to_str()) else {
            continue;
        };

        if path.is_dir() {
            if name.starts_with('.') || name == "target" || name == "node_modules" {
                continue;
            }
            crawl_directory(&path, extensions, results);
        } else if path.is_file()
            && let Some(ext) = path.extension().and_then(|s| s.to_str())
            && extensions.iter().any(|e| ext.eq_ignore_ascii_case(e))
        {
            results.push(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;
    use tempfile::tempdir;

    #[googletest::test]
    fn find_files_with_extensions_locates_files_and_skips_hidden_dirs()
    -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempdir()?;
        let root = temp_dir.path();
        fs::create_dir_all(root.join("subdir"))?;
        fs::create_dir_all(root.join(".hidden"))?;
        fs::create_dir_all(root.join("target"))?;

        fs::write(root.join("doc.md"), "# Title")?;
        fs::write(root.join("subdir/nested.md"), "# Nested")?;
        fs::write(root.join(".hidden/secret.md"), "# Secret")?;
        fs::write(root.join("target/ignored.md"), "# Ignored")?;
        fs::write(root.join("config.json"), "{}")?;

        let md_files = find_files_with_extensions(root, &["md"]);
        expect_that!(md_files.len(), eq(2));
        expect_that!(md_files.contains(&root.join("doc.md")), is_true());
        expect_that!(md_files.contains(&root.join("subdir/nested.md")), is_true());
        expect_that!(
            md_files.contains(&root.join(".hidden/secret.md")),
            is_false()
        );
        expect_that!(
            md_files.contains(&root.join("target/ignored.md")),
            is_false()
        );
        Ok(())
    }

    #[googletest::test]
    fn version_probe_command_formats_and_detects_missing_binary() {
        let cmd = VersionProbeCommand::new("definitely_nonexistent_binary_xyz123");
        expect_that!(
            cmd.to_string(),
            eq("definitely_nonexistent_binary_xyz123 --version")
        );
        expect_that!(cmd.run(), is_false());
    }

    #[googletest::test]
    fn normalize_path_trims_matching_base_dir_on_absolute_paths() {
        let base = Path::new("/workspace");
        expect_that!(
            normalize_path(Path::new("/workspace/src/lib.rs"), base),
            eq(Path::new("src/lib.rs"))
        );
        expect_that!(
            normalize_path(Path::new("/other/src/lib.rs"), base),
            eq(Path::new("/other/src/lib.rs"))
        );
        expect_that!(
            normalize_path(Path::new("src/lib.rs"), base),
            eq(Path::new("src/lib.rs"))
        );
    }
}
