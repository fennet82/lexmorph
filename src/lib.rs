//! lexmorph: rename a dictionary word across a codebase, by kind, with AST awareness.
#![forbid(unsafe_code)]

pub mod cli;
pub mod commands;
pub mod config;
pub mod core;
pub mod error;
pub mod io;

use cli::{Cli, Cmd};
use commands::rename::Mode;
use error::{Error, Status};

/// Runs one command, writing through `io`.
///
/// # Errors
///
/// [`Error::Config`] for an unreadable or invalid config (exit code 2); [`Error::Io`] or
/// [`Error::Json`] when output or the files being renamed cannot be written (exit code 1).
pub fn run(cli: Cli, io: &mut io::Output) -> Result<Status, Error> {
    match cli.cmd {
        Cmd::Run { common, write } => commands::rename::run(&common, Mode::Run, write, io),
        Cmd::Lint { common, fix } => commands::rename::run(&common, Mode::Lint, fix, io),
        Cmd::Languages { format } => commands::languages::run(format, io),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;

    fn run_in(dir: &std::path::Path, args: &[&str]) -> (Result<Status, Error>, String) {
        let path = dir.to_string_lossy();
        let cli =
            Cli::try_parse_from(["lexmorph"].iter().chain(args).chain([&path.as_ref()])).unwrap();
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
        let cfg = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n";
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
}
