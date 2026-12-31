//! Lists the project files to scan, honoring `.gitignore` and the configured excludes.

use config::Config;
use std::path::{Path, PathBuf};

/// In-scope files under `root`, sorted, each with the index of the first rule matching it.
#[expect(
    clippy::filetype_is_file,
    reason = "symlinks are skipped on purpose: renaming through one escapes the project"
)]
pub fn walk(root: &Path, config: &Config) -> Vec<(PathBuf, Option<usize>)> {
    // renaming a config's own words would undo the config
    let configs: Vec<PathBuf> = config
        .sources
        .iter()
        .filter_map(|path| path.canonicalize().ok())
        .collect();
    let mut out: Vec<_> = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .filter_entry({
            let (root, exclude) = (root.to_path_buf(), config.exclude.clone());
            move |entry| {
                let relative_path = entry
                    .path()
                    .strip_prefix(&root)
                    .unwrap_or_else(|_| entry.path());
                relative_path.as_os_str().is_empty() || !exclude.is_match(relative_path)
            }
        })
        .build()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_some_and(|kind| kind.is_file()))
        .filter(|entry| {
            configs.is_empty()
                || !entry
                    .path()
                    .canonicalize()
                    .is_ok_and(|path| configs.contains(&path))
        })
        .filter_map(|entry| entry.path().strip_prefix(root).ok().map(Path::to_path_buf))
        .map(|relative_path| {
            let rule = config.rule_for(&relative_path);
            (relative_path, rule)
        })
        .collect();
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use crate::project;
    use config::Config;
    use std::fs;
    use std::path::PathBuf;

    const CFG: &str = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = []\n";

    #[test]
    fn walk_skips_every_config_file() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(
            dir.path().join("lexmorph.toml"),
            "extends = [\"base.toml\"]\n",
        )
        .unwrap();
        fs::write(dir.path().join("base.toml"), CFG).unwrap();
        fs::write(dir.path().join("a.ts"), "const bla = 1;").unwrap();
        let config = Config::load(&dir.path().join("lexmorph.toml")).unwrap();
        assert_eq!(
            project(dir.path(), &config).files,
            vec![(PathBuf::from("a.ts"), Some(0))]
        );
    }
    #[test]
    fn hidden_dirs_scanned_but_not_git() {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir_all(dir.path().join(".github/workflows")).unwrap();
        fs::create_dir_all(dir.path().join(".git")).unwrap();
        fs::write(dir.path().join(".github/workflows/ci.yml"), "name: bla\n").unwrap();
        fs::write(dir.path().join(".git/config.yml"), "name: bla\n").unwrap();
        let files: Vec<_> = project(dir.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|file| file.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from(".github/workflows/ci.yml")]);
    }
    #[test]
    fn builtin_excludes_win_over_globs() {
        let dir = tempfile::tempdir().unwrap();
        for file in [
            "package-lock.json",
            "node_modules/x/a.ts",
            "dist/app.min.js",
            "migrations/1.sql",
            "a.ts",
        ] {
            let path = dir.path().join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "bla").unwrap();
        }
        let config = format!("exclude = [\"migrations/**\"]\n{CFG}");
        let files: Vec<_> = project(dir.path(), &Config::parse(&config).unwrap())
            .files
            .into_iter()
            .map(|file| file.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from("a.ts")]);
    }
    #[test]
    fn gitignore_respected_without_git() {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(".gitignore"), "node_modules\n").unwrap();
        fs::create_dir_all(dir.path().join("node_modules/x")).unwrap();
        fs::write(dir.path().join("node_modules/x/bla.ts"), "const bla = 1;").unwrap();
        fs::write(dir.path().join("a.ts"), "const bla = 1;").unwrap();
        let files: Vec<_> = project(dir.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|file| file.0)
            .collect();
        assert_eq!(
            files,
            vec![PathBuf::from(".gitignore"), PathBuf::from("a.ts")]
        );
    }
}
