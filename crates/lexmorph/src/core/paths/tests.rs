//! Tests for file and folder renames and import rewriting.

use super::*;

fn proj(paths: &[&str], keep: &str) -> (tempfile::TempDir, Project, Config) {
    let d = tempfile::tempdir().unwrap();
    for f in paths {
        let p = d.path().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, "x").unwrap();
    }
    let cfg = format!(
        "keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"file\", \"folder\"]\n"
    );
    let c = Config::parse(&cfg).unwrap();
    let p = crate::core::scan::project(d.path(), &c);
    (d, p, c)
}
fn map(xs: &[(&str, &str)]) -> BTreeMap<PathBuf, PathBuf> {
    xs.iter()
        .map(|(a, b)| (PathBuf::from(a), PathBuf::from(b)))
        .collect()
}

#[test]
fn renames_files_and_folders() {
    let (_d, p, c) = proj(&["src/bla/bla.ts", "src/bla/index.ts", "src/main.ts"], "[]");
    let (files, folders, findings) = plan_renames(&p, &c);
    assert_eq!(
        files,
        map(&[
            ("src/bla/bla.ts", "src/hello/hello.ts"),
            ("src/bla/index.ts", "src/hello/index.ts")
        ])
    );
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
    assert_eq!(
        (findings[0].code.as_str(), findings[0].severity),
        ("target-exists", Severity::Error)
    );
}
#[test]
fn keep_path_not_renamed() {
    let (_d, p, c) = proj(&["src/bla.ts"], r#"["src/bla.ts"]"#);
    let (files, _, findings) = plan_renames(&p, &c);
    assert!(files.is_empty() && findings.is_empty());
}
#[test]
fn specifiers() {
    let f = map(&[
        ("src/bla/bla.ts", "src/hello/hello.ts"),
        ("src/bla/index.ts", "src/hello/index.ts"),
    ]);
    let d = map(&[("src/bla", "src/hello")]);
    let m = Path::new("src/main.ts");
    assert_eq!(
        rewrite_specifier(m, "./bla/bla", &f, &d).as_deref(),
        Some("./hello/hello")
    );
    assert_eq!(
        rewrite_specifier(m, "./bla/bla.js", &f, &d).as_deref(),
        Some("./hello/hello.js")
    );
    assert_eq!(
        rewrite_specifier(m, "./bla", &f, &d).as_deref(),
        Some("./hello")
    );
    assert_eq!(
        rewrite_specifier(Path::new("src/bla/x.ts"), "../main", &f, &d),
        None
    );
    assert_eq!(rewrite_specifier(m, "bla-lib", &f, &d), None);
    let f = map(&[("src/bla.service.ts", "src/hello.service.ts")]);
    assert_eq!(
        rewrite_specifier(m, "./bla.service", &f, &d).as_deref(),
        Some("./hello.service")
    );
    assert_eq!(
        rewrite_specifier(m, "./bla.service.js", &f, &d).as_deref(),
        Some("./hello.service.js")
    );
}
#[test]
fn folder_with_ignored_file_is_flagged() {
    let (d, _, c) = proj(&["src/bla/bla.ts", "src/bla/secret.ts"], "[]");
    std::fs::write(d.path().join(".gitignore"), "secret.ts\n").unwrap();
    let p = crate::core::scan::project(d.path(), &c);
    let (_, folders, findings) = plan_renames(&p, &c);
    assert!(folders.is_empty());
    assert_eq!(findings[0].code, "folder-scope");
}
#[cfg(unix)]
#[test]
fn non_utf8_file_name_is_left_alone() {
    use std::os::unix::ffi::OsStrExt;
    let (d, _, c) = proj(&[], "[]");
    std::fs::create_dir_all(d.path().join("src")).unwrap();
    std::fs::write(
        d.path()
            .join("src")
            .join(std::ffi::OsStr::from_bytes(b"caf\xe9.ts")),
        "x",
    )
    .unwrap();
    let p = crate::core::scan::project(d.path(), &c);
    let (files, _, findings) = plan_renames(&p, &c);
    assert!(
        files.is_empty() && findings.is_empty(),
        "{files:?} {findings:?}"
    );
}
