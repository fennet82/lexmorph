//! Lists the project files to scan, honoring `.gitignore` and the configured excludes.

use crate::config::Config;
use std::path::{Path, PathBuf};

/// In-scope files under `root`, sorted, each with the index of the first rule matching it.
#[expect(
    clippy::filetype_is_file,
    reason = "symlinks are skipped on purpose: renaming through one escapes the project"
)]
pub fn walk(root: &Path, cfg: &Config) -> Vec<(PathBuf, Option<usize>)> {
    let skip = cfg.path.as_ref().and_then(|p| p.canonicalize().ok());
    let mut out: Vec<_> = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .filter_entry({
            let (root, exclude) = (root.to_path_buf(), cfg.exclude.clone());
            move |e| {
                let rel = e.path().strip_prefix(&root).unwrap_or_else(|_| e.path());
                e.file_name() != ".git" && (rel.as_os_str().is_empty() || !exclude.is_match(rel))
            }
        })
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter(|e| skip.is_none() || e.path().canonicalize().ok() != skip)
        .filter_map(|e| e.path().strip_prefix(root).ok().map(Path::to_path_buf))
        .map(|rel| {
            let rule = cfg.rule_for(&rel);
            (rel, rule)
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use crate::config::Config;
    use crate::core::scan::project;
    use std::fs;
    use std::path::PathBuf;

    const CFG: &str = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = []\n";

    #[test]
    fn walk_skips_config_file() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("lexmorph.toml"), CFG).unwrap();
        fs::write(d.path().join("a.ts"), "const bla = 1;").unwrap();
        let c = Config::load(&d.path().join("lexmorph.toml")).unwrap();
        assert_eq!(
            project(d.path(), &c).files,
            vec![(PathBuf::from("a.ts"), Some(0))]
        );
    }
    #[test]
    fn hidden_dirs_scanned_but_not_git() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join(".github/workflows")).unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        fs::write(d.path().join(".github/workflows/ci.yml"), "name: bla\n").unwrap();
        fs::write(d.path().join(".git/config.yml"), "name: bla\n").unwrap();
        let files: Vec<_> = project(d.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from(".github/workflows/ci.yml")]);
    }
    #[test]
    fn builtin_excludes_win_over_globs() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "package-lock.json",
            "node_modules/x/a.ts",
            "dist/app.min.js",
            "migrations/1.sql",
            "a.ts",
        ] {
            let p = d.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "bla").unwrap();
        }
        let cfg = format!("exclude = [\"migrations/**\"]\n{CFG}");
        let files: Vec<_> = project(d.path(), &Config::parse(&cfg).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from("a.ts")]);
    }
    #[test]
    fn gitignore_respected_without_git() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(".gitignore"), "node_modules\n").unwrap();
        fs::create_dir_all(d.path().join("node_modules/x")).unwrap();
        fs::write(d.path().join("node_modules/x/bla.ts"), "const bla = 1;").unwrap();
        fs::write(d.path().join("a.ts"), "const bla = 1;").unwrap();
        let files: Vec<_> = project(d.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(
            files,
            vec![PathBuf::from(".gitignore"), PathBuf::from("a.ts")]
        );
    }
}
