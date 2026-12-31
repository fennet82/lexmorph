//! End-to-end tests of configs that extend others, `init`, `config`, and what reports say.
mod common;

use common::*;
use std::fs;

/// The dictionary most tests here use.
const WORDS: &str = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n";

#[test]
fn extended_configs_apply_and_are_never_renamed() {
    let config = "extends = [\"shared/words.toml\"]\n[files.\"**/*\"]\nkinds = [\"variable\", \"string\", \"field\"]\nverify = \"exit 0\"\n";
    let dir = project(
        "x",
        "y",
        "[]",
        &[
            ("lexmorph.toml", config),
            ("shared/words.toml", WORDS),
            ("a.ts", "const bla = 1;\n"),
        ],
    );
    let steps = [
        (
            ["run", "."],
            "dry run: 1 edit in 1 file; apply with --write\n--write then runs: exit 0 (lexmorph.toml)",
        ),
        (["run", "--write"], "wrote 1 edit in 1 file\nverify ok"),
    ];
    for (args, expected) in steps {
        let (code, out) = lexmorph(dir.path(), &args);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(expected), "missing {expected}:\n{out}");
    }
    let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
    assert_eq!(read("a.ts"), "const hello = 1;\n");
    assert_eq!(read("shared/words.toml"), WORDS);
}

#[test]
fn a_config_that_covers_nothing_fails() {
    let rule = "[files.\"source/**\"]\nkinds = [\"variable\"]\n";
    for config in [WORDS.to_owned(), format!("{WORDS}{rule}")] {
        let files = [("lexmorph.toml", config.as_str()), ("a.ts", "let bla;\n")];
        let dir = project("x", "y", "[]", &files);
        let (code, out) = lexmorph(dir.path(), &["lint"]);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("no-files"), "{out}");
    }
}

#[test]
fn a_rule_that_never_applies_is_reported() {
    let config = format!(
        "{WORDS}[files.\"**/*\"]\nkinds = []\n[files.\"*.ts\"]\nkinds = []\n[files.\"*.vue\"]\nkinds = []\n"
    );
    let files = [("lexmorph.toml", config.as_str()), ("a.ts", "let bla;\n")];
    let (code, out) = lexmorph(project("x", "y", "[]", &files).path(), &["lint"]);
    assert_eq!(code, 0, "{out}");
    let shadowed = "files.\"*.ts\" never applies: files.\"**/*\" matches the same files first";
    assert!(out.contains(shadowed), "{out}");
    assert!(out.contains("files.\"*.vue\" matches no file"), "{out}");
    assert!(
        out.contains("⚠ 2 problems (0 errors, 2 warnings), 1 file checked"),
        "{out}"
    );
}

#[test]
fn a_refused_or_failed_write_says_what_is_on_disk() {
    let clash = [("a.ts", "const hello = 1; const bla = 2;\n")];
    let (_, out) = lexmorph(
        project("bla", "hello", r#"["variable"]"#, &clash).path(),
        &["run", "--write"],
    );
    assert!(out.contains("nothing written"), "{out}");
    let config = format!("{WORDS}[files.\"*.ts\"]\nkinds = [\"variable\"]\nverify = \"exit 3\"\n");
    let files = [("lexmorph.toml", config.as_str()), ("a.ts", "let bla;\n")];
    let (code, out) = lexmorph(project("x", "y", "[]", &files).path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("undo it with `lexmorph run --write --reverse`"),
        "{out}"
    );
}

#[test]
fn init_writes_a_config_that_runs() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("a.ts"), "const userId = 1;\n").unwrap();
    let init = ["init", "--from", "user id", "--to", "account key"];
    let (code, out) = lexmorph(dir.path(), &init);
    assert_eq!(code, 0, "{out}");
    let config = fs::read_to_string(dir.path().join("lexmorph.toml")).unwrap();
    assert!(
        config.contains("tsx") && !config.contains("scss"),
        "{config}"
    );
    let (code, out) = lexmorph(dir.path(), &["run"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("+const accountKey") && !out.contains("unused-rule"),
        "{out}"
    );
}

#[test]
fn init_is_suggested_without_a_config_and_never_replaces_one() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out) = lexmorph(dir.path(), &["run"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("lexmorph init --from"), "{out}");
    let path = dir.path().join("lexmorph.toml");
    fs::write(&path, WORDS).unwrap();
    assert_eq!(
        lexmorph(dir.path(), &["init", "--from", "a", "--to", "b"]).0,
        2
    );
    assert_eq!(fs::read_to_string(path).unwrap(), WORDS);
}

#[test]
fn init_rejects_a_bad_word_and_writes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let (code, out) = lexmorph(dir.path(), &["init", "--from", "a\"b", "--to", "c"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("alphanumeric"), "{out}");
    assert!(!dir.path().join("lexmorph.toml").exists());
}

#[test]
fn config_prints_a_config_that_reads_back_the_same() {
    let config =
        "extends = [\"base.toml\"]\nkeep = [\"blaKeep\"]\n[files.\"*.ts\"]\nverify = \"exit 0\"\n";
    let base = format!(
        "{WORDS}[files.\"*.ts\"]\nkinds = [\"variable\"]\nmatch = \"substring\"\n[files.\"**/*\"]\nkinds = []\n"
    );
    let dir = project(
        "x",
        "y",
        "[]",
        &[("lexmorph.toml", config), ("base.toml", &base)],
    );
    let (code, merged) = lexmorph(dir.path(), &["config"]);
    assert_eq!(code, 0, "{merged}");
    assert!(
        merged.contains("# from lexmorph.toml, base.toml"),
        "{merged}"
    );
    fs::write(dir.path().join("lexmorph.toml"), &merged).unwrap();
    let (code, again) = lexmorph(dir.path(), &["config"]);
    assert_eq!(code, 0, "{again}");
    let body = |text: &str| -> Vec<String> {
        text.lines()
            .filter(|line| !line.starts_with('#') && !line.starts_with("exclude"))
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(body(&again)[..12], body(&merged)[..12]);
}

#[test]
fn config_explains_a_file() {
    let config = format!(
        "exclude = [\"old/\"]\n{WORDS}[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n[files.\"**/*\"]\nkinds = []\n"
    );
    let files = [
        ("lexmorph.toml", config.as_str()),
        ("src/a.ts", ""),
        ("ignored.ts", ""),
        (".gitignore", "ignored.ts"),
    ];
    let dir = project("x", "y", "[]", &files);
    let absolute = dir.path().join("src/a.ts");
    let (_, out) = lexmorph(dir.path(), &["config", absolute.to_str().unwrap()]);
    assert!(
        out.starts_with("src/a.ts\n") && !out.contains("skipped"),
        "{out}"
    );
    let cases = [
        ("./src/a.ts", "files.\"**/*.ts\" (lexmorph.toml)"),
        ("src/a.ts", "language  typescript"),
        ("src/a.ts", "shadowed  files.\"**/*\""),
        ("old/a.ts", "skipped   exclude \"old/\""),
        ("lexmorph.toml", "skipped   a config file"),
        ("src/../src/a.ts", "files.\"**/*.ts\" (lexmorph.toml)"),
        ("nope.ts", "not found"),
        ("ignored.ts", "skipped   ignored by git"),
        ("../x.ts", "skipped   outside the project"),
    ];
    for (file, expected) in cases {
        let (code, out) = lexmorph(dir.path(), &["config", file]);
        assert_eq!(code, 0, "{out}");
        assert!(out.contains(expected), "{file}: {out}");
    }
    let (_, out) = lexmorph(dir.path(), &["config", "src/a.ts", "--format", "json"]);
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(json["rule"]["kinds"][0], "variable");
}

#[test]
fn an_init_config_can_be_undone_and_explains_its_rules() {
    let docs = "# Bla\n\n```ts\nconst blaId = 1;\n```\n";
    let config = init_and_undo(&[("a.ts", "export const blaId = 1;\n"), ("R.md", docs)]);
    assert!(!config.contains("outside the repository"), "{config}");
    let config = init_and_undo(&[("a.sql", "select bla;\n")]);
    assert!(config.contains("outside the repository"), "{config}");
}
