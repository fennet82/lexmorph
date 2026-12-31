//! File and folder renames, and rewriting relative imports that point at them.

use crate::finding::{Code, Finding, Severity};
use config::{Config, Kind};
use scan::Project;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use words::{HitKind, Mode, find};

/// `name` with the dictionary applied, if anything in it is renamed.
fn renamed(name: &str, config: &Config, mode: Mode) -> Option<String> {
    let hits = find(name, &config.pairs, mode);
    hits.iter()
        .any(|hit| matches!(hit.kind, HitKind::Rename(_)))
        .then(|| words::apply(name, &hits))
}

/// `path` with every ancestor folder in `dirs` (old full path -> new name) renamed.
fn moved(path: &Path, dirs: &BTreeMap<PathBuf, String>) -> PathBuf {
    let mut old = PathBuf::new();
    let mut new = PathBuf::new();
    for component in path.components() {
        old.push(component);
        match dirs.get(&old) {
            Some(new_name) => new.push(new_name),
            None => new.push(component),
        }
    }
    new
}

/// A file-level finding (no line or column).
fn finding(path: &Path, severity: Severity, code: Code, message: String) -> Finding {
    Finding {
        path: path.to_path_buf(),
        line: 0,
        column: 0,
        severity,
        code,
        message,
    }
}

/// Whether `config.keep` lists `path` (with `/` separators).
fn is_kept(config: &Config, path: &Path) -> bool {
    config
        .keep
        .contains(&path.to_string_lossy().replace('\\', "/"))
}

/// Whether something is at `path`, a dangling symlink included.
fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// Error for a rename whose target path is taken.
fn target_exists(path: &Path, new: &Path) -> Finding {
    let message = format!("cannot rename to \"{}\": it already exists", new.display());
    finding(path, Severity::Error, Code::TargetExists, message)
}

/// File and folder renames for the files rules cover, with their findings.
#[must_use]
pub fn plan_renames(
    project: &Project,
    config: &Config,
) -> (
    BTreeMap<PathBuf, PathBuf>,
    BTreeMap<PathBuf, PathBuf>,
    Vec<Finding>,
) {
    let mut findings = Vec::new();
    let (folders, dir_names) = plan_folders(project, config, &mut findings);
    let mut files = BTreeMap::new();
    let mut taken = std::collections::HashSet::new();
    let mut own_renamed = std::collections::HashSet::new();
    for (relative_path, rule) in &project.files {
        let Some(rule) = rule.and_then(|rule| config.rules.get(rule)) else {
            continue;
        };
        let Some(name) = relative_path.file_name() else {
            continue;
        };
        // a non-UTF-8 name is never renamed itself, but still moves with its folder
        let own = name
            .to_str()
            .filter(|_| rule.kinds.contains(&Kind::File) && !is_kept(config, relative_path))
            .and_then(|name| renamed(name, config, rule.mode));
        let new_name = own.as_deref().map_or(name, std::ffi::OsStr::new);
        let parent = relative_path.parent().unwrap_or_else(|| Path::new(""));
        let new = moved(parent, &dir_names).join(new_name);
        if &new == relative_path {
            continue;
        }
        if !taken.insert(new.clone()) {
            findings.push(target_exists(relative_path, &new));
            continue;
        }
        if own.is_some() {
            own_renamed.insert(relative_path.clone());
        }
        files.insert(relative_path.clone(), new);
    }
    drop_blocked(project, &mut files, &own_renamed, &mut findings);
    (files, folders, findings)
}

/// Folder renames (old → new path) and each renamed folder's new name, parents first.
///
/// A folder may move onto an existing one only if that one moves away too (a swap or chain).
/// Blocking a folder changes its children's paths, so it plans again until nothing is blocked.
fn plan_folders(
    project: &Project,
    config: &Config,
    findings: &mut Vec<Finding>,
) -> (BTreeMap<PathBuf, PathBuf>, BTreeMap<PathBuf, String>) {
    let mut blocked: BTreeMap<PathBuf, PathBuf> = BTreeMap::new();
    loop {
        let (folders, dir_names, scope_findings) = folder_candidates(project, config, &blocked);
        let newly_blocked: Vec<(PathBuf, PathBuf)> = folders
            .iter()
            .filter(|&(_, new)| !folders.contains_key(new) && is_taken(&project.root.join(new)))
            .map(|(old, new)| (old.clone(), new.clone()))
            .collect();
        if newly_blocked.is_empty() {
            findings.extend(scope_findings);
            findings.extend(blocked.iter().map(|(old, new)| target_exists(old, new)));
            return (folders, dir_names);
        }
        blocked.extend(newly_blocked);
    }
}

/// Folder renames planned without checking their targets, skipping `blocked` folders.
fn folder_candidates(
    project: &Project,
    config: &Config,
    blocked: &BTreeMap<PathBuf, PathBuf>,
) -> (
    BTreeMap<PathBuf, PathBuf>,
    BTreeMap<PathBuf, String>,
    Vec<Finding>,
) {
    let folder_on = |rule: &Option<usize>| {
        rule.and_then(|rule| config.rules.get(rule))
            .is_some_and(|rule| rule.kinds.contains(&Kind::Folder))
    };
    // BTreeSet order puts parents before their children
    let dirs: std::collections::BTreeSet<&Path> = project
        .files
        .iter()
        .flat_map(|(file, _)| file.ancestors().skip(1))
        .filter(|ancestor| !ancestor.as_os_str().is_empty())
        .collect();
    let mut findings = Vec::new();
    let mut dir_names: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut folders = BTreeMap::new();
    for dir in dirs {
        let Some(name) = dir.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        // ponytail: folders always match in segment mode; per-rule mode needs a rule per folder
        let Some(new_name) = renamed(name, config, Mode::Segment) else {
            continue;
        };
        if is_kept(config, dir) || blocked.contains_key(dir) {
            continue;
        }
        let under: Vec<_> = project
            .files
            .iter()
            .filter(|(file, _)| file.starts_with(dir))
            .collect();
        // gitignored files are not walked but would be stranded by the move
        let complete = disk_files(&project.root.join(dir)) == under.len();
        if !complete || !under.iter().all(|(_, rule)| folder_on(rule)) {
            if under.iter().any(|(_, rule)| folder_on(rule)) {
                let message = format!(
                    "folder \"{}\" contains files outside the configured globs; not renamed",
                    dir.display()
                );
                findings.push(finding(dir, Severity::Warning, Code::FolderScope, message));
            }
            continue;
        }
        let parent = dir.parent().unwrap_or_else(|| Path::new(""));
        let new = moved(parent, &dir_names).join(&new_name);
        dir_names.insert(dir.to_path_buf(), new_name);
        folders.insert(dir.to_path_buf(), new);
    }
    (folders, dir_names, findings)
}

/// Drops file renames whose existing target does not move away itself (a swap or chain).
///
/// Dropping one rename can block another, so it repeats until nothing changes.
fn drop_blocked(
    project: &Project,
    files: &mut BTreeMap<PathBuf, PathBuf>,
    own_renamed: &std::collections::HashSet<PathBuf>,
    findings: &mut Vec<Finding>,
) {
    loop {
        let blocked: Vec<PathBuf> = files
            .iter()
            .filter(|&(relative_path, new)| {
                own_renamed.contains(relative_path)
                    && !files.contains_key(new)
                    && is_taken(&project.root.join(new))
            })
            .map(|(relative_path, _)| relative_path.clone())
            .collect();
        if blocked.is_empty() {
            return;
        }
        for relative_path in blocked {
            if let Some(new) = files.remove(&relative_path) {
                findings.push(target_exists(&relative_path, &new));
            }
        }
    }
}

/// Number of files under `dir` on disk, ignored ones included.
fn disk_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| match entry.file_type() {
            Ok(kind) if kind.is_dir() => disk_files(&entry.path()),
            _ => 1,
        })
        .sum()
}

/// Rewrites a relative import specifier (`./x`, `../x`) to follow renames.
#[must_use]
pub fn rewrite_specifier(
    from_file: &Path,
    specifier: &str,
    files: &BTreeMap<PathBuf, PathBuf>,
    folders: &BTreeMap<PathBuf, PathBuf>,
) -> Option<String> {
    if !(specifier.starts_with("./") || specifier.starts_with("../")) {
        return None;
    }
    let mut current = from_file
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .to_path_buf();
    let parts: Vec<&str> = specifier.split('/').collect();
    let mut out = Vec::with_capacity(parts.len());
    let mut changed = false;
    for (index, component) in parts.iter().enumerate() {
        match *component {
            "" | "." => out.push(component.to_string()),
            ".." => {
                current.pop();
                out.push(component.to_string());
            }
            name => {
                current.push(name);
                let is_last = index + 1 == parts.len();
                match renamed_component(&current, name, is_last, files, folders) {
                    Some(renamed) if renamed != name => {
                        changed = true;
                        out.push(renamed);
                    }
                    Some(_) | None => out.push(name.to_owned()),
                }
            }
        }
    }
    changed.then(|| out.join("/"))
}

/// The new name of the specifier component `name`, now resolved to `current`, if it moves.
fn renamed_component(
    current: &Path,
    name: &str,
    is_last: bool,
    files: &BTreeMap<PathBuf, PathBuf>,
    folders: &BTreeMap<PathBuf, PathBuf>,
) -> Option<String> {
    let exact = |path: &Path| {
        let renamed = folders.get(path).or_else(|| files.get(path))?.file_name()?;
        Some(renamed.to_string_lossy().into_owned())
    };
    if !is_last {
        return exact(current);
    }
    // only the last component may carry `?raw` or `#anchor`, or leave out the file's extension
    let (file, suffix) = name.split_at(name.find(['?', '#']).unwrap_or(name.len()));
    let path = current.with_file_name(file);
    let renamed = exact(&path).or_else(|| renamed_by_stem(&path, file, files))?;
    Some(renamed + suffix)
}

/// Extensions a TypeScript file is imported by once compiled, and its own.
const COMPILED: [&[&str]; 2] = [&["js", "jsx", "mjs", "cjs"], &["ts", "tsx", "mts", "cts"]];

/// A renamed file matched by stem: `./bla.service` → bla.service.ts, `./bla.js` → bla.ts (ESM).
///
/// Any other extension names a file of its own: `./bla.css` does not follow `bla.ts`.
fn renamed_by_stem(
    current: &Path,
    name: &str,
    files: &BTreeMap<PathBuf, PathBuf>,
) -> Option<String> {
    let want = Path::new(name);
    let [compiled, sources] = COMPILED;
    files
        .iter()
        .filter(|(old, _)| old.parent() == current.parent())
        .find_map(|(old, new)| {
            let (old_stem, new_stem) = (old.file_stem()?.to_str()?, new.file_stem()?.to_str()?);
            if name == old_stem {
                return Some(new_stem.to_owned());
            }
            let extension = want.extension()?.to_str()?;
            let follows = want.file_stem()?.to_str()? == old_stem
                && compiled.contains(&extension)
                && sources.contains(&old.extension()?.to_str()?);
            follows.then(|| format!("{new_stem}.{extension}"))
        })
}

#[cfg(test)]
mod tests;
