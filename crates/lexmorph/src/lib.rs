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
pub fn run(cli: Cli, io: &mut io::Output<'_>) -> Result<Status, Error> {
    match cli.cmd {
        Cmd::Run { common, write } => commands::rename::run(&common, Mode::Run, write, io),
        Cmd::Lint { common, fix } => commands::rename::run(&common, Mode::Lint, fix, io),
        Cmd::Languages { format } => commands::languages::run(format, io),
    }
}
