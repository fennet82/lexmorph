//! The binary: parses the command line, wires stdout/stderr and maps the outcome to an exit code.

use clap::Parser;
use std::io::IsTerminal;
use std::process::ExitCode;

fn main() -> ExitCode {
    let cli = lexmorph::cli::Cli::parse();
    let color = lexmorph::io::color_enabled(std::io::stdout().is_terminal());
    let (mut out, mut err) = (std::io::stdout().lock(), std::io::stderr().lock());
    let mut io = lexmorph::io::Output {
        out: &mut out,
        err: &mut err,
        color,
    };
    match lexmorph::run(cli, &mut io) {
        Ok(status) => status.into(),
        Err(e) => {
            // stderr itself failed: there is nowhere left to report it
            writeln!(io.err, "lexmorph: {e}").unwrap_or_default();
            e.exit_code()
        }
    }
}
