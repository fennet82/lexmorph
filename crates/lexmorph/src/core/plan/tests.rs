//! Planning tests: kinds, imports, contracts and warnings on small projects.

use crate::core::testkit::*;

const EX: &str = "const bla = (BLA: string) => { Bla: BLA };\n";
#[test]
fn example_all_kinds() {
    let (_d, p, _, pl) = plan_for(&[("a.ts", EX)], r#"["function","parameter","field"]"#, "[]");
    assert_eq!(
        out(&p, &pl, "a.ts"),
        "const hello = (HELLO: string) => { Hello: HELLO };\n"
    );
}
#[test]
fn disabled_kind_untouched_silently() {
    let (_d, p, _, pl) = plan_for(&[("a.ts", EX)], r#"["function"]"#, "[]");
    assert_eq!(
        out(&p, &pl, "a.ts"),
        "const hello = (BLA: string) => { Bla: BLA };\n"
    );
    assert!(pl.findings.is_empty());
}
#[test]
fn undefined_name_is_external() {
    let (_d, _, _, pl) = plan_for(
        &[("a.ts", "import { blaHelper } from \"lib\";\nblaHelper();\n")],
        r#"["function","variable"]"#,
        "[]",
    );
    assert_eq!(codes(&pl), vec![(1, 10, "external"), (2, 1, "external")]);
}
#[test]
fn mixed_kinds_is_ambiguous() {
    let (_d, _, _, pl) = plan_for(
        &[
            ("a.ts", "type Bla = number;\n"),
            ("b.ts", "const Bla = 1;\n"),
        ],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(pl.edits.len(), 0);
    assert!(pl.findings.iter().all(|f| f.code == "ambiguous") && pl.findings.len() == 2);
}
#[test]
fn keep_is_untouched() {
    let (_d, p, _, pl) = plan_for(
        &[("a.ts", "const blaKeep = 1; const bla = 2;\n")],
        r#"["variable"]"#,
        r#"["blaKeep"]"#,
    );
    assert_eq!(
        out(&p, &pl, "a.ts"),
        "const blaKeep = 1; const hello = 2;\n"
    );
}
#[test]
fn possible_and_import_warnings() {
    let (_d, _, _, pl) = plan_for(
        &[
            ("a.ts", "const tabla = 1;\n"),
            ("b.ts", "import x from \"bla-lib\";\n"),
        ],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(codes(&pl), vec![(1, 9, "possible"), (1, 16, "import")]);
}
#[test]
fn unicode_before_hit() {
    let (_d, p, _, pl) = plan_for(
        &[("a.ts", "const café = 1; const bla = 2;\n")],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(out(&p, &pl, "a.ts"), "const café = 1; const hello = 2;\n");
}
#[test]
fn relative_import_follows_rename() {
    let (_d, p, _, pl) = plan_for(
        &[
            ("src/bla/bla.ts", "export const bla = 1;\n"),
            ("src/main.ts", "import { bla } from \"./bla/bla\";\n"),
        ],
        r#"["variable","file","folder"]"#,
        "[]",
    );
    assert_eq!(
        out(&p, &pl, "src/main.ts"),
        "import { hello } from \"./hello/hello\";\n"
    );
}
#[test]
fn destructuring_follows_field() {
    let src = "interface Opts { blaSize: number }\nfunction f(o: Opts) { const { blaSize } = o; return blaSize; }\nfunction g({ blaSize }: Opts) { return blaSize; }\n";
    let (_d, p, _, pl) = plan_for(&[("a.ts", src)], r#"["field"]"#, "[]");
    assert_eq!(out(&p, &pl, "a.ts"), src.replace("blaSize", "helloSize"));
}
#[test]
fn unrewritten_relative_import_warns() {
    let (_d, _, _, pl) = plan_for(
        &[("a.ts", "import x from \"./bla\";\n")],
        r#"["variable","file"]"#,
        "[]",
    );
    assert_eq!(codes(&pl), vec![(1, 18, "import")]);
}
#[test]
fn yaml_block_scalar_is_string() {
    let (_d, p, _, pl) = plan_for(
        &[("v.yml", "script: |\n  run bla now\n")],
        r#"["string"]"#,
        "[]",
    );
    assert_eq!(out(&p, &pl, "v.yml"), "script: |\n  run hello now\n");
}
#[test]
fn parse_error_is_warning() {
    let (_d, _, _, pl) = plan_for(&[("a.ts", "const bla = ;")], r#"["variable"]"#, "[]");
    assert_eq!(codes(&pl), vec![(0, 0, "parse-error")]);
}
