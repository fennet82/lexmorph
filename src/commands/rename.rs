//! `lexmorph run` and `lexmorph lint`: plan the rename, report it, and optionally write and verify it.

use crate::cli::{Common, Format};
use crate::config::Config;
use crate::core::finding::Severity;
use crate::core::{apply, collisions, plan, scan};
use crate::error::{Error, Status};
use crate::io::{Output, report};

/// `run` renames to the `to` words; `lint` reports what still uses the `from` words.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Run,
    Lint,
}

/// Plans the rename; with `write`, applies it and runs the rules' verify commands.
pub fn run(common: &Common, mode: Mode, write: bool, io: &mut Output) -> Result<Status, Error> {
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

    let mut verify: Vec<(String, bool)> = Vec::new();
    if write && !has_errors {
        apply::write(&project, &plan)?;
        verify = apply::verify(&project, &cfg, &plan);
    }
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
