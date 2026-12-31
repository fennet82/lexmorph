//! Writes a plan to disk (edits, file and folder renames) and runs the `verify` commands.

use crate::{Plan, apply_edits};
use config::Config;
use scan::Project;
use serde::Serialize;
use std::collections::BTreeSet;
use std::fs;
use std::io::{Error, ErrorKind, Result, Write as _};
use std::path::{Path, PathBuf};

/// Suffix of an edited file's new text until it is moved into place.
const STAGED: &str = ".lexmorph-staged";

/// Suffix of an original while its replacement is moved into place.
const ORIGINAL: &str = ".lexmorph-original";

/// `path` with `suffix` appended to its file name.
fn beside(path: &Path, suffix: &str) -> PathBuf {
    let mut os_path = path.as_os_str().to_owned();
    os_path.push(suffix);
    PathBuf::from(os_path)
}

/// An I/O error with what lexmorph knows about it.
#[derive(Debug, thiserror::Error)]
#[error("{message}")]
struct Explained {
    /// The whole message.
    message: String,
    /// The original error.
    source: Error,
}

/// `source` explained by `message`; the kind is kept.
fn explain(message: String, source: Error) -> Error {
    Error::new(source.kind(), Explained { message, source })
}

/// `error` with the path it is about.
fn at(path: &Path, error: Error) -> Error {
    explain(format!("{}: {error}", path.display()), error)
}

/// [`at`], saying what to do when `path` is a file an interrupted run left behind.
fn taken(path: &Path, error: Error) -> Error {
    let shown = path.display().to_string();
    let advice = if error.kind() != ErrorKind::AlreadyExists {
        return at(path, error);
    } else if shown.ends_with(STAGED) {
        "is left from an interrupted run; delete it"
    } else if shown.ends_with(ORIGINAL) {
        "holds the original text from an interrupted run; restore or delete it"
    } else {
        return at(path, error);
    };
    let message = format!(
        "{shown} {advice}, then run again (there may be more: look for *{ORIGINAL} and *{STAGED})"
    );
    explain(message, error)
}

/// Writes the edits and renames files and folders: all of it, or nothing.
///
/// New text is staged beside each file, then every original is set aside, then everything
/// moves to its final name, so a swap (`bla.ts` ↔ `hello.ts`) never overwrites one with the
/// other. A failure on the way undoes the steps already done.
///
/// # Errors
///
/// Fails when a file cannot be written or moved, when a path it needs is taken, or when a file
/// changed on disk since it was scanned. The project is then as it was, unless the error says
/// that a file could not be restored, or that only the cleanup failed.
pub fn write(project: &Project, plan: &Plan) -> Result<()> {
    let mut journal = Journal::default();
    if let Err(error) = place(project, plan, &mut journal) {
        return Err(journal.undo(error));
    }
    let mut leftovers = Vec::new();
    for path in plan.edits.keys() {
        let original = beside(&project.root.join(path), ORIGINAL);
        if let Err(error) = fs::remove_file(&original) {
            leftovers.push(at(&original, error));
        }
    }
    if let Some(first) = leftovers.pop() {
        let message = format!(
            "the rename is done, but old text could not be deleted: {first} ({} more)",
            leftovers.len()
        );
        return Err(explain(message, first));
    }
    // deepest first; a dir that still holds files (out of scope or ignored) stays
    for old in plan.folders.keys().rev() {
        remove_if_empty(&project.root.join(old))?;
    }
    Ok(())
}

/// The undoable part of [`write`]: stages, sets the originals aside, moves into place.
fn place(project: &Project, plan: &Plan, journal: &mut Journal) -> Result<()> {
    for path in plan.edits.keys() {
        journal.stage(project, plan, path)?;
    }
    let touched: BTreeSet<&PathBuf> = plan.edits.keys().chain(plan.files.keys()).collect();
    for path in &touched {
        let file = project.root.join(path);
        let original = beside(&file, ORIGINAL);
        journal.rename(&file, &original)?;
        if plan.edits.contains_key(*path) {
            check_unchanged(project, path, &original)?;
        }
    }
    for path in touched {
        let new = project.root.join(plan.files.get(path).unwrap_or(path));
        if let Some(parent) = new.parent() {
            journal.create_folder(parent)?;
        }
        let suffix = if plan.edits.contains_key(path) {
            STAGED
        } else {
            ORIGINAL
        };
        journal.rename(&beside(&project.root.join(path), suffix), &new)?;
    }
    Ok(())
}

/// Fails if the file at `path`, now set aside as `original`, is not the text that was scanned.
fn check_unchanged(project: &Project, path: &Path, original: &Path) -> Result<()> {
    let text = fs::read(original).map_err(|error| at(original, error))?;
    if project
        .scan(path)
        .is_some_and(|scan| scan.source.as_bytes() == text)
    {
        return Ok(());
    }
    let message = format!("{}: changed during the run; run again", path.display());
    Err(Error::other(message))
}

/// The steps done so far, so that a failure can undo them.
#[derive(Debug, Default)]
struct Journal {
    /// Staged files written.
    staged: Vec<PathBuf>,
    /// Folders created, outermost first.
    folders: Vec<PathBuf>,
    /// Renames done, as (from, to).
    renames: Vec<(PathBuf, PathBuf)>,
}

impl Journal {
    /// Writes the new text of `path` to its staged file, with the original's permissions.
    fn stage(&mut self, project: &Project, plan: &Plan, path: &Path) -> Result<()> {
        let (Some(scan), Some(edits)) = (project.scan(path), plan.edits.get(path)) else {
            return Ok(());
        };
        let target = project.root.join(path);
        let staged = beside(&target, STAGED);
        // `create_new` never opens what is already there, so a planted symlink is not followed
        let mut file = fs::File::create_new(&staged).map_err(|error| taken(&staged, error))?;
        self.staged.push(staged.clone());
        file.write_all(apply_edits(&scan.source, edits).as_bytes())
            .and_then(|()| file.set_permissions(fs::metadata(&target)?.permissions()))
            .map_err(|error| at(&staged, error))
    }

    /// Creates `folder` and the missing folders above it.
    fn create_folder(&mut self, folder: &Path) -> Result<()> {
        let missing: Vec<&Path> = folder
            .ancestors()
            .take_while(|ancestor| !ancestor.exists())
            .collect();
        for new in missing.into_iter().rev() {
            fs::create_dir_all(new).map_err(|error| at(new, error))?;
            self.folders.push(new.to_path_buf());
        }
        Ok(())
    }

    /// Renames `from` to `to`, refusing to replace anything already there.
    fn rename(&mut self, from: &Path, to: &Path) -> Result<()> {
        if to.symlink_metadata().is_ok() {
            return Err(taken(to, Error::from(ErrorKind::AlreadyExists)));
        }
        fs::rename(from, to).map_err(|error| at(from, error))?;
        self.renames.push((from.to_path_buf(), to.to_path_buf()));
        Ok(())
    }

    /// Undoes every step, newest first; returns `error` with any file it could not restore.
    fn undo(self, error: Error) -> Error {
        let mut stuck = Vec::new();
        for (from, to) in self.renames.iter().rev() {
            // something new at `from` was written by another program: keep both
            let restored = if from.symlink_metadata().is_ok() {
                Err(Error::from(ErrorKind::AlreadyExists))
            } else {
                fs::rename(to, from)
            };
            if let Err(why) = restored {
                stuck.push(format!("{} from {} ({why})", from.display(), to.display()));
            }
        }
        for staged in &self.staged {
            // the original is back in place; a staged copy left behind is only clutter
            let _cleanup: Result<()> = fs::remove_file(staged);
        }
        for folder in self.folders.iter().rev() {
            // one that is not empty holds something another program put there
            let _cleanup: Result<()> = fs::remove_dir(folder);
        }
        if stuck.is_empty() {
            return error;
        }
        let message = format!("{error}; could not restore {}", stuck.join(", "));
        explain(message, error)
    }
}

/// Removes `dir` if it is empty; one that still holds files, or is gone already, is fine.
fn remove_if_empty(dir: &Path) -> Result<()> {
    match fs::remove_dir(dir) {
        Err(error)
            if !matches!(
                error.kind(),
                ErrorKind::DirectoryNotEmpty | ErrorKind::NotFound
            ) =>
        {
            Err(at(dir, error))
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

/// A `verify` command a plan calls for.
#[derive(Clone, Debug, Serialize)]
pub struct Check {
    /// The shell command, as written in the config.
    #[serde(rename = "cmd")]
    pub command: String,
    /// The config files its rule is written in, nearest first.
    pub sources: Vec<PathBuf>,
}

/// Each distinct `verify` command of a rule whose files the plan changes.
#[must_use]
pub fn checks(project: &Project, config: &Config, plan: &Plan) -> Vec<Check> {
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
        .filter_map(|rule_index| config.rules.get(rule_index))
        .filter_map(|rule| {
            let command = rule.verify.clone()?;
            seen.insert(command.clone()).then(|| Check {
                command,
                sources: rule.sources.clone(),
            })
        })
        .collect()
}

/// Runs `checks` in the project root.
#[must_use]
pub fn verify(project: &Project, checks: &[Check]) -> Vec<Verified> {
    checks
        .iter()
        .map(|check| {
            // child stdout goes to stderr so `--format json` stdout stays parseable
            let (shell, flag) = if cfg!(windows) {
                ("cmd", "/C")
            } else {
                ("sh", "-c")
            };
            let ok = std::process::Command::new(shell)
                .arg(flag)
                .arg(&check.command)
                .current_dir(&project.root)
                .stdout(std::io::stderr())
                .status()
                .is_ok_and(|status| status.success());
            Verified {
                command: check.command.clone(),
                ok,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testkit::plan_for;

    #[test]
    fn a_file_saved_during_the_run_is_not_overwritten() {
        let files = [
            ("a.ts", "const blaA = 1;\n"),
            ("bla.ts", "const bla = 1;\n"),
        ];
        let (dir, project, _, plan) = plan_for(&files, r#"["variable", "file"]"#, "[]");
        let saved = "const bla = 1; // saved\n";
        fs::write(dir.path().join("bla.ts"), saved).unwrap();
        let error = write(&project, &plan).unwrap_err();
        assert!(error.to_string().contains("bla.ts: changed"), "{error}");
        let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
        assert_eq!(
            (read("a.ts").as_str(), read("bla.ts").as_str()),
            (files[0].1, saved)
        );
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    }

    #[test]
    fn an_undone_write_leaves_no_folders() {
        let files = [("bla/deep/a.ts", ""), ("bla/deep/bla.ts", "")];
        let (dir, project, _, mut plan) = plan_for(&files, r#"["file", "folder"]"#, "[]");
        // too long for any file system, so only the last step fails
        let long = PathBuf::from("hello/deep").join("x".repeat(300));
        plan.files.insert(PathBuf::from("bla/deep/bla.ts"), long);
        write(&project, &plan).unwrap_err();
        let left: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, ["bla"]);
        assert_eq!(
            fs::read_dir(dir.path().join("bla/deep")).unwrap().count(),
            2
        );
    }

    #[test]
    fn a_leftover_of_an_interrupted_run_is_explained() {
        let files = [("a.ts", "const bla = 1;\n")];
        for (suffix, expected) in [(STAGED, "delete it"), (ORIGINAL, "holds the original")] {
            let (dir, project, _, plan) = plan_for(&files, r#"["variable"]"#, "[]");
            fs::write(dir.path().join(format!("a.ts{suffix}")), "").unwrap();
            let error = write(&project, &plan).unwrap_err().to_string();
            assert!(error.contains(expected), "{error}");
            assert!(error.contains("*.lexmorph-original"), "{error}");
        }
    }
}
