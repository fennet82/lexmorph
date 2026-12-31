//! Helpers shared by the integration test files.
#![allow(
    dead_code,
    reason = "each test binary uses a different subset of these helpers"
)]
#![expect(
    clippy::unwrap_used,
    reason = "a failed fixture step should abort the test"
)]
use assert_cmd::cargo_bin_cmd;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

pub(crate) fn fixture(language: &str, side: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(language)
        .join(side)
}

pub(crate) fn copy_dir(from: &Path, to: &Path) {
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let dest = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            fs::create_dir_all(&dest).unwrap();
            copy_dir(&entry.path(), &dest);
        } else {
            fs::copy(entry.path(), dest).unwrap();
        }
    }
}

pub(crate) fn copy_fixture(language: &str, side: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    copy_dir(&fixture(language, side), dir.path());
    dir
}

/// A project of `files` under one rule of `kinds`, renaming `from` to `to`.
pub(crate) fn project(
    from: &str,
    to: &str,
    kinds: &str,
    files: &[(&str, &str)],
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let config =
        format!("[[words]]\nfrom = \"{from}\"\nto = \"{to}\"\n[files.\"**/*\"]\nkinds = {kinds}\n");
    fs::write(dir.path().join("lexmorph.toml"), config).unwrap();
    for (file, text) in files {
        let path = dir.path().join(file);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    dir
}

pub(crate) fn lexmorph(dir: &Path, args: &[&str]) -> (i32, String) {
    let output = cargo_bin_cmd!("lexmorph")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    (output.status.code().unwrap_or(-1), out)
}

pub(crate) fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                out.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read_to_string(&path).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

pub(crate) fn assert_tree_eq(left: &Path, right: &Path) {
    assert_eq!(tree(left), tree(right));
}

/// forward == expected, reverse restores input, lint on expected exits 0 with every warning code listed.
pub(crate) fn fixture_round_trip(language: &str, warnings: &[&str]) {
    let dir = copy_fixture(language, "input");
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(dir.path(), &fixture(language, "expected"));
    let (code, out) = lexmorph(dir.path(), &["run", "--write", "--reverse"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(dir.path(), &fixture(language, "input"));
    let (code, out) = lexmorph(copy_fixture(language, "expected").path(), &["lint"]);
    assert_eq!(code, 0, "{out}");
    for warning in warnings {
        assert!(out.contains(warning), "missing {warning} in:\n{out}");
    }
}

/// Creates a config for `files`, renames and undoes; returns the config.
pub(crate) fn init_and_undo(files: &[(&str, &str)]) -> String {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in files {
        fs::write(dir.path().join(file), text).unwrap();
    }
    let steps: [&[&str]; 3] = [
        &["init", "--from", "bla", "--to", "hello"],
        &["run", "--write"],
        &["run", "--write", "--reverse"],
    ];
    for args in steps {
        let (code, out) = lexmorph(dir.path(), args);
        assert_eq!(code, 0, "{out}");
    }
    let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
    for (file, text) in files {
        assert_eq!(read(file), *text);
    }
    read("lexmorph.toml")
}
