//! End-to-end tests of the `lexmorph` binary: exit codes, streams, env vars, fixtures.
mod common;

use assert_cmd::cargo_bin_cmd;
use common::*;
use predicates::prelude::*;
use std::fs;
use std::path::Path;

#[test]
fn ts_dry_run_changes_nothing() {
    let d = copy_fixture("ts", "input");
    let (code, out) = lexmorph(d.path(), &["run"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("src/bla/bla.ts → src/hello/hello.ts") && out.contains("+export const hello"),
        "{out}"
    );
    assert_tree_eq(d.path(), &fixture("ts", "input"));
}

#[test]
fn ts_forward_then_reverse_round_trips() {
    let d = copy_fixture("ts", "input");
    let (code, out) = lexmorph(d.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(d.path(), &fixture("ts", "expected"));
    let (code, out) = lexmorph(d.path(), &["run", "--write", "--reverse"]);
    assert_eq!(code, 0, "{out}");
    assert_tree_eq(d.path(), &fixture("ts", "input"));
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
    let d = copy_fixture("ts", "input");
    assert_eq!(lexmorph(d.path(), &["lint", "--fix"]).0, 0);
    assert_tree_eq(d.path(), &fixture("ts", "expected"));
}

#[test]
fn collision_blocks_write() {
    let d = copy_fixture("ts", "input");
    fs::write(d.path().join("src/extra.ts"), "export const hello = 1;\n").unwrap();
    let (code, out) = lexmorph(d.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("collision"), "{out}");
    assert!(d.path().join("src/bla/bla.ts").exists());
}

#[test]
fn allowed_swap_renames_both_ways_with_a_warning() {
    let d = tempfile::tempdir().unwrap();
    let cfg = "allow_chains = true\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[[words]]\nfrom = \"hello\"\nto = \"bla\"\n[files.\"**/*.ts\"]\nkinds = [\"variable\", \"file\"]\n";
    fs::write(d.path().join("lexmorph.toml"), cfg).unwrap();
    fs::write(d.path().join("bla.ts"), "export const bla = 1;\n").unwrap();
    fs::write(d.path().join("hello.ts"), "export const hello = 2;\n").unwrap();
    let (code, out) = lexmorph(d.path(), &["run", "--write"]);
    assert_eq!(code, 0, "{out}");
    assert!(
        out.contains("bla → hello → bla") && out.contains("chain"),
        "{out}"
    );
    let read = |f: &str| fs::read_to_string(d.path().join(f)).unwrap();
    assert_eq!(read("hello.ts"), "export const hello = 1;\n");
    assert_eq!(read("bla.ts"), "export const bla = 2;\n");
}

#[test]
fn json_format() {
    let (_, out) = lexmorph(
        copy_fixture("ts", "input").path(),
        &["run", "--format", "json"],
    );
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert!(v["findings"].is_array() && v["files"].is_object());
}

#[test]
fn json_with_verify_stays_valid_json() {
    let d = copy_fixture("ts", "input");
    let cfg = d.path().join("lexmorph.toml");
    let s = fs::read_to_string(&cfg).unwrap() + "verify = \"echo noise\"\n";
    fs::write(&cfg, s).unwrap();
    let o = cargo_bin_cmd!("lexmorph")
        .args(["run", "--write", "--format", "json"])
        .current_dir(d.path())
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    assert_eq!(v["verify"][0]["ok"], true);
}

#[test]
fn failing_verify_exits_1() {
    let d = copy_fixture("ts", "input");
    let cfg = d.path().join("lexmorph.toml");
    let s = fs::read_to_string(&cfg).unwrap() + "verify = \"exit 3\"\n";
    fs::write(&cfg, s).unwrap();
    let (code, out) = lexmorph(d.path(), &["run", "--write"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("verify failed"), "{out}");
}

#[test]
fn bad_config_exits_2() {
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("lexmorph.toml"), "nope").unwrap();
    assert_eq!(lexmorph(d.path(), &["lint"]).0, 2);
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
    let o = cargo_bin_cmd!("lexmorph")
        .args(["languages", "--format", "json"])
        .output()
        .unwrap();
    let v: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    let ts = v
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "typescript")
        .unwrap();
    assert!(
        ts["extensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e == "ts")
    );
    assert!(
        ts["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "function")
    );
    let vue = v
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "vue")
        .unwrap();
    assert!(
        vue["kinds"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "selector"),
        "{vue}"
    );
    let injects = vue["injects"].as_array().unwrap();
    assert!(
        injects.iter().any(|k| k == "typescript") && injects.iter().any(|k| k == "scss"),
        "{vue}"
    );
    let md = v
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == "markdown")
        .unwrap();
    assert!(
        md["injects"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k == "fenced code"),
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
    for w in ["contract", "wire", "API", "database"] {
        assert!(out.contains(w), "missing {w}:\n{out}");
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
    let d = tempfile::tempdir().unwrap();
    fs::write(d.path().join("lexmorph.toml"), toml).unwrap();
    let (code, out) = lexmorph(d.path(), &["run"]);
    assert_eq!(code, 0, "{out}");
}

#[test]
fn config_error_goes_to_stderr_with_exit_2() {
    let d = tempfile::tempdir().unwrap();
    cargo_bin_cmd!("lexmorph")
        .arg("run")
        .current_dir(d.path())
        .assert()
        .code(2)
        .stdout(predicate::str::is_empty())
        .stderr(predicate::str::contains("lexmorph.toml"));
}

#[test]
fn json_stdout_is_only_json() {
    let d = copy_fixture("ts", "input");
    let out = cargo_bin_cmd!("lexmorph")
        .args(["run", "--format", "json"])
        .current_dir(d.path())
        .assert()
        .success()
        .get_output()
        .stdout
        .clone();
    serde_json::from_slice::<serde_json::Value>(&out).unwrap();
}

#[test]
fn env_vars_set_config_and_format() {
    let d = copy_fixture("ts", "input");
    fs::rename(d.path().join("lexmorph.toml"), d.path().join("other.toml")).unwrap();
    cargo_bin_cmd!("lexmorph")
        .arg("run")
        .current_dir(d.path())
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
