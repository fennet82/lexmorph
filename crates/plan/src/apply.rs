//! Writes a plan to disk (edits, then file and folder renames) and runs the `verify` commands.

use crate::{Plan, apply_edits};
use config::Config;
use scan::Project;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

/// Suffix of the staged copies; a run that dies mid-way leaves only these behind.
const STAGED: &str = ".lexmorph-staged";

/// `path` with [`STAGED`] appended to its file name.
fn staged(path: &Path) -> PathBuf {
    let mut os_path = path.as_os_str().to_owned();
    os_path.push(STAGED);
    PathBuf::from(os_path)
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
pub fn write(project: &Project, plan: &Plan) -> std::io::Result<()> {
    let written = stage_edits(project, plan)?;
    // ponytail: a rename that fails here leaves earlier ones done; a journal could roll back
    for target in &written {
        fs::rename(staged(target), target)?;
    }
    move_files(&project.root, plan)?;
    // deepest first; a dir that still holds files (out of scope or ignored) stays
    for old in plan.folders.keys().rev() {
        remove_if_empty(&project.root.join(old))?;
    }
    Ok(())
}

/// Writes every edited file to its staged copy; on failure removes the copies already written.
fn stage_edits(project: &Project, plan: &Plan) -> std::io::Result<Vec<PathBuf>> {
    let mut written: Vec<PathBuf> = Vec::with_capacity(plan.edits.len());
    for (path, edits) in &plan.edits {
        let Some(scan) = project.scan(path) else {
            continue;
        };
        let target = project.root.join(path);
        if let Err(error) = fs::write(staged(&target), apply_edits(&scan.source, edits)) {
            for done in &written {
                // the originals are untouched; a staged copy left behind is only clutter
                let _cleanup: std::io::Result<()> = fs::remove_file(staged(done));
            }
            return Err(error);
        }
        written.push(target);
    }
    Ok(written)
}

/// Moves renamed files out of the way first, then into place, so swaps never overwrite.
fn move_files(root: &Path, plan: &Plan) -> std::io::Result<()> {
    for old in plan.files.keys() {
        let from = root.join(old);
        fs::rename(&from, staged(&from))?;
    }
    for (old, new) in &plan.files {
        let to = root.join(new);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(staged(&root.join(old)), to)?;
    }
    Ok(())
}

/// Removes `dir` if it is empty; one that still holds files, or is gone already, is fine.
fn remove_if_empty(dir: &Path) -> std::io::Result<()> {
    match fs::remove_dir(dir) {
        Err(error)
            if !matches!(
                error.kind(),
                std::io::ErrorKind::DirectoryNotEmpty | std::io::ErrorKind::NotFound
            ) =>
        {
            Err(error)
        }
        Ok(()) | Err(_) => Ok(()),
    }
}

/// The outcome of one `verify` command.
#[derive(Clone, Debug, Serialize)]
pub struct Verified {
    /// The shell command, as written in the config.
    #[serde(rename = "cmd")]
    pub command: String,
    /// Whether it exited successfully.
    pub ok: bool,
}

/// Runs each distinct `verify` command of a rule that touched something.
#[must_use]
pub fn verify(project: &Project, config: &Config, plan: &Plan) -> Vec<Verified> {
    let touched: BTreeSet<usize> = project
        .files
        .iter()
        .filter(|(relative_path, _)| {
            plan.edits.contains_key(relative_path) || plan.files.contains_key(relative_path)
        })
        .filter_map(|(_, rule_index)| *rule_index)
        .collect();
    let mut seen = BTreeSet::new();
    touched
        .into_iter()
        .filter_map(|rule_index| {
            config
                .rules
                .get(rule_index)
                .and_then(|rule| rule.verify.clone())
        })
        .filter(|command| seen.insert(command.clone()))
        .map(|command| {
            // child stdout goes to stderr so `--format json` stdout stays parseable
            let (shell, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let ok = std::process::Command::new(shell)
                .arg(flag)
                .arg(&command)
                .current_dir(&project.root)
                .stdout(std::io::stderr())
                .status()
                .is_ok_and(|status| status.success());
            Verified { command, ok }
        })
        .collect()
}
