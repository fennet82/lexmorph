//! Commands run in-process through `lexmorph::run`, with output captured in memory.
#![expect(
    clippy::unwrap_used,
    reason = "a failed setup step should abort the test"
)]

use clap::Parser;
use lexmorph::cli::Cli;
use lexmorph::error::{Error, Status};
use lexmorph::{io, run};

fn run_in(dir: &std::path::Path, args: &[&str]) -> (Result<Status, Error>, String) {
    let path = dir.to_string_lossy();
    let cli = Cli::try_parse_from(
        std::iter::once(&"lexmorph")
            .chain(args)
            .chain([&path.as_ref()]),
    )
    .unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let r = run(
        cli,
        &mut io::Output {
            out: &mut out,
            err: &mut err,
            color: false,
        },
    );
    (r, String::from_utf8(out).unwrap())
}

#[test]
fn dry_run_reports_and_changes_nothing() {
    let d = tempfile::tempdir().unwrap();
    let cfg =
        "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n";
    std::fs::write(d.path().join("lexmorph.toml"), cfg).unwrap();
    std::fs::write(d.path().join("a.ts"), "const bla = 1;\n").unwrap();
    let (r, out) = run_in(d.path(), &["run"]);
    assert_eq!(r.unwrap(), Status::Clean);
    assert!(out.contains("+const hello = 1;"), "{out}");
    assert_eq!(
        std::fs::read_to_string(d.path().join("a.ts")).unwrap(),
        "const bla = 1;\n"
    );
}

#[test]
fn missing_config_is_a_config_error() {
    let d = tempfile::tempdir().unwrap();
    let (r, out) = run_in(d.path(), &["lint"]);
    assert!(matches!(r, Err(Error::Config(_))));
    assert_eq!(out, "");
}
