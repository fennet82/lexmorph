//! File and folder renames, and rewriting relative imports that point at them.

use crate::config::{Config, Kind};
use crate::core::finding::{Code, Finding, Severity};
use crate::core::scan::Project;
use crate::core::words::{HitKind, Mode, find};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// `name` with the dictionary applied, if anything in it is renamed.
fn renamed(name: &str, cfg: &Config, mode: Mode) -> Option<String> {
    let hits = find(name, &cfg.pairs, mode);
    hits.iter()
        .any(|h| matches!(h.kind, HitKind::Rename(_)))
        .then(|| crate::core::words::apply(name, &hits))
}

/// `path` with every ancestor folder in `dirs` (old full path -> new name) renamed.
fn moved(path: &Path, dirs: &BTreeMap<PathBuf, String>) -> PathBuf {
    let mut old = PathBuf::new();
    let mut new = PathBuf::new();
    for c in path.components() {
        old.push(c);
        match dirs.get(&old) {
            Some(n) => new.push(n),
            None => new.push(c),
        }
    }
    new
}

/// A file-level finding (no line or column).
fn finding(path: &Path, severity: Severity, code: Code, message: String) -> Finding {
    Finding {
        path: path.to_path_buf(),
        line: 0,
        col: 0,
        severity,
        code,
        message,
    }
}

/// File and folder renames for the files rules cover, with their findings.
#[must_use]
pub fn plan_renames(
    p: &Project,
    cfg: &Config,
) -> (
    BTreeMap<PathBuf, PathBuf>,
    BTreeMap<PathBuf, PathBuf>,
    Vec<Finding>,
) {
    let mut findings = Vec::new();
    let folder_on = |r: &Option<usize>| {
        r.and_then(|r| cfg.rules.get(r))
            .is_some_and(|r| r.kinds.contains(&Kind::Folder))
    };
    let keep = |path: &Path| {
        cfg.keep
            .contains(&path.to_string_lossy().replace('\\', "/"))
    };

    // folders, parents before children (BTreeSet order)
    let dirs: std::collections::BTreeSet<&Path> = p
        .files
        .iter()
        .flat_map(|(f, _)| f.ancestors().skip(1))
        .filter(|d| !d.as_os_str().is_empty())
        .collect();
    let mut dir_names: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut folders = BTreeMap::new();
    for dir in dirs {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        // ponytail: folders always match in segment mode; per-rule mode needs a rule per folder
        let Some(new_name) = renamed(name, cfg, Mode::Segment) else {
            continue;
        };
        if keep(dir) {
            continue;
        }
        let under: Vec<_> = p.files.iter().filter(|(f, _)| f.starts_with(dir)).collect();
        // gitignored files are not walked but would be stranded by the move
        let complete = disk_files(&p.root.join(dir)) == under.len();
        if !complete || !under.iter().all(|(_, r)| folder_on(r)) {
            if under.iter().any(|(_, r)| folder_on(r)) {
                let msg = format!(
                    "folder \"{}\" contains files outside the configured globs; not renamed",
                    dir.display()
                );
                findings.push(finding(dir, Severity::Warning, Code::FolderScope, msg));
            }
            continue;
        }
        let new = moved(dir.parent().unwrap_or_else(|| Path::new("")), &dir_names).join(&new_name);
        if p.root.join(&new).exists() {
            let msg = format!("cannot rename to \"{}\": it already exists", new.display());
            findings.push(finding(dir, Severity::Error, Code::TargetExists, msg));
            continue;
        }
        dir_names.insert(dir.to_path_buf(), new_name);
        folders.insert(dir.to_path_buf(), new);
    }

    let mut files = BTreeMap::new();
    let mut taken = std::collections::HashSet::new();
    let mut own_renamed = std::collections::HashSet::new();
    for (rel, rule) in &p.files {
        let Some(rule) = rule.and_then(|r| cfg.rules.get(r)) else {
            continue;
        };
        let Some(name) = rel.file_name() else {
            continue;
        };
        // a non-UTF-8 name is never renamed itself, but still moves with its folder
        let own = name
            .to_str()
            .filter(|_| rule.kinds.contains(&Kind::File) && !keep(rel))
            .and_then(|n| renamed(n, cfg, rule.mode));
        let new_name = own.as_deref().map_or(name, std::ffi::OsStr::new);
        let new = moved(rel.parent().unwrap_or_else(|| Path::new("")), &dir_names).join(new_name);
        if &new == rel {
            continue;
        }
        if !taken.insert(new.clone()) {
            let msg = format!("cannot rename to \"{}\": it already exists", new.display());
            findings.push(finding(rel, Severity::Error, Code::TargetExists, msg));
            continue;
        }
        if own.is_some() {
            own_renamed.insert(rel.clone());
        }
        files.insert(rel.clone(), new);
    }
    // an existing target is free only if it moves away itself (a swap or chain); dropping one
    // rename can block another, so repeat until nothing changes
    loop {
        let blocked: Vec<PathBuf> = files
            .iter()
            .filter(|&(rel, new)| {
                own_renamed.contains(rel) && !files.contains_key(new) && p.root.join(new).exists()
            })
            .map(|(rel, _)| rel.clone())
            .collect();
        if blocked.is_empty() {
            break;
        }
        for rel in blocked {
            if let Some(new) = files.remove(&rel) {
                let msg = format!("cannot rename to \"{}\": it already exists", new.display());
                findings.push(finding(&rel, Severity::Error, Code::TargetExists, msg));
            }
        }
    }
    (files, folders, findings)
}

/// Number of files under `dir` on disk, ignored ones included.
fn disk_files(dir: &Path) -> usize {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| match e.file_type() {
            Ok(t) if t.is_dir() => disk_files(&e.path()),
            _ => 1,
        })
        .sum()
}

/// Rewrites a relative import specifier (`./x`, `../x`) to follow renames.
#[must_use]
pub fn rewrite_specifier(
    from_file: &Path,
    spec: &str,
    files: &BTreeMap<PathBuf, PathBuf>,
    folders: &BTreeMap<PathBuf, PathBuf>,
) -> Option<String> {
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let mut cur = from_file
        .parent()
        .unwrap_or_else(|| Path::new(""))
        .to_path_buf();
    let parts: Vec<&str> = spec.split('/').collect();
    let mut out = Vec::with_capacity(parts.len());
    let mut changed = false;
    for (i, comp) in parts.iter().enumerate() {
        match *comp {
            "" | "." => out.push(comp.to_string()),
            ".." => {
                cur.pop();
                out.push(comp.to_string());
            }
            c => {
                cur.push(c);
                let exact = folders
                    .get(&cur)
                    .or_else(|| files.get(&cur))
                    .and_then(|n| n.file_name())
                    .map(|n| n.to_string_lossy().into_owned());
                // `./bla.service` → bla.service.ts; `./bla.js` → bla.ts (ESM-style extension)
                let by_stem = || {
                    let want = Path::new(c);
                    files
                        .iter()
                        .filter(|(old, _)| old.parent() == cur.parent())
                        .find_map(|(old, new)| {
                            let (old_stem, new_stem) =
                                (old.file_stem()?.to_str()?, new.file_stem()?.to_str()?);
                            if c == old_stem {
                                Some(new_stem.to_owned())
                            } else if want.file_stem()?.to_str()? == old_stem {
                                Some(format!("{new_stem}.{}", want.extension()?.to_str()?))
                            } else {
                                None
                            }
                        })
                };
                let new = exact.or_else(|| {
                    if i + 1 == parts.len() {
                        by_stem()
                    } else {
                        None
                    }
                });
                match new {
                    Some(n) if n != c => {
                        changed = true;
                        out.push(n);
                    }
                    _ => out.push(c.to_owned()),
                }
            }
        }
    }
    changed.then(|| out.join("/"))
}

#[cfg(test)]
mod tests;
