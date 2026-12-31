//! `lexmorph run` and `lexmorph lint`: plan the rename, report it, and optionally write and verify it.

use crate::cli::{Common, Format};
use crate::error::{Error, Status};
use crate::io::{Output, report};
use config::Config;
use plan::collisions::Untouched;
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
    if !common.path.is_dir() {
        let path = common.path.display();
        return Err(Error::Config(anyhow::anyhow!("{path}: not a folder")));
    }
    let config_path = common
        .config
        .clone()
        .unwrap_or_else(|| common.path.join("lexmorph.toml"));
    let mut config = Config::load(&config_path).map_err(Error::Config)?;
    if common.reverse {
        config = config.reversed();
    }
    let project = scan::project(&common.path, &config);
    let plan = plan::build(&project, &config);

    let mut findings = plan.findings.clone();
    let config_relative = config_path
        .strip_prefix(&common.path)
        .unwrap_or(&config_path);
    findings.extend(chain_findings(&config, config_relative));
    match mode {
        // no collision scan: after forward, the target word is everywhere by design
        Mode::Lint => findings.extend(collisions::lint_findings(&project, &plan)),
        Mode::Run => findings.extend(collisions::collisions(&project, &config, &plan)),
    }
    let fixing = mode == Mode::Lint && write;
    if fixing {
        findings.extend(collisions::merges(&project, &plan, Untouched::Included));
    }
    // `lint --fix` applies the renames lint reports, so those don't block it
    let has_errors = findings.iter().any(|finding| {
        finding.severity == Severity::Error && !(fixing && finding.code == Code::Rename)
    });

    let verify = if write && !has_errors {
        apply::write(&project, &plan)?;
        apply::verify(&project, &config, &plan)
    } else {
        Vec::new()
    };
    let preview = mode == Mode::Run && !write;
    report_run(
        common.format,
        io,
        &project,
        &plan,
        &findings,
        &verify,
        preview,
    )?;
    let failed = has_errors || verify.iter().any(|verified| !verified.ok);
    Ok(if failed {
        Status::Problems
    } else {
        Status::Clean
    })
}

/// A warning on the config for each chain or swap `allow_chains` let through.
fn chain_findings<'a>(config: &'a Config, path: &'a Path) -> impl Iterator<Item = Finding> + 'a {
    config.chains.iter().map(move |chain| Finding {
        path: path.to_path_buf(),
        line: 0,
        column: 0,
        severity: Severity::Warning,
        code: Code::Chain,
        message: format!(
            "chained rename {chain}: each word is renamed once, in one pass; `lint` will report \
             the new names as leftovers"
        ),
    })
}

/// Writes the run's report, then the verify results, in `format`.
fn report_run(
    format: Format,
    io: &mut Output<'_>,
    project: &scan::Project,
    plan: &plan::Plan,
    findings: &[Finding],
    verify: &[apply::Verified],
    preview: bool,
) -> Result<(), Error> {
    if format == Format::Json {
        writeln!(io.stdout, "{}", report::json(plan, findings, verify)?)?;
        return Ok(());
    }
    report::pretty(io.stdout, project, plan, findings, preview, io.color)?;
    for verified in verify {
        let label = if verified.ok {
            "verify ok:"
        } else {
            "verify failed:"
        };
        writeln!(io.stdout, "{label} {}", verified.command)?;
    }
    Ok(())
}
