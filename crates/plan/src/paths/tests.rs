//! Tests for file and folder renames and import rewriting.

use super::*;
use crate::finding::Severity;

fn project_with(paths: &[&str], keep: &str) -> (tempfile::TempDir, Project, Config) {
    let dir = tempfile::tempdir().unwrap();
    for file in paths {
        let file_path = dir.path().join(file);
        std::fs::create_dir_all(file_path.parent().unwrap()).unwrap();
        std::fs::write(file_path, "x").unwrap();
    }
    let config_text = format!(
        "keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"file\", \"folder\"]\n"
    );
    let config = Config::parse(&config_text).unwrap();
    let project = scan::project(dir.path(), &config);
    (dir, project, config)
}
fn map(pairs: &[(&str, &str)]) -> BTreeMap<PathBuf, PathBuf> {
    pairs
        .iter()
        .map(|(old, new)| (PathBuf::from(old), PathBuf::from(new)))
        .collect()
}

#[test]
fn renames_files_and_folders() {
    let (_dir, project, config) =
        project_with(&["src/bla/bla.ts", "src/bla/index.ts", "src/main.ts"], "[]");
    let (files, folders, findings) = plan_renames(&project, &config);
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
    let (_dir, project, config) = project_with(&["src/bla/bla.ts", "src/bla/notes.md"], "[]");
    let (files, folders, findings) = plan_renames(&project, &config);
    assert_eq!(files, map(&[("src/bla/bla.ts", "src/bla/hello.ts")]));
    assert!(folders.is_empty());
    assert_eq!(findings[0].code, "folder-scope");
}
#[test]
fn target_exists_is_error() {
    let (_dir, project, config) = project_with(&["src/bla.ts", "src/hello.ts"], "[]");
    let (files, _, findings) = plan_renames(&project, &config);
    assert!(files.is_empty());
    assert_eq!(
        (findings[0].code.as_str(), findings[0].severity),
        ("target-exists", Severity::Error)
    );
}
#[test]
fn keep_path_not_renamed() {
    let (_dir, project, config) = project_with(&["src/bla.ts"], r#"["src/bla.ts"]"#);
    let (files, _, findings) = plan_renames(&project, &config);
    assert!(files.is_empty() && findings.is_empty());
}
#[test]
fn specifiers() {
    let folder = map(&[
        ("src/bla/bla.ts", "src/hello/hello.ts"),
        ("src/bla/index.ts", "src/hello/index.ts"),
    ]);
    let dotted = map(&[("src/bla.service.ts", "src/hello.service.ts")]);
    let folders = map(&[("src/bla", "src/hello")]);
    let cases = [
        (&folder, "src/main.ts", "./bla/bla", Some("./hello/hello")),
        (
            &folder,
            "src/main.ts",
            "./bla/bla.js",
            Some("./hello/hello.js"),
        ),
        (&folder, "src/main.ts", "./bla", Some("./hello")),
        (&folder, "src/bla/x.ts", "../main", None),
        (&folder, "src/main.ts", "bla-lib", None),
        (
            &dotted,
            "src/main.ts",
            "./bla.service",
            Some("./hello.service"),
        ),
        (
            &dotted,
            "src/main.ts",
            "./bla.service.js",
            Some("./hello.service.js"),
        ),
        (&dotted, "src/main.ts", "./bla.service.css", None),
        (
            &folder,
            "src/main.ts",
            "./bla/bla.ts?raw",
            Some("./hello/hello.ts?raw"),
        ),
        (
            &folder,
            "src/main.md",
            "./bla/bla.ts#L1",
            Some("./hello/hello.ts#L1"),
        ),
    ];
    for (files, from, specifier, expected) in cases {
        let rewritten = rewrite_specifier(Path::new(from), specifier, files, &folders);
        assert_eq!(rewritten.as_deref(), expected, "{specifier} from {from}");
    }
}
#[test]
fn folder_with_ignored_file_is_flagged() {
    let (dir, _, config) = project_with(&["src/bla/bla.ts", "src/bla/secret.ts"], "[]");
    std::fs::write(dir.path().join(".gitignore"), "secret.ts\n").unwrap();
    let project = scan::project(dir.path(), &config);
    let (_, folders, findings) = plan_renames(&project, &config);
    assert!(folders.is_empty());
    assert_eq!(findings[0].code, "folder-scope");
}
#[cfg(unix)]
#[test]
fn non_utf8_file_name_is_left_alone() {
    use std::os::unix::ffi::OsStrExt;
    let (dir, _, config) = project_with(&[], "[]");
    std::fs::create_dir_all(dir.path().join("src")).unwrap();
    std::fs::write(
        dir.path()
            .join("src")
            .join(std::ffi::OsStr::from_bytes(b"caf\xe9.ts")),
        "x",
    )
    .unwrap();
    let project = scan::project(dir.path(), &config);
    let (files, _, findings) = plan_renames(&project, &config);
    assert!(
        files.is_empty() && findings.is_empty(),
        "{files:?} {findings:?}"
    );
}
