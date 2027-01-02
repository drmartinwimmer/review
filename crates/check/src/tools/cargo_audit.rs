use super::file_utils::command_error_to_io;
use crate::diagnostics::Span;
use clapback::{Command, CommandError, CommandExt as _};
use serde::Deserialize;
use std::collections::BTreeMap;
use std::io;
use std::path::{Path, PathBuf};

/// Diagnostics emitted by the `cargo audit` check.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error, miette::Diagnostic)]
pub enum AuditDiagnostic {
    /// Security vulnerability advisory affecting a locked dependency.
    #[error("Security vulnerability in {package}: {title} ({id})")]
    #[diagnostic(code(audit::vulnerability), severity(Error), url("{url}"))]
    Vulnerability {
        package: String,
        id: String,
        title: String,
        url: String,
        #[help]
        fix: String,
        #[source_code]
        #[label]
        span: Span,
    },

    /// Non-vulnerability advisory warning (e.g., `unmaintained`, `unsound`, `yanked`).
    #[error("Security warning [{kind}] for {package}: {title} ({id})")]
    #[diagnostic(code(audit::warning), severity(Warning))]
    AdvisoryWarning {
        kind: String,
        package: String,
        id: String,
        title: String,
        #[source_code]
        #[label]
        span: Span,
    },

    /// `cargo audit` could not run because `Cargo.lock` or `cargo-audit` was absent.
    #[error("{reason}")]
    #[diagnostic(code(audit::skipped), severity(Advice))]
    Skipped { reason: String },

    /// `cargo audit` exited with an execution error.
    #[error("{details}")]
    #[diagnostic(code(audit::error), severity(Warning))]
    ExecutionFailure { details: String },
}

impl AuditDiagnostic {
    /// Returns the source [`Span`] associated with this diagnostic, if any.
    pub const fn span(&self) -> Option<&Span> {
        match self {
            Self::Vulnerability { span, .. } | Self::AdvisoryWarning { span, .. } => Some(span),
            Self::Skipped { .. } | Self::ExecutionFailure { .. } => None,
        }
    }
}

/// Declarative `cargo audit --json` command built with `clapback`.
#[derive(Command, Debug, Clone, PartialEq, Eq)]
#[command(program = "cargo", arg = "audit")]
pub(crate) struct CargoAuditCommand {
    #[arg(long)]
    json: bool,
    #[arg(long = "no-fetch")]
    offline: bool,
    #[command(current_dir)]
    current_dir: Option<PathBuf>,
}

impl CargoAuditCommand {
    /// Creates a `cargo audit --json` command targeting the given crate or workspace path.
    pub(crate) fn new(target_path: impl AsRef<Path>) -> Self {
        let target = target_path.as_ref();
        let dir = if target.is_file() {
            target.parent().unwrap_or_else(|| Path::new("."))
        } else {
            target
        };

        Self {
            json: true,
            offline: false,
            current_dir: Some(dir.to_path_buf()),
        }
    }

    /// Configures whether `--no-fetch` is passed to `cargo audit`.
    pub(crate) fn with_offline(mut self, offline: bool) -> Self {
        self.offline = offline;
        self
    }

    fn lock_file(&self) -> PathBuf {
        self.current_dir
            .as_deref()
            .unwrap_or_else(|| Path::new("."))
            .join("Cargo.lock")
    }

    /// Executes `cargo audit --json` (retrying offline with `--no-fetch` on empty failures).
    pub(crate) fn run(self) -> io::Result<Vec<AuditDiagnostic>> {
        let lock_file = self.lock_file();
        if !lock_file.exists() {
            return Ok(vec![AuditDiagnostic::Skipped {
                reason: "No Cargo.lock found in target directory; skipping security audit"
                    .to_string(),
            }]);
        }

        let output = match self.output_unchecked() {
            Ok(out) => out,
            Err(CommandError::ProgramNotFound(_)) => {
                return Ok(vec![AuditDiagnostic::Skipped {
                    reason:
                        "cargo-audit binary is not installed; skipping dependency security scan"
                            .to_string(),
                }]);
            }
            Err(CommandError::Io(err)) if err.kind() == io::ErrorKind::NotFound => {
                return Ok(vec![AuditDiagnostic::Skipped {
                    reason:
                        "cargo-audit binary is not installed; skipping dependency security scan"
                            .to_string(),
                }]);
            }
            Err(err) => return Err(command_error_to_io(err)),
        };

        let stdout = output.stdout_lossy();
        let stderr = output.stderr_lossy();

        // If fetch/lock failed, retry offline without fetching (--no-fetch).
        if !output.status.success() && stdout.trim().is_empty() {
            if !self.offline
                && let Ok(retry_output) = self.with_offline(true).output_unchecked()
            {
                let retry_stdout = retry_output.stdout_lossy();
                if !retry_stdout.trim().is_empty() {
                    return Ok(parse_audit_json(&retry_stdout, &lock_file));
                }
            }

            let details = if !stderr.trim().is_empty() {
                stderr.trim().to_string()
            } else {
                "cargo audit execution failed".to_string()
            };
            return Ok(vec![AuditDiagnostic::ExecutionFailure { details }]);
        }

        Ok(parse_audit_json(&stdout, &lock_file))
    }
}

#[derive(Debug, Deserialize, Default)]
struct AuditOutput {
    #[serde(default)]
    vulnerabilities: AuditVulnerabilities,
    #[serde(default)]
    warnings: BTreeMap<String, Vec<AuditWarningItem>>,
}

#[derive(Debug, Deserialize, Default)]
struct AuditVulnerabilities {
    #[serde(default)]
    list: Vec<AuditVulnerabilityItem>,
}

#[derive(Debug, Deserialize)]
struct AuditVulnerabilityItem {
    advisory: AuditAdvisory,
    package: AuditPackage,
    #[serde(default)]
    versions: Option<AuditVersions>,
}

#[derive(Debug, Deserialize)]
struct AuditAdvisory {
    id: String,
    title: String,
    #[serde(default)]
    url: Option<String>,
}

#[derive(Debug, Deserialize)]
struct AuditPackage {
    name: String,
    version: String,
}

#[derive(Debug, Deserialize)]
struct AuditVersions {
    #[serde(default)]
    patched: Vec<String>,
}

#[derive(Debug, Deserialize)]
struct AuditWarningItem {
    #[serde(default)]
    package: Option<AuditPackage>,
    #[serde(default)]
    advisory: Option<AuditAdvisory>,
}

/// Parses the JSON output of `cargo audit` into diagnostics.
pub(crate) fn parse_audit_json(json_str: &str, lock_file: &Path) -> Vec<AuditDiagnostic> {
    let trimmed = json_str.trim();
    if trimmed.is_empty() {
        return Vec::new();
    }

    let Ok(audit) = serde_json::from_str::<AuditOutput>(trimmed) else {
        return Vec::new();
    };

    let mut diagnostics = Vec::new();
    let span = Span::new(lock_file.to_path_buf(), 1, 1, 1, 1);

    for vuln in audit.vulnerabilities.list {
        let package = format!("{}@{}", vuln.package.name, vuln.package.version);
        let id = vuln.advisory.id;
        let url = vuln
            .advisory
            .url
            .unwrap_or_else(|| format!("https://rustsec.org/advisories/{id}"));

        let fix = if let Some(versions) = &vuln.versions
            && !versions.patched.is_empty()
        {
            format!(
                "Upgrade '{}' to {}",
                vuln.package.name,
                versions.patched.join(", ")
            )
        } else {
            format!("Consult advisory at {url}")
        };

        diagnostics.push(AuditDiagnostic::Vulnerability {
            package,
            id,
            title: vuln.advisory.title,
            url,
            fix,
            span: span.clone(),
        });
    }

    for (kind, warnings) in audit.warnings {
        for warn in warnings {
            let package = warn.package.map_or_else(
                || "dependency".to_string(),
                |p| format!("{}@{}", p.name, p.version),
            );
            let (id, title) = match warn.advisory {
                Some(advisory) => (advisory.id, advisory.title),
                None => (
                    "notice".to_string(),
                    "dependency advisory notice".to_string(),
                ),
            };

            diagnostics.push(AuditDiagnostic::AdvisoryWarning {
                kind: kind.clone(),
                package,
                id,
                title,
                span: span.clone(),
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

    #[googletest::test]
    fn cargo_audit_command_builds_expected_display_and_offline_flag() {
        let online = CargoAuditCommand::new("/workspace");
        expect_that!(online.to_string(), eq("cargo audit --json"));
        expect_that!(online.current_dir_path(), some(eq(Path::new("/workspace"))));

        let offline = online.with_offline(true);
        expect_that!(offline.to_string(), eq("cargo audit --json --no-fetch"));
    }

    #[googletest::test]
    fn parse_clean_audit_json_returns_empty_diagnostics() -> Result<(), Box<dyn std::error::Error>>
    {
        let json = r#"
{"database":{"advisory-count":1200},"lockfile":{"dependency-count":50},"settings":{},"vulnerabilities":{"found":false,"count":0,"list":[]},"warnings":{}}
"#;
        let diags = parse_audit_json(json, Path::new("Cargo.lock"));
        assert_that!(diags.is_empty(), is_true());
        Ok(())
    }

    #[googletest::test]
    fn parse_vulnerability_audit_json_extracts_diagnostics_with_span_and_fix()
    -> Result<(), Box<dyn std::error::Error>> {
        let json = r#"
{
  "vulnerabilities": {
    "found": true,
    "count": 1,
    "list": [
      {
        "advisory": {
          "id": "RUSTSEC-2020-0071",
          "title": "Potential segfault in time::parse",
          "url": "https://rustsec.org/advisories/RUSTSEC-2020-0071"
        },
        "package": {
          "name": "time",
          "version": "0.1.43"
        },
        "versions": {
          "patched": [">=0.2.23"]
        }
      }
    ]
  },
  "warnings": {}
}
"#;
        let diags = parse_audit_json(json, Path::new("Cargo.lock"));
        assert_that!(diags.len(), eq(1));

        let diag = diags.first().ok_or("expected diagnostic")?;
        assert_that!(
            diag.code().map(|c| c.to_string()),
            some(eq("audit::vulnerability"))
        );
        assert_that!(diag.severity(), some(eq(Severity::Error)));
        assert_that!(
            diag.to_string(),
            contains_substring(
                "Security vulnerability in time@0.1.43: Potential segfault in time::parse (RUSTSEC-2020-0071)"
            )
        );
        assert_that!(
            diag.help().map(|h| h.to_string()),
            some(eq("Upgrade 'time' to >=0.2.23"))
        );
        assert_that!(
            diag.url().map(|u| u.to_string()),
            some(eq("https://rustsec.org/advisories/RUSTSEC-2020-0071"))
        );

        let span = diag.span().ok_or("expected span")?;
        assert_that!(span.file, eq(&PathBuf::from("Cargo.lock")));
        Ok(())
    }

    #[googletest::test]
    fn parse_unmaintained_warning_extracts_warning_diagnostic()
    -> Result<(), Box<dyn std::error::Error>> {
        let json = r#"
{
  "vulnerabilities": { "found": false, "count": 0, "list": [] },
  "warnings": {
    "unmaintained": [
      {
        "package": { "name": "net2", "version": "0.2.37" },
        "advisory": {
          "id": "RUSTSEC-2020-0016",
          "title": "net2 is unmaintained"
        }
      }
    ]
  }
}
"#;
        let diags = parse_audit_json(json, Path::new("Cargo.lock"));
        assert_that!(diags.len(), eq(1));

        let diag = diags.first().ok_or("expected diagnostic")?;
        assert_that!(
            diag.code().map(|c| c.to_string()),
            some(eq("audit::warning"))
        );
        assert_that!(diag.severity(), some(eq(Severity::Warning)));
        assert_that!(
            diag.to_string(),
            contains_substring(
                "Security warning [unmaintained] for net2@0.2.37: net2 is unmaintained (RUSTSEC-2020-0016)"
            )
        );
        Ok(())
    }
}
