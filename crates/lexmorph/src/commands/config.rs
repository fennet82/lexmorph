//! `lexmorph config`: shows the merged config, or what it says about one file.

use crate::cli::Format;
use crate::error::{Error, Status};
use crate::io::Output;
use crate::io::report::list;
use config::languages::of_path;
use config::{Config, Rule};
use serde::Serialize;
use std::collections::BTreeMap;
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
        (None, Format::Json) => write_json(io.stdout, &config)?,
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

/// Writes the merged config as TOML that lexmorph reads back to the same config.
fn write_config(out: &mut dyn Write, config: &Config) -> Result<(), Error> {
    let mut merged = table(config)?;
    merged.retain(|key, _| !matches!(key, "sources" | "files" | "languages"));
    writeln!(out, "# merged from {}", list(&config.sources))?;
    write!(out, "{merged}")?;
    for rule in &config.rules {
        let mut keys = table(rule)?;
        keys.retain(|key, _| key != "sources" && key != "glob");
        writeln!(out, "\n# from {}", list(&rule.sources))?;
        let files = BTreeMap::from([("files", BTreeMap::from([(&rule.glob, keys)]))]);
        write!(out, "{}", table(&files)?)?;
    }
    let languages = BTreeMap::from([("languages", &config.languages)]);
    write!(out, "\n{}", table(&languages)?)?;
    Ok(())
}

/// `value` as a TOML table.
fn table(value: &impl Serialize) -> Result<toml::Table, Error> {
    toml::Table::try_from(value).map_err(|error| Error::Config(error.into()))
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
    rule: Option<&'a Rule>,
    /// Globs that match too, but come later.
    shadowed: Vec<&'a str>,
}

/// Looks `file` up in `config`; it does not have to exist.
fn explain<'a>(file: &Path, root: &Path, config: &'a Config) -> Explained<'a> {
    let relative = relative_to(root, file);
    let mut matching = config.rules.iter().filter(|rule| rule.matches(&relative));
    Explained {
        language: of_path(&config.languages, &relative),
        skipped: skipped(&relative, root, config),
        rule: matching.next(),
        shadowed: matching.map(|rule| rule.glob.as_str()).collect(),
        file: relative,
    }
}

/// `file` as a path below `root`, however it is written; as given if it is not below it.
fn relative_to(root: &Path, file: &Path) -> PathBuf {
    let resolve = |path: &Path| {
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty());
        // the folder is resolved, not the file: a symlink is explained as itself
        let folder = parent.unwrap_or_else(|| Path::new(".")).canonicalize();
        Some(folder.ok()?.join(path.file_name()?))
    };
    let below = |path: Option<PathBuf>| {
        let below = path?
            .strip_prefix(root.canonicalize().ok()?)
            .ok()?
            .to_owned();
        Some(below)
    };
    below(resolve(&root.join(file)))
        .or_else(|| below(resolve(file)))
        .unwrap_or_else(|| {
            file.strip_prefix(root)
                .unwrap_or(file)
                .components()
                .filter(|component| *component != Component::CurDir)
                .collect()
        })
}

/// Why `relative` is never read, whatever the rules say.
fn skipped(relative: &Path, root: &Path, config: &Config) -> Option<String> {
    let outside = |component| matches!(component, Component::ParentDir | Component::RootDir);
    if relative.components().any(outside) {
        return Some("outside the project".to_owned());
    }
    let excluded = relative
        .ancestors()
        .filter(|path| !path.as_os_str().is_empty())
        .flat_map(|path| config.exclude.matches(path))
        .find_map(|index| config.exclude_globs.get(index));
    if let Some(glob) = excluded {
        return Some(format!("exclude {glob:?}"));
    }
    not_walked(relative, root, config).map(str::to_owned)
}

/// Why the walk does not reach `relative`, a file no `exclude` names.
fn not_walked(relative: &Path, root: &Path, config: &Config) -> Option<&'static str> {
    let path = root.join(relative);
    let is_config = |canonical: PathBuf| {
        let mut sources = config.sources.iter();
        sources.any(|source| {
            source
                .canonicalize()
                .is_ok_and(|source| source == canonical)
        })
    };
    if path.is_symlink() {
        Some("a symlink")
    } else if !path.exists() {
        Some("not found; the rest is what would apply")
    } else if path.is_dir() {
        Some("a folder, not a file")
    } else if path.canonicalize().is_ok_and(is_config) {
        Some("a config file")
    } else {
        let walked = scan::walk::walk(root, config);
        let is_walked = walked.iter().any(|(file, _)| file == relative);
        (!is_walked).then_some("ignored by git, or below a symlink")
    }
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
    let kinds: Vec<&str> = rule.kinds.iter().map(|kind| kind.as_str()).collect();
    writeln!(
        out,
        "  rule      files.{:?} ({})",
        rule.glob,
        list(&rule.sources)
    )?;
    writeln!(out, "  kinds     {}", kinds.join(" "))?;
    writeln!(out, "  match     {}", rule.mode)?;
    writeln!(
        out,
        "  verify    {}",
        rule.verify.as_deref().unwrap_or("none")
    )?;
    for glob in &explained.shadowed {
        writeln!(
            out,
            "  shadowed  files.{glob:?} matches too, but comes later"
        )?;
    }
    Ok(())
}
