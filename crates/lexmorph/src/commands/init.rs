//! `lexmorph init`: writes a first `lexmorph.toml`.

use super::CONFIG_FILE;
use crate::error::{Error, Status};
use crate::io::Output;
use anyhow::Context;
use config::{Config, STARTER};
use std::collections::BTreeSet;
use std::io::Write;
use std::path::Path;

/// Where the words go in [`STARTER`].
const WORDS: &str = "@words@";

/// Starts each rule of [`STARTER`].
const RULE: &str = "\n[files.";

/// Creates the config for renaming `from` to `to` in the folder `root`; never replaces one.
///
/// # Errors
///
/// [`Error::Config`] when a word is invalid, or the file exists or cannot be created.
pub fn run(root: &Path, from: &str, to: &str, io: &mut Output<'_>) -> Result<Status, Error> {
    let path = root.join(CONFIG_FILE);
    let text = starter(root, from, to).map_err(Error::Config)?;
    std::fs::File::create_new(&path)
        .and_then(|mut file| file.write_all(text.as_bytes()))
        .with_context(|| path.display().to_string())
        .map_err(Error::Config)?;
    writeln!(io.stdout, "created {}", path.display())?;
    writeln!(
        io.stdout,
        "next: check its rules, then preview with `lexmorph run`"
    )?;
    Ok(Status::Clean)
}

/// The starter config, with only the rules that cover a file in `root` (all, if none does).
fn starter(root: &Path, from: &str, to: &str) -> anyhow::Result<String> {
    // `{:?}` quotes and escapes, so the parser sees the words as typed and can reject them
    let words = format!("\n[[words]]\nfrom = {from:?}\nto = {to:?}\n");
    let text = STARTER.trim_start().replace(WORDS, &words);
    let config = Config::parse(&text)?;
    let used: BTreeSet<usize> = scan::walk::walk(root, &config)
        .into_iter()
        .filter_map(|(_, rule)| rule)
        .collect();
    if used.is_empty() {
        return Ok(text);
    }
    let mut parts = text.split(RULE);
    let mut kept = parts.next().unwrap_or_default().to_owned();
    for (_, rule) in parts.enumerate().filter(|(index, _)| used.contains(index)) {
        kept.push_str(RULE);
        kept.push_str(rule);
    }
    Ok(kept)
}
