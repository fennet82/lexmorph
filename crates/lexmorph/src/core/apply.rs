//! Writes a plan to disk (edits, then file and folder renames) and runs the `verify` commands.

use crate::config::Config;
use crate::core::plan::{Plan, apply_edits};
use crate::core::scan::Project;
use std::collections::BTreeSet;
use std::fs;

/// Writes the edits, then renames files and folders.
///
/// # Errors
///
/// Fails on the first file that cannot be written or moved; earlier changes stay.
pub fn write(p: &Project, plan: &Plan) -> std::io::Result<()> {
    for (path, edits) in &plan.edits {
        let Some(s) = p.scan(path) else { continue };
        fs::write(p.root.join(path), apply_edits(&s.src, edits))?;
    }
    for (old, new) in &plan.files {
        let to = p.root.join(new);
        if let Some(parent) = to.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::rename(p.root.join(old), to)?;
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
