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
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let result = run(
        cli,
        &mut io::Output {
            stdout: &mut stdout,
            stderr: &mut stderr,
            color: false,
        },
    );
    (result, String::from_utf8(stdout).unwrap())
}

#[test]
fn dry_run_reports_and_changes_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let config =
        "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n";
    std::fs::write(dir.path().join("lexmorph.toml"), config).unwrap();
    std::fs::write(dir.path().join("a.ts"), "const bla = 1;\n").unwrap();
    let (result, out) = run_in(dir.path(), &["run"]);
    assert_eq!(result.unwrap(), Status::Clean);
    assert!(out.contains("+const hello = 1;"), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.path().join("a.ts")).unwrap(),
        "const bla = 1;\n"
    );
}

#[test]
fn missing_config_is_a_config_error() {
    let dir = tempfile::tempdir().unwrap();
    let (result, out) = run_in(dir.path(), &["lint"]);
    assert!(matches!(result, Err(Error::Config(_))));
    assert_eq!(out, "");
}
