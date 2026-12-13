//! Errors that end a command, and their exit codes.
use std::process::ExitCode;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// The config file is missing or invalid.
    #[error("{0:#}")]
    Config(anyhow::Error),
    /// Reading or writing the project or the terminal failed.
    #[error("{0}")]
    Io(#[from] std::io::Error),
    #[error("cannot write JSON: {0}")]
    Json(#[from] serde_json::Error),
}

impl Error {
    /// 2 for configuration errors, 1 for runtime failures.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Error::Config(_) => ExitCode::from(2),
            Error::Io(_) | Error::Json(_) => ExitCode::from(1),
        }
    }
}

/// How a command that ran to the end went.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Status {
    /// Nothing blocking was found (warnings may have been printed).
    Clean,
    /// Errors were reported or a verify command failed: exit 1.
    Problems,
}

impl From<Status> for ExitCode {
    fn from(s: Status) -> ExitCode {
        match s {
            Status::Clean => ExitCode::SUCCESS,
            Status::Problems => ExitCode::from(1),
        }
    }
}
