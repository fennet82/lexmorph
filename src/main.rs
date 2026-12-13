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
            let _ = writeln!(io.err, "lexmorph: {e}");
            e.exit_code()
        }
    }
}
