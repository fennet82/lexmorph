//! lexmorph: rename a dictionary word across a codebase, by kind, with AST awareness.
#![forbid(unsafe_code)]

pub mod cli;
pub mod commands;
pub mod error;
pub mod io;

use cli::{Cli, Command};
use commands::rename::Mode;
use error::{Error, Status};

/// Runs one command, writing through `io`.
///
/// # Errors
///
/// [`Error::Config`] for an unreadable or invalid config (exit code 2); [`Error::Io`] or
/// [`Error::Json`] when output or the files being renamed cannot be written (exit code 1).
pub fn run(cli: Cli, io: &mut io::Output<'_>) -> Result<Status, Error> {
    match cli.command {
        Command::Run { common, write } => commands::rename::run(&common, Mode::Run, write, io),
        Command::Lint { common, fix } => commands::rename::run(&common, Mode::Lint, fix, io),
        Command::Init { path, from, to } => commands::init::run(&path, &from, &to, io),
        Command::Config {
            file,
            root,
            config,
            format,
        } => commands::config::run(file.as_deref(), &root, config.as_deref(), format, io),
        Command::Languages { format } => commands::languages::run(format, io),
    }
}
