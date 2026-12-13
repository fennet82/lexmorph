//! `lexmorph languages`: lists the supported languages.

use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::{Output, report};

pub fn run(format: Format, io: &mut Output) -> Result<Status, Error> {
    report::languages(io.out, format == Format::Json)?;
    Ok(Status::Clean)
}
