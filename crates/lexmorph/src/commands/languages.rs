//! `lexmorph languages`: lists the supported languages.

use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::{Output, report};

/// Writes the language list in `format`.
///
/// # Errors
///
/// Fails when the output cannot be written.
pub fn run(format: Format, io: &mut Output<'_>) -> Result<Status, Error> {
    report::languages(io.stdout, format == Format::Json)?;
    Ok(Status::Clean)
}
