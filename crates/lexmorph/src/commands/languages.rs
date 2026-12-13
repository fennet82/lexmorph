//! `lexmorph languages`: lists the supported languages.

use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::{Output, report};

/// Writes the language list in `format`.
///
/// # Errors
///
/// [`Error::Config`] if the built-in `default.toml` is invalid; an I/O error when the output
/// cannot be written.
pub fn run(format: Format, io: &mut Output<'_>) -> Result<Status, Error> {
    let languages = config::default_languages().map_err(Error::Config)?;
    report::languages(io.stdout, &languages, format == Format::Json)?;
    Ok(Status::Clean)
}
