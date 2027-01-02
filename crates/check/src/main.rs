use clap::Parser;
use code_review_check::{CheckCommand, CheckError};
use std::process::ExitCode;

#[derive(Parser, Debug)]
#[command(
    name = "check",
    about = "Aggregates formatters, clippy, purist, audit, and coverage checks",
    version
)]
struct Cli {
    #[command(flatten)]
    cmd: CheckCommand,
}

impl Cli {
    fn run(self) -> ExitCode {
        match self.cmd.run() {
            Ok(()) => ExitCode::SUCCESS,
            Err(CheckError::ViolationsFound { .. }) => ExitCode::from(1),
            Err(err) => {
                eprintln!("Error: {err}");
                ExitCode::from(2)
            }
        }
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    cli.run()
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;
    use std::path::PathBuf;
    use tempfile::tempdir;

    #[googletest::test]
    fn run_cli_clean_target_returns_success() -> Result<(), Box<dyn std::error::Error>> {
        let temp_dir = tempdir()?;
        let path_str = temp_dir.path().display().to_string();

        let cli = Cli::try_parse_from([
            "check",
            "--path",
            &path_str,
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
        assert_that!(cli.run(), eq(ExitCode::SUCCESS));
        Ok(())
    }

    #[googletest::test]
    fn run_cli_missing_path_returns_exit_code_2() {
        let cmd = CheckCommand::new(Some(PathBuf::from("nonexistent_path_8888")), true);
        let cli = Cli { cmd };
        assert_that!(cli.run(), eq(ExitCode::from(2)));
    }
}
