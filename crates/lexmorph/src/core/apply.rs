//! Writes a plan to disk (edits, then file and folder renames) and runs the `verify` commands.

use crate::config::Config;
use crate::core::plan::{Plan, apply_edits};
use crate::core::scan::Project;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Suffix of the staged copies; a run that dies mid-way leaves only these behind.
const STAGED: &str = ".lexmorph-staged";

/// `path` with [`STAGED`] appended to its file name.
fn staged(path: &Path) -> PathBuf {
    let mut s = path.as_os_str().to_owned();
    s.push(STAGED);
    PathBuf::from(s)
}

/// Writes the edits, then renames files and folders.
///
/// Every edited file is first written to a staged copy beside it, so a failure while writing
/// changes nothing. Files are then moved through staged names, so a swap (`bla.ts` ↔
/// `hello.ts`) never overwrites one with the other.
///
/// # Errors
///
/// Fails when a staged copy cannot be written (after removing the copies already written), or
/// when a staged file cannot be moved into place; moves done before that stay.
pub fn write(p: &Project, plan: &Plan) -> std::io::Result<()> {
    let mut written: Vec<PathBuf> = Vec::with_capacity(plan.edits.len());
    for (path, edits) in &plan.edits {
        let Some(s) = p.scan(path) else { continue };
        let target = p.root.join(path);
        if let Err(e) = fs::write(staged(&target), apply_edits(&s.src, edits)) {
            for done in &written {
                // the originals are untouched; a staged copy left behind is only clutter
                let _cleanup: std::io::Result<()> = fs::remove_file(staged(done));
            }
            return Err(e);
        }
        written.push(target);
    }
    // ponytail: a rename that fails here leaves earlier ones done; a journal could roll back
    for target in &written {
        fs::rename(staged(target), target)?;
    }
    for old in plan.files.keys() {
        let from = p.root.join(old);
        fs::rename(&from, staged(&from))?;
    }
    for (old, new) in &plan.files {
        let to = p.root.join(new);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(staged(&p.root.join(old)), to)?;
    }
    // deepest first; a dir that still holds files (out of scope or ignored) stays
    for old in plan.folders.keys().rev() {
        match fs::remove_dir(p.root.join(old)) {
            Err(e)
                if !matches!(
                    e.kind(),
                    std::io::ErrorKind::DirectoryNotEmpty | std::io::ErrorKind::NotFound
                ) =>
            {
                return Err(e);
            }
            Ok(()) | Err(_) => {}
        }
    }
    Ok(())
}

/// Runs each distinct `verify` command of a rule that touched something.
#[must_use]
pub fn verify(p: &Project, cfg: &Config, plan: &Plan) -> Vec<(String, bool)> {
    let touched: BTreeSet<usize> = p
        .files
        .iter()
        .filter(|(rel, _)| plan.edits.contains_key(rel) || plan.files.contains_key(rel))
        .filter_map(|(_, r)| *r)
        .collect();
    let mut seen = BTreeSet::new();
    touched
        .into_iter()
        .filter_map(|r| cfg.rules.get(r).and_then(|rule| rule.verify.clone()))
        .filter(|cmd| seen.insert(cmd.clone()))
        .map(|cmd| {
            // child stdout goes to stderr so `--format json` stdout stays parseable
            let (shell, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let ok = std::process::Command::new(shell)
                .arg(flag)
                .arg(&cmd)
                .current_dir(&p.root)
                .stdout(std::io::stderr())
                .status()
                .is_ok_and(|s| s.success());
            (cmd, ok)
        })
        .collect()
}
