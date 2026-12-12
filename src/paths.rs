use crate::config::{Config, Kind};
use crate::plan::{Finding, Severity};
use crate::scan::Project;
use crate::words::{find, HitKind, Mode};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn renamed(name: &str, cfg: &Config, mode: Mode) -> Option<String> {
    let hits = find(name, &cfg.pairs, mode);
    hits.iter().any(|h| matches!(h.kind, HitKind::Rename(_))).then(|| crate::words::apply(name, &hits))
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

fn finding(path: &Path, severity: Severity, code: &'static str, message: String) -> Finding {
    Finding { path: path.to_path_buf(), line: 0, col: 0, severity, code, message }
}

pub fn plan_renames(
    p: &Project,
    cfg: &Config,
) -> (BTreeMap<PathBuf, PathBuf>, BTreeMap<PathBuf, PathBuf>, Vec<Finding>) {
    let mut findings = Vec::new();
    let folder_on = |r: &Option<usize>| r.is_some_and(|r| cfg.rules[r].kinds.contains(&Kind::Folder));
    let keep = |path: &Path| cfg.keep.contains(&path.to_string_lossy().replace('\\', "/"));

    // folders, parents before children (BTreeSet order)
    let dirs: std::collections::BTreeSet<&Path> =
        p.files.iter().flat_map(|(f, _)| f.ancestors().skip(1)).filter(|d| !d.as_os_str().is_empty()).collect();
    let mut dir_names: BTreeMap<PathBuf, String> = BTreeMap::new();
    let mut folders = BTreeMap::new();
    for dir in dirs {
        let Some(name) = dir.file_name().and_then(|n| n.to_str()) else { continue };
        // ponytail: folders always match in segment mode; per-rule mode needs a rule per folder
        let Some(new_name) = renamed(name, cfg, Mode::Segment) else { continue };
        if keep(dir) {
            continue;
        }
        let under: Vec<_> = p.files.iter().filter(|(f, _)| f.starts_with(dir)).collect();
        if !under.iter().all(|(_, r)| folder_on(r)) {
            if under.iter().any(|(_, r)| folder_on(r)) {
                let msg = format!("folder \"{}\" contains files outside the configured globs; not renamed", dir.display());
                findings.push(finding(dir, Severity::Warning, "folder-scope", msg));
            }
            continue;
        }
        let new = moved(dir.parent().unwrap_or(Path::new("")), &dir_names).join(&new_name);
        if p.root.join(&new).exists() {
            let msg = format!("cannot rename to \"{}\": it already exists", new.display());
            findings.push(finding(dir, Severity::Error, "target-exists", msg));
            continue;
        }
        dir_names.insert(dir.to_path_buf(), new_name);
        folders.insert(dir.to_path_buf(), new);
    }

    let mut files = BTreeMap::new();
    let mut taken = std::collections::HashSet::new();
    for (rel, rule) in &p.files {
        let Some(r) = rule else { continue };
        let rule = &cfg.rules[*r];
        let name = rel.file_name().and_then(|n| n.to_str()).unwrap_or_default();
        let new_name = (rule.kinds.contains(&Kind::File) && !keep(rel))
            .then(|| renamed(name, cfg, rule.mode))
            .flatten()
            .unwrap_or_else(|| name.to_string());
        let new = moved(rel.parent().unwrap_or(Path::new("")), &dir_names).join(&new_name);
        if &new == rel {
            continue;
        }
        if (new_name != name && p.root.join(&new).exists()) || !taken.insert(new.clone()) {
            let msg = format!("cannot rename to \"{}\": it already exists", new.display());
            findings.push(finding(rel, Severity::Error, "target-exists", msg));
            continue;
        }
        files.insert(rel.clone(), new);
    }
    (files, folders, findings)
}

/// Rewrites a relative import specifier (`./x`, `../x`) to follow renames.
pub fn rewrite_specifier(
    from_file: &Path,
    spec: &str,
    files: &BTreeMap<PathBuf, PathBuf>,
    folders: &BTreeMap<PathBuf, PathBuf>,
) -> Option<String> {
    if !(spec.starts_with("./") || spec.starts_with("../")) {
        return None;
    }
    let mut cur = from_file.parent().unwrap_or(Path::new("")).to_path_buf();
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
                let exact = folders.get(&cur).or_else(|| files.get(&cur)).and_then(|n| n.file_name()).map(|n| n.to_string_lossy().into_owned());
                let by_stem = || {
                    let want = Path::new(c);
                    files
                        .iter()
                        .find(|(old, _)| old.parent() == cur.parent() && old.file_stem() == want.file_stem())
                        .and_then(|(_, new)| new.file_stem())
                        .map(|stem| match want.extension() {
                            Some(ext) => format!("{}.{}", stem.to_string_lossy(), ext.to_string_lossy()),
                            None => stem.to_string_lossy().into_owned(),
                        })
                };
                let new = exact.or_else(|| if i + 1 == parts.len() { by_stem() } else { None });
                match new {
                    Some(n) if n != c => {
                        changed = true;
                        out.push(n);
                    }
                    _ => out.push(c.to_string()),
                }
            }
        }
    }
    changed.then(|| out.join("/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn proj(paths: &[&str], keep: &str) -> (tempfile::TempDir, Project, Config) {
        let d = tempfile::tempdir().unwrap();
        for f in paths {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, "x").unwrap();
        }
        let cfg = format!("keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"file\", \"folder\"]\n");
        let c = Config::parse(&cfg).unwrap();
        let p = crate::scan::project(d.path(), &c);
        (d, p, c)
    }
    fn map(xs: &[(&str, &str)]) -> BTreeMap<PathBuf, PathBuf> {
        xs.iter().map(|(a, b)| (PathBuf::from(a), PathBuf::from(b))).collect()
    }

    #[test]
    fn renames_files_and_folders() {
        let (_d, p, c) = proj(&["src/bla/bla.ts", "src/bla/index.ts", "src/main.ts"], "[]");
        let (files, folders, findings) = plan_renames(&p, &c);
        assert_eq!(files, map(&[("src/bla/bla.ts", "src/hello/hello.ts"), ("src/bla/index.ts", "src/hello/index.ts")]));
        assert_eq!(folders, map(&[("src/bla", "src/hello")]));
        assert!(findings.is_empty());
    }
    #[test]
    fn folder_with_out_of_scope_file_is_flagged() {
        let (_d, p, c) = proj(&["src/bla/bla.ts", "src/bla/notes.md"], "[]");
        let (files, folders, findings) = plan_renames(&p, &c);
        assert_eq!(files, map(&[("src/bla/bla.ts", "src/bla/hello.ts")]));
        assert!(folders.is_empty());
        assert_eq!(findings[0].code, "folder-scope");
    }
    #[test]
    fn target_exists_is_error() {
        let (_d, p, c) = proj(&["src/bla.ts", "src/hello.ts"], "[]");
        let (files, _, findings) = plan_renames(&p, &c);
        assert!(files.is_empty());
        assert_eq!((findings[0].code, findings[0].severity), ("target-exists", Severity::Error));
    }
    #[test]
    fn keep_path_not_renamed() {
        let (_d, p, c) = proj(&["src/bla.ts"], r#"["src/bla.ts"]"#);
        let (files, _, findings) = plan_renames(&p, &c);
        assert!(files.is_empty() && findings.is_empty());
    }
    #[test]
    fn specifiers() {
        let f = map(&[("src/bla/bla.ts", "src/hello/hello.ts"), ("src/bla/index.ts", "src/hello/index.ts")]);
        let d = map(&[("src/bla", "src/hello")]);
        let m = Path::new("src/main.ts");
        assert_eq!(rewrite_specifier(m, "./bla/bla", &f, &d).as_deref(), Some("./hello/hello"));
        assert_eq!(rewrite_specifier(m, "./bla/bla.js", &f, &d).as_deref(), Some("./hello/hello.js"));
        assert_eq!(rewrite_specifier(m, "./bla", &f, &d).as_deref(), Some("./hello"));
        assert_eq!(rewrite_specifier(Path::new("src/bla/x.ts"), "../main", &f, &d), None);
        assert_eq!(rewrite_specifier(m, "bla-lib", &f, &d), None);
    }
}
