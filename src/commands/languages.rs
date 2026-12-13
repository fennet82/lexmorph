use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::{Output, report};

pub fn run(format: Format, io: &mut Output) -> Result<Status, Error> {
    io.out
        .write_all(report::languages(format == Format::Json)?.as_bytes())?;
    Ok(Status::Clean)
}
