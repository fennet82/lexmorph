//! `lexmorph config`: shows the merged config, or what it says about one file.

use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::Output;
use config::languages::{Languages, of_path};
use config::{Config, Kind, Rule};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::io::Write;
use std::path::{Component, Path, PathBuf};

/// Writes the config of the project at `root` in `format`, or explains `file` under it.
///
/// # Errors
///
/// [`Error::Config`] when the config is missing or invalid; an I/O or JSON error when the output
/// cannot be written.
pub fn run(
    file: Option<&Path>,
    root: &Path,
    config: Option<&Path>,
    format: Format,
    io: &mut Output<'_>,
) -> Result<Status, Error> {
    let (config, _) = super::load(root, config)?;
    match (file, format) {
        (None, Format::Pretty) => write_config(io.stdout, &config)?,
        (None, Format::Json) => write_json(io.stdout, &Merged::new(&config))?,
        (Some(file), Format::Pretty) => write_file(io.stdout, &explain(file, root, &config))?,
        (Some(file), Format::Json) => write_json(io.stdout, &explain(file, root, &config))?,
    }
    Ok(Status::Clean)
}

/// Writes `value` as indented JSON.
fn write_json(out: &mut dyn Write, value: &impl Serialize) -> Result<(), Error> {
    serde_json::to_writer_pretty(&mut *out, value)?;
    Ok(writeln!(out)?)
}

/// The merged config, with every default filled in.
#[derive(Serialize)]
struct Merged<'a> {
    /// Every config file read, the main one last.
    sources: &'a [PathBuf],
    /// The keys that take one value or a list.
    #[serde(flatten)]
    settings: Settings<'a>,
    /// The dictionary.
    words: Vec<Word>,
    /// The rules, in the order they are tried.
    files: Vec<RuleView<'a>>,
    /// Which files are in which language.
    languages: &'a Languages,
}

/// The top-level keys above the first table.
#[derive(Serialize)]
struct Settings<'a> {
    /// `allow_chains`.
    allow_chains: bool,
    /// `max_injection_depth`.
    max_injection_depth: usize,
    /// `keep`, sorted.
    keep: BTreeSet<&'a str>,
    /// `exclude`, the built-in ones first.
    exclude: &'a [String],
}

/// A `[[words]]` entry.
#[derive(Serialize)]
struct Word {
    /// The word to replace.
    from: String,
    /// Its replacement.
    to: String,
}

/// A rule and where it is written.
#[derive(Serialize)]
struct RuleView<'a> {
    /// The rule's glob.
    glob: &'a str,
    /// The files that set it, nearest first.
    sources: &'a [PathBuf],
    /// What it says.
    #[serde(flatten)]
    keys: Keys<'a>,
}

/// The keys of a `[files."glob"]` table.
#[derive(Serialize)]
struct Keys<'a> {
    /// `kinds`.
    kinds: &'a BTreeSet<Kind>,
    /// `match`.
    #[serde(rename = "match")]
    mode: words::Mode,
    /// `verify`.
    #[serde(skip_serializing_if = "Option::is_none")]
    verify: Option<&'a str>,
}

impl<'a> RuleView<'a> {
    /// A view of `rule`.
    fn new(rule: &'a Rule) -> Self {
        Self {
            glob: &rule.glob,
            sources: &rule.sources,
            keys: Keys {
                kinds: &rule.kinds,
                mode: rule.mode,
                verify: rule.verify.as_deref(),
            },
        }
    }
}

impl<'a> Merged<'a> {
    /// A view of `config`.
    fn new(config: &'a Config) -> Self {
        Self {
            sources: &config.sources,
            settings: Settings {
                allow_chains: config.allow_chains,
                max_injection_depth: config.max_injection_depth,
                keep: config.keep.iter().map(String::as_str).collect(),
                exclude: &config.exclude_globs,
            },
            words: config
                .pairs
                .iter()
                .map(|pair| Word {
                    from: pair.from.join(" "),
                    to: pair.to.join(" "),
                })
                .collect(),
            files: config.rules.iter().map(RuleView::new).collect(),
            languages: &config.languages,
        }
    }
}

/// Paths as a comma-separated list.
fn list(paths: &[PathBuf]) -> String {
    let shown: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    shown.join(", ")
}

/// Writes the merged config as TOML that lexmorph reads back to the same config.
fn write_config(out: &mut dyn Write, config: &Config) -> Result<(), Error> {
    let merged = Merged::new(config);
    writeln!(out, "# merged from {}", list(merged.sources))?;
    write!(out, "{}", toml_text(&merged.settings)?)?;
    for word in &merged.words {
        writeln!(out, "\n[[words]]\n{}", toml_text(word)?.trim_end())?;
    }
    for rule in &merged.files {
        writeln!(out, "\n# from {}", list(rule.sources))?;
        let table = BTreeMap::from([("files", BTreeMap::from([(rule.glob, &rule.keys)]))]);
        write!(out, "{}", toml_text(&table)?)?;
    }
    let languages = BTreeMap::from([("languages", merged.languages)]);
    write!(out, "\n{}", toml_text(&languages)?)?;
    Ok(())
}

/// `value` as TOML.
fn toml_text(value: &impl Serialize) -> Result<String, Error> {
    toml::to_string(value).map_err(|error| Error::Config(error.into()))
}

/// What the config says about one file.
#[derive(Serialize)]
struct Explained<'a> {
    /// The file, relative to the project root.
    file: PathBuf,
    /// Its language, if lexmorph knows it.
    language: Option<&'a str>,
    /// Why it is never read, if so.
    skipped: Option<String>,
    /// The rule that applies: the first whose glob matches.
    rule: Option<RuleView<'a>>,
    /// Globs that match too, but come later.
    shadowed: Vec<&'a str>,
}

/// Looks `file` up in `config`; it does not have to exist.
fn explain<'a>(file: &Path, root: &Path, config: &'a Config) -> Explained<'a> {
    let relative: PathBuf = file
        .strip_prefix(root)
        .unwrap_or(file)
        .components()
        .filter(|component| *component != Component::CurDir)
        .collect();
    let mut matching = config.rules.iter().filter(|rule| rule.matches(&relative));
    Explained {
        language: of_path(&config.languages, &relative),
        skipped: skipped(&relative, root, config),
        rule: matching.next().map(RuleView::new),
        shadowed: matching.map(|rule| rule.glob.as_str()).collect(),
        file: relative,
    }
}

/// Why `relative` is never read, whatever the rules say.
fn skipped(relative: &Path, root: &Path, config: &Config) -> Option<String> {
    let excluded = relative
        .ancestors()
        .filter(|path| !path.as_os_str().is_empty())
        .flat_map(|path| config.exclude.matches(path))
        .find_map(|index| config.exclude_globs.get(index));
    if let Some(glob) = excluded {
        return Some(format!("exclude {glob:?}"));
    }
    let walked = || scan::walk::walk(root, config);
    let missing = root.join(relative).is_file()
        && !walked().iter().any(|(path, _)| path.as_path() == relative);
    missing.then(|| "a config file, a symlink, or in .gitignore".to_owned())
}

/// Writes what the config says about a file, one fact per line.
fn write_file(out: &mut dyn Write, explained: &Explained<'_>) -> std::io::Result<()> {
    writeln!(out, "{}", explained.file.display())?;
    writeln!(out, "  language  {}", explained.language.unwrap_or("none"))?;
    if let Some(why) = &explained.skipped {
        writeln!(out, "  skipped   {why}")?;
    }
    let Some(rule) = &explained.rule else {
        return writeln!(out, "  rule      none: this file is never read");
    };
    let kinds: Vec<&str> = rule.keys.kinds.iter().map(|kind| kind.as_str()).collect();
    writeln!(
        out,
        "  rule      files.{:?} ({})",
        rule.glob,
        list(rule.sources)
    )?;
    writeln!(out, "  kinds     {}", kinds.join(" "))?;
    writeln!(out, "  match     {}", rule.keys.mode)?;
    writeln!(out, "  verify    {}", rule.keys.verify.unwrap_or("none"))?;
    for glob in &explained.shadowed {
        writeln!(
            out,
            "  shadowed  files.{glob:?} matches too, but comes later"
        )?;
    }
    Ok(())
}
