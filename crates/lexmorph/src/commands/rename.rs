//! `lexmorph run` and `lexmorph lint`: plan the rename, report it, and optionally write and verify it.

use crate::cli::{Common, Format};
use crate::error::{Error, Status};
use crate::io::report::{Outcome, Report};
use crate::io::{Output, report};
use config::Config;
use plan::collisions::Untouched;
use plan::coverage::coverage;
use plan::finding::{Code, Finding, Severity};
use plan::{apply, collisions};
use std::path::Path;

/// `run` renames to the `to` words; `lint` reports what still uses the `from` words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Rename `from` to `to`.
    Run,
    /// Report every remaining `from` occurrence as an error.
    Lint,
}

/// Plans the rename; with `write`, applies it and runs the rules' verify commands.
///
/// # Errors
///
/// [`Error::Config`] for a bad config or a path that is not a folder; [`Error::Io`] when files or output cannot be written.
pub fn run(common: &Common, mode: Mode, write: bool, io: &mut Output<'_>) -> Result<Status, Error> {
    let (mut config, config_path) = super::load(&common.path, common.config.as_deref())?;
    if common.reverse {
        config = config.reversed();
    }
    let project = scan::project(&common.path, &config);
    let plan = plan::build(&project, &config);

    let config_relative = config_path
        .strip_prefix(&common.path)
        .unwrap_or(&config_path);
    let findings = findings(&project, &config, &plan, config_relative, mode, write);
    // `lint --fix` applies the renames lint reports, so those don't block it
    let fixing = mode == Mode::Lint && write;
    let has_errors = findings.iter().any(|finding| {
        finding.severity == Severity::Error && !(fixing && finding.code == Code::Rename)
    });
    let checks = apply::checks(&project, &config, &plan);
    let outcome = match (write, mode) {
        (true, _) if has_errors => Outcome::Refused,
        (true, _) => Outcome::Written,
        (false, Mode::Run) => Outcome::Preview,
        (false, Mode::Lint) => Outcome::Lint,
    };
    let verified = if outcome == Outcome::Written {
        apply::write(&project, &plan)?;
        apply::verify(&project, &checks)
    } else {
        Vec::new()
    };
    let failed = has_errors || verified.iter().any(|check| !check.ok);
    let report = Report {
        project: &project,
        plan: &plan,
        findings: &findings,
        checks: &checks,
        verified: &verified,
        outcome,
        reverse: common.reverse,
    };
    match common.format {
        Format::Json => writeln!(io.stdout, "{}", report::json(&report)?)?,
        Format::Pretty => report::pretty(io.stdout, &report, io.color)?,
    }
    Ok(if failed {
        Status::Problems
    } else {
        Status::Clean
    })
}

/// The plan's findings, plus those about the config at `path` and the names already taken.
fn findings(
    project: &scan::Project,
    config: &Config,
    plan: &plan::Plan,
    path: &Path,
    mode: Mode,
    write: bool,
) -> Vec<Finding> {
    let mut findings = plan.findings.clone();
    findings.extend(chain_findings(config, path));
    findings.extend(coverage(project, config, path));
    match mode {
        // no collision scan: after forward, the target word is everywhere by design
        Mode::Lint => findings.extend(collisions::lint_findings(project, plan)),
        Mode::Run => findings.extend(collisions::collisions(project, config, plan)),
    }
    if mode == Mode::Lint && write {
        findings.extend(collisions::merges(project, plan, Untouched::Included));
    }
    findings
}

/// A warning on the config for each chain or swap `allow_chains` let through.
fn chain_findings<'a>(config: &'a Config, path: &'a Path) -> impl Iterator<Item = Finding> + 'a {
    config.chains.iter().map(move |chain| {
        let message = format!(
            "chained rename {chain}: each word is renamed once, in one pass; `lint` will report \
             the new names as leftovers"
        );
        Finding::new(path, (0, 0), Code::Chain, message)
    })
}
