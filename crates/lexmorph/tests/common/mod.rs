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

pub(crate) fn fixture(lang: &str, side: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures")
        .join(lang)
        .join(side)
}

pub(crate) fn copy_dir(from: &Path, to: &Path) {
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let dest = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            fs::create_dir_all(&dest).unwrap();
            copy_dir(&e.path(), &dest);
        } else {
            fs::copy(e.path(), dest).unwrap();
        }
    }
}

pub(crate) fn copy_fixture(lang: &str, side: &str) -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    copy_dir(&fixture(lang, side), d.path());
    d
}

pub(crate) fn lexmorph(dir: &Path, args: &[&str]) -> (i32, String) {
    let o = cargo_bin_cmd!("lexmorph")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let out = String::from_utf8_lossy(&o.stdout).into_owned() + &String::from_utf8_lossy(&o.stderr);
    (o.status.code().unwrap_or(-1), out)
}

pub(crate) fn tree(root: &Path) -> BTreeMap<PathBuf, String> {
    fn walk(root: &Path, dir: &Path, out: &mut BTreeMap<PathBuf, String>) {
        for e in fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                walk(root, &p, out);
            } else {
                out.insert(
                    p.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read_to_string(&p).unwrap(),
                );
            }
        }
    }
    let mut out = BTreeMap::new();
    walk(root, root, &mut out);
    out
}

pub(crate) fn assert_tree_eq(a: &Path, b: &Path) {
    assert_eq!(tree(a), tree(b));
}

/// forward == expected, reverse restores input, lint on expected exits 0 with every warning code listed.
pub(crate) fn fixture_round_trip(lang: &str, warnings: &[&str]) {
    let d = copy_fixture(lang, "input");
    let (code, out) = lexmorph(d.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(d.path(), &fixture(lang, "expected"));
    let (code, out) = lexmorph(d.path(), &["run", "--write", "--reverse"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(d.path(), &fixture(lang, "input"));
    let (code, out) = lexmorph(copy_fixture(lang, "expected").path(), &["lint"]);
    assert_eq!(code, 0, "{out}");
    for w in warnings {
        assert!(out.contains(w), "missing {w} in:\n{out}");
    }
}
