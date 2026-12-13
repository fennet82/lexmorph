//! `lexmorph run` and `lexmorph lint`: plan the rename, report it, and optionally write and verify it.

use crate::cli::{Common, Format};
use crate::config::Config;
use crate::core::finding::{Code, Finding, Severity};
use crate::core::{apply, collisions, plan, scan};
use crate::error::{Error, Status};
use crate::io::{Output, report};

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
/// [`Error::Config`] for a bad config; [`Error::Io`] when files or output cannot be written.
pub fn run(common: &Common, mode: Mode, write: bool, io: &mut Output<'_>) -> Result<Status, Error> {
    let cfg_path = common
        .config
        .clone()
        .unwrap_or_else(|| common.path.join("lexmorph.toml"));
    let mut cfg = Config::load(&cfg_path).map_err(Error::Config)?;
    if common.reverse {
        cfg = cfg.reversed();
    }
    let project = scan::project(&common.path, &cfg);
    let plan = plan::build(&project, &cfg);

    let mut findings = plan.findings.clone();
    let cfg_rel = cfg_path.strip_prefix(&common.path).unwrap_or(&cfg_path);
    findings.extend(cfg.chains.iter().map(|chain| Finding {
        path: cfg_rel.to_path_buf(),
        line: 0,
        col: 0,
        severity: Severity::Warning,
        code: Code::Chain,
        message: format!(
            "chained rename {chain}: each word is renamed once, in one pass; `lint` will report \
             the new names as leftovers"
        ),
    }));
    match mode {
        // no collision scan: after forward, the target word is everywhere by design
        Mode::Lint => findings.extend(collisions::lint_findings(&project, &plan)),
        Mode::Run => findings.extend(collisions::collisions(&project, &cfg, &plan)),
    }
    // `lint --fix` applies the renames lint reports, so those don't block it
    let blocking = if mode == Mode::Lint && write {
        &plan.findings
    } else {
        &findings
    };
    let has_errors = blocking.iter().any(|f| f.severity == Severity::Error);

    let verify = if write && !has_errors {
        apply::write(&project, &plan)?;
        apply::verify(&project, &cfg, &plan)
    } else {
        Vec::new()
    };
    match common.format {
        Format::Json => writeln!(io.out, "{}", report::json(&plan, &findings, &verify)?)?,
        Format::Pretty => {
            let preview = mode == Mode::Run && !write;
            report::pretty(io.out, &project, &plan, &findings, preview, io.color)?;
            for (cmd, ok) in &verify {
                let label = if *ok { "verify ok:" } else { "verify failed:" };
                writeln!(io.out, "{label} {cmd}")?;
            }
        }
    }
    let failed = has_errors || verify.iter().any(|(_, ok)| !ok);
    Ok(if failed {
        Status::Problems
    } else {
        Status::Clean
    })
}
