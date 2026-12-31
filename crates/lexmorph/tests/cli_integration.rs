//! End-to-end tests of the `lexmorph` binary: exit codes, streams, env vars, fixtures.
mod common;

use assert_cmd::cargo_bin_cmd;
use common::*;
use predicates::prelude::*;
use std::fs;
use std::path::Path;

#[test]
fn ts_dry_run_changes_nothing() {
    let dir = copy_fixture("ts", "input");
    let (code, out) = lexmorph(dir.path(), &["run"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("src/bla/bla.ts → src/hello/hello.ts") && out.contains("+export const hello"),
        "{out}"
    );
    assert_tree_eq(dir.path(), &fixture("ts", "input"));
}

#[test]
fn ts_forward_then_reverse_round_trips() {
    let dir = copy_fixture("ts", "input");
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(dir.path(), &fixture("ts", "expected"));
    let (code, out) = lexmorph(dir.path(), &["run", "--write", "--reverse"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(dir.path(), &fixture("ts", "input"));
}

#[test]
fn ts_lint() {
    let (code, out) = lexmorph(copy_fixture("ts", "input").path(), &["lint"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("rename"), "{out}");
    let (code, out) = lexmorph(copy_fixture("ts", "expected").path(), &["lint"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("external") && out.contains("possible"),
        "{out}"
    );
    let dir = copy_fixture("ts", "input");
    assert_eq!(lexmorph(dir.path(), &["lint", "--fix"]).0, 0);
    assert_tree_eq(dir.path(), &fixture("ts", "expected"));
}

#[test]
fn collision_blocks_write() {
    let dir = copy_fixture("ts", "input");
    fs::write(dir.path().join("src/extra.ts"), "export const hello = 1;\n").unwrap();
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("collision"), "{out}");
    assert!(dir.path().join("src/bla/bla.ts").exists());
}

#[test]
fn allowed_swap_renames_both_ways_with_a_warning() {
    let dir = tempfile::tempdir().unwrap();
    let config = "allow_chains = true\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[[words]]\nfrom = \"hello\"\nto = \"bla\"\n[files.\"**/*.ts\"]\nkinds = [\"variable\", \"file\"]\n";
    fs::write(dir.path().join("lexmorph.toml"), config).unwrap();
    fs::write(dir.path().join("bla.ts"), "export const bla = 1;\n").unwrap();
    fs::write(dir.path().join("hello.ts"), "export const hello = 2;\n").unwrap();
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("bla → hello → bla") && out.contains("chain"),
        "{out}"
    );
    let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
    assert_eq!(read("hello.ts"), "export const hello = 1;\n");
    assert_eq!(read("bla.ts"), "export const bla = 2;\n");
}

#[test]
fn allowed_folder_swap_moves_both_folders() {
    let dir = tempfile::tempdir().unwrap();
    let config_text = "allow_chains = true\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[[words]]\nfrom = \"hello\"\nto = \"bla\"\n[files.\"**/*.ts\"]\nkinds = [\"folder\"]\n";
    fs::write(dir.path().join("lexmorph.toml"), config_text).unwrap();
    for (folder, body) in [("bla", "1"), ("hello", "2")] {
        fs::create_dir_all(dir.path().join(folder)).unwrap();
        fs::write(dir.path().join(folder).join("index.ts"), body).unwrap();
    }
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    let read = |file: &str| fs::read_to_string(dir.path().join(file)).unwrap();
    assert_eq!(read("hello/index.ts"), "1");
    assert_eq!(read("bla/index.ts"), "2");
}

#[test]
fn json_format() {
    let (_, out) = lexmorph(
        copy_fixture("ts", "input").path(),
        &["run", "--format", "json"],
    );
    let json: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(json["findings"].is_array() && json["files"].is_object());
}

#[test]
fn json_with_verify_stays_valid_json() {
    let dir = copy_fixture("ts", "input");
    let config = dir.path().join("lexmorph.toml");
    let config_text = fs::read_to_string(&config).unwrap() + "verify = \"echo noise\"\n";
    fs::write(&config, config_text).unwrap();
    let output = cargo_bin_cmd!("lexmorph")
        .args(["run", "--write", "--format", "json"])
        .current_dir(dir.path())
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(json["verify"][0]["ok"], true);
}

#[test]
fn failing_verify_exits_1() {
    let dir = copy_fixture("ts", "input");
    let config = dir.path().join("lexmorph.toml");
    let config_text = fs::read_to_string(&config).unwrap() + "verify = \"exit 3\"\n";
    fs::write(&config, config_text).unwrap();
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("verify failed"), "{out}");
}

#[test]
fn bad_config_exits_2() {
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("lexmorph.toml"), "nope").unwrap();
    assert_eq!(lexmorph(dir.path(), &["lint"]).0, 2);
}

#[test]
fn go_fixture() {
    fixture_round_trip("go", &["import", "external"]);
}

#[test]
fn rust_fixture() {
    fixture_round_trip("rust", &["import"]);
}

#[test]
fn java_fixture() {
    fixture_round_trip("java", &["import"]);
}

#[test]
fn csharp_fixture() {
    fixture_round_trip("csharp", &["import"]);
}

#[test]
fn python_fixture() {
    fixture_round_trip("python", &["import"]);
}

#[test]
fn yaml_fixture() {
    fixture_round_trip("yaml", &[]);
}

#[test]
fn languages_lists_json() {
    let output = cargo_bin_cmd!("lexmorph")
        .args(["languages", "--format", "json"])
        .output()
        .unwrap();
    let json: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let ts = json
        .as_array()
        .unwrap()
        .iter()
        .find(|language| language["name"] == "typescript")
        .unwrap();
    assert!(
        ts["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|extension| extension == "ts")
    );
    assert!(
        ts["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|kind| kind == "function")
    );
    let vue = json
        .as_array()
        .unwrap()
        .iter()
        .find(|language| language["name"] == "vue")
        .unwrap();
    assert!(
        vue["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|kind| kind == "selector"),
        "{vue}"
    );
    let injects = vue["injects"].as_array().unwrap();
    assert!(
        injects.iter().any(|kind| kind == "typescript")
            && injects.iter().any(|kind| kind == "scss"),
        "{vue}"
    );
    let md = json
        .as_array()
        .unwrap()
        .iter()
        .find(|language| language["name"] == "markdown")
        .unwrap();
    assert!(
        md["injects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|kind| kind == "fenced code"),
        "{md}"
    );
}

#[test]
fn data_fixture() {
    fixture_round_trip("data", &[]);
}

#[test]
fn code_a_fixture() {
    fixture_round_trip("code-a", &["import"]);
}

#[test]
fn code_b_fixture() {
    fixture_round_trip("code-b", &["import"]);
}

#[test]
fn hcl_rename_is_contract() {
    let (_, out) = lexmorph(copy_fixture("code-b", "input").path(), &["run"]);
    assert!(
        out.contains("contract") && out.contains("infrastructure state"),
        "{out}"
    );
}

#[test]
fn docker_fixture() {
    fixture_round_trip("docker", &[]);
}

#[test]
fn styles_fixture() {
    fixture_round_trip("styles", &["import"]);
}

#[test]
fn contract_fixture() {
    fixture_round_trip("contract", &["import"]);
}

#[test]
fn contract_file_rename_warns() {
    let (_, out) = lexmorph(copy_fixture("contract", "input").path(), &["run"]);
    for word in ["contract", "wire", "API", "database"] {
        assert!(out.contains(word), "missing {word}:\n{out}");
    }
    assert!(out.contains("schema/bla.proto\n  0:0"), "{out}");
}

#[test]
fn fences_fixture() {
    fixture_round_trip("fences", &[]);
}

#[test]
fn markup_fixture() {
    fixture_round_trip("markup", &["external"]);
}

#[test]
fn sfc_fixture() {
    fixture_round_trip("sfc", &[]);
}

#[test]
fn skill_config_template_parses() {
    let skill = fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugin/skills/lexmorph-config/SKILL.md"),
    )
    .unwrap();
    let toml = skill
        .split("```toml\n")
        .nth(1)
        .unwrap()
        .split("```")
        .next()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    fs::write(dir.path().join("lexmorph.toml"), toml).unwrap();
    fs::write(dir.path().join("a.ts"), "const bla = 1;\n").unwrap();
    let (code, out) = lexmorph(dir.path(), &["run"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn config_error_goes_to_stderr_with_exit_2() {
    let dir = tempfile::tempdir().unwrap();
    cargo_bin_cmd!("lexmorph")
        .arg("run")
        .current_dir(dir.path())
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("lexmorph.toml"));
}

#[test]
fn json_stdout_is_only_json() {
    let dir = copy_fixture("ts", "input");
    let out = cargo_bin_cmd!("lexmorph")
        .args(["run", "--format", "json"])
        .current_dir(dir.path())
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    serde_json::from_slice::<serde_json::Value>(&out).unwrap();
}

#[test]
fn env_vars_set_config_and_format() {
    let dir = copy_fixture("ts", "input");
    fs::rename(
        dir.path().join("lexmorph.toml"),
        dir.path().join("other.toml"),
    )
    .unwrap();
    cargo_bin_cmd!("lexmorph")
        .arg("run")
        .current_dir(dir.path())
        .env("LEXMORPH_CONFIG", "other.toml")
        .env("LEXMORPH_FORMAT", "json")
        .assert()
        .success()
        .stdout(predicate::str::starts_with("{\"findings\""));
}

#[test]
fn help_lists_commands() {
    cargo_bin_cmd!("lexmorph")
        .arg("--help")
        .assert()
        .success()
        .stdout(
            predicate::str::contains("run")
                .and(predicate::str::contains("lint"))
                .and(predicate::str::contains("languages")),
        );
}

#[test]
fn a_failed_move_undoes_everything() {
    // the last name leaves no room for the suffix a file gets while it is set aside
    let long = format!("z/bla-{}.ts", "x".repeat(245));
    let files = [
        ("bla-a.ts", "export const blaA = 1;\n"),
        ("main.ts", "import { blaA } from \"./bla-a\";\n"),
        ("bla/x.ts", "1;\n"),
        (long.as_str(), "1;\n"),
    ];
    let dir = project("bla", "hello", r#"["variable", "file", "folder"]"#, &files);
    let before = tree(dir.path());
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("xxx.ts"), "the error names the file: {out}");
    assert_eq!(tree(dir.path()), before);
    assert!(!dir.path().join("hello").exists());
}

#[cfg(unix)]
#[test]
fn a_planted_symlink_is_never_written_through() {
    let outside = tempfile::tempdir().unwrap();
    let victim = outside.path().join("victim");
    fs::write(&victim, "ORIGINAL").unwrap();
    let dir = project(
        "bla",
        "hello",
        r#"["variable"]"#,
        &[("a.ts", "const bla = 1;\n")],
    );
    std::os::unix::fs::symlink(&victim, dir.path().join("a.ts.lexmorph-staged")).unwrap();
    let (code, out) = lexmorph(dir.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("a.ts.lexmorph-staged"), "{out}");
    assert_eq!(fs::read_to_string(&victim).unwrap(), "ORIGINAL");
    assert_eq!(
        fs::read_to_string(dir.path().join("a.ts")).unwrap(),
        "const bla = 1;\n"
    );
}

#[cfg(unix)]
#[test]
fn write_keeps_file_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let dir = project("bla", "hello", r#"["variable"]"#, &[("run.sh", "bla=1\n")]);
    let script = dir.path().join("run.sh");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();
    assert_eq!(lexmorph(dir.path(), &["run", "--write"]).0, 0);
    assert_eq!(fs::read_to_string(&script).unwrap(), "hello=1\n");
    let mode = fs::metadata(&script).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o750);
}

#[test]
fn a_path_that_is_not_a_folder_is_a_usage_error() {
    let dir = project(
        "bla",
        "hello",
        r#"["variable"]"#,
        &[("a.ts", "const bla = 1;\n")],
    );
    for path in ["missing", "a.ts"] {
        let (code, out) = lexmorph(dir.path(), &["lint", path, "-c", "lexmorph.toml"]);
        assert_eq!(code, 2, "{out}");
        assert!(out.contains(path), "{out}");
    }
}

#[test]
fn two_names_never_merge_into_one() {
    let source = "def f(user_id, userId): return user_id - userId\n";
    let dir = project(
        "user id",
        "account",
        r#"["parameter"]"#,
        &[("a.py", source)],
    );
    for args in [["run", "--write"], ["lint", "--fix"]] {
        let (code, out) = lexmorph(dir.path(), &args);
        assert_eq!(code, 1, "{out}");
        assert!(out.contains("collision"), "{out}");
        assert_eq!(fs::read_to_string(dir.path().join("a.py")).unwrap(), source);
    }
}

#[test]
fn lint_fix_refuses_a_name_the_file_already_defines() {
    let source = "const hello = 1; const bla = 2;\n";
    let dir = project("bla", "hello", r#"["variable"]"#, &[("a.ts", source)]);
    let (code, out) = lexmorph(dir.path(), &["lint", "--fix"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("collision"), "{out}");
    assert_eq!(fs::read_to_string(dir.path().join("a.ts")).unwrap(), source);
}

#[test]
fn severities_line_up_in_the_report() {
    let source = "const hello = 1; const bla = 2;\nimport x from \"bla-lib\";\n";
    let dir = project("bla", "hello", r#"["variable"]"#, &[("a.ts", source)]);
    let (_, out) = lexmorph(dir.path(), &["run"]);
    assert!(out.contains("error    \"hello\""), "{out}");
    assert!(out.contains("warning  import"), "{out}");
}
