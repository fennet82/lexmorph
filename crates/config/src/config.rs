//! The `lexmorph.toml` model: words, kinds, per-glob rules and excludes, parsed and validated once.

#![forbid(unsafe_code)]

pub mod languages;
mod layer;

use anyhow::Context;
use languages::Languages;
use layer::{Layer, RawRule, RawWord};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use words::{Mode, Pair};

/// What an occurrence is; rules enable renaming per kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Functions and methods.
    Function,
    /// Types, classes, interfaces, traits.
    Type,
    /// Variables and constants.
    Variable,
    /// Function parameters.
    Parameter,
    /// Struct fields, object keys, config keys.
    Field,
    /// Labels, stages, anchors and similar local names.
    Label,
    /// String literal contents.
    String,
    /// Comments.
    Comment,
    /// Prose in markup and docs.
    Text,
    /// CSS classes and ids.
    Selector,
    /// File names.
    File,
    /// Folder names.
    Folder,
}

impl std::fmt::Display for Kind {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(self.as_str())
    }
}

impl Kind {
    /// Parses a kind's config name (`"function"`).
    #[must_use]
    pub fn parse(name: &str) -> Option<Self> {
        const ALL: [Kind; 12] = [
            Kind::Function,
            Kind::Type,
            Kind::Variable,
            Kind::Parameter,
            Kind::Field,
            Kind::Label,
            Kind::String,
            Kind::Comment,
            Kind::Text,
            Kind::Selector,
            Kind::File,
            Kind::Folder,
        ];
        ALL.into_iter().find(|kind| kind.as_str() == name)
    }

    /// The kind's config name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Function => "function",
            Self::Type => "type",
            Self::Variable => "variable",
            Self::Parameter => "parameter",
            Self::Field => "field",
            Self::Label => "label",
            Self::String => "string",
            Self::Comment => "comment",
            Self::Text => "text",
            Self::Selector => "selector",
            Self::File => "file",
            Self::Folder => "folder",
        }
    }
}

/// One `[files."glob"]` table: what to rename in the files it matches.
#[derive(Clone, Debug, Serialize)]
pub struct Rule {
    /// The glob, as written.
    pub glob: String,
    /// The kinds renamed in these files.
    pub kinds: BTreeSet<Kind>,
    /// Whether the word must be a whole segment or may sit inside one.
    #[serde(rename = "match")]
    pub mode: Mode,
    /// Shell command run after `--write`; failing it fails the command.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verify: Option<String>,
    /// The config files that set any part of it, nearest first.
    pub sources: Vec<PathBuf>,
    /// The glob, compiled.
    #[serde(skip)]
    matcher: globset::GlobMatcher,
}

impl Rule {
    /// Whether the rule's glob matches the root-relative path.
    #[must_use]
    pub fn matches(&self, relative: &Path) -> bool {
        self.matcher.is_match(relative)
    }
}

/// A validated `lexmorph.toml`, with every file it extends merged in.
#[derive(Clone, Debug, Serialize)]
pub struct Config {
    /// Every config file read, the main one last; none of them is ever renamed or edited.
    pub sources: Vec<PathBuf>,
    /// Allowed chains and swaps (`bla → hello → cat`), each to be reported as a warning.
    #[serde(skip)]
    pub chains: Vec<String>,
    /// `allow_chains`.
    pub allow_chains: bool,
    /// How many levels of code inside code (`<script>` in HTML in Markdown) are parsed.
    pub max_injection_depth: usize,
    /// Exact tokens never renamed.
    pub keep: BTreeSet<String>,
    /// The `exclude` globs, as written: `default.toml`'s, then the config's.
    #[serde(rename = "exclude")]
    pub exclude_globs: Vec<String>,
    /// `exclude_globs`, compiled.
    #[serde(skip)]
    pub exclude: globset::GlobSet,
    /// The dictionary, as `from` → `to` word pairs.
    #[serde(rename = "words")]
    pub pairs: Vec<Pair>,
    /// The rules, in order; the first match wins.
    #[serde(rename = "files")]
    pub rules: Vec<Rule>,
    /// How each language's files are recognized: `default.toml` plus the config's additions.
    pub languages: Languages,
}

/// The rules of a new config, for `lexmorph init`; the words go above them.
pub const STARTER: &str = include_str!("../starter.toml");

/// The `[languages.<name>]` tables of `default.toml`, before any config adds to them.
///
/// # Errors
///
/// Fails only if the shipped `default.toml` is invalid, which the tests rule out.
pub fn default_languages() -> anyhow::Result<Languages> {
    Ok(Layer::defaults()?.languages)
}

impl Config {
    /// Reads the config at `path` and every file it extends.
    ///
    /// # Errors
    ///
    /// Fails when a file cannot be read or the result is not valid (see [`Config::parse`]).
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let mut files = layer::Files::default();
        files.read(path)?;
        Self::resolve(files)
    }

    /// Parses a config from TOML text; `extends` paths are relative to the current folder.
    ///
    /// # Errors
    ///
    /// Fails on invalid TOML, unknown kinds, a rule without `kinds`, an empty or malformed
    /// `words` list, a word renamed twice, two words renamed to one, a chain or swap without
    /// `allow_chains`, an invalid glob, or an `extends` that is missing, not local or a cycle.
    pub fn parse(source: &str) -> anyhow::Result<Self> {
        let mut files = layer::Files::default();
        files.add(source, Path::new(""))?;
        Self::resolve(files)
    }

    /// Merges `files` over `default.toml` and validates the result.
    fn resolve(files: layer::Files) -> anyhow::Result<Self> {
        let sources = files.sources();
        let merged = files.merge()?;
        anyhow::ensure!(
            !merged.words.is_empty(),
            "{}`words` must have at least one entry, here or in a file it extends",
            layer::prefix(sources.last())
        );
        let pairs = dictionary(&merged.words)?;
        let chains = chains(&pairs);
        let allow_chains = merged.allow_chains.unwrap_or_default();
        if let Some(first) = chains.first() {
            anyhow::ensure!(
                allow_chains,
                "chained rename {first}: a word is both renamed and a rename target; set \
                 `allow_chains = true` to rename every word once, in one pass"
            );
        }
        let mode = merged.mode.unwrap_or_default();
        Ok(Self {
            sources,
            pairs,
            chains,
            allow_chains,
            keep: merged.keep.into_iter().collect(),
            rules: merged
                .files
                .into_iter()
                .map(|(glob, raw)| rule(glob, raw, mode))
                .collect::<anyhow::Result<_>>()?,
            exclude: excludes(&merged.exclude)?,
            exclude_globs: merged.exclude,
            languages: merged.languages,
            max_injection_depth: merged
                .max_injection_depth
                .context("default.toml: max_injection_depth")?,
        })
    }

    /// The same config with the dictionary swapped (`to` → `from`).
    #[must_use]
    pub fn reversed(&self) -> Self {
        let pairs: Vec<Pair> = self.pairs.iter().map(Pair::reversed).collect();
        Self {
            chains: chains(&pairs),
            pairs,
            ..self.clone()
        }
    }

    /// Index of the first rule whose glob matches the root-relative path.
    #[must_use]
    pub fn rule_for(&self, relative: &Path) -> Option<usize> {
        self.rules.iter().position(|rule| rule.matches(relative))
    }
}

/// The `words` list as pairs, refusing malformed words, fan-outs and merges.
fn dictionary(words: &[RawWord]) -> anyhow::Result<Vec<Pair>> {
    for word in words {
        for text in [&word.from, &word.to] {
            anyhow::ensure!(
                is_word(text),
                "word {text:?}{} must be ASCII alphanumeric words separated by single spaces",
                word.origin()
            );
        }
        let pair = word.pair();
        anyhow::ensure!(
            pair.from != pair.to,
            "word {:?} is renamed to itself{}",
            word.from,
            word.origin()
        );
    }
    for (index, earlier) in words.iter().enumerate() {
        for later in words.iter().skip(index + 1) {
            unique(earlier, later)?;
        }
    }
    Ok(words.iter().map(RawWord::pair).collect())
}

/// Whether `word` is ASCII alphanumeric words separated by single spaces.
fn is_word(word: &str) -> bool {
    !word.trim().is_empty()
        && word
            .split(' ')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

/// Refuses two entries with the same source (fan-out) or the same target (merge).
fn unique(earlier: &RawWord, later: &RawWord) -> anyhow::Result<()> {
    let (left, right) = (earlier.pair(), later.pair());
    let (from, to) = (left.from.join(" "), left.to.join(" "));
    anyhow::ensure!(
        left.from != right.from,
        "word {from:?} is renamed twice{}",
        later.origin()
    );
    anyhow::ensure!(
        left.to != right.to,
        "words {from:?}{} and {:?}{} both rename to {to:?}; `--reverse` could not undo that",
        earlier.origin(),
        right.from.join(" "),
        later.origin()
    );
    Ok(())
}

/// The merged `[files."glob"]` table as a rule; `mode` applies when it sets no `match`.
fn rule(glob: String, raw: RawRule, mode: Mode) -> anyhow::Result<Rule> {
    let pattern =
        globset::Glob::new(from_root(&glob)).with_context(|| format!("files.{glob:?}"))?;
    let kinds = raw.kinds.with_context(|| {
        format!(
            "{}files.{glob:?}: missing `kinds`; list what to rename, or write `kinds = []` to \
             leave these files alone",
            layer::prefix(raw.sources.first())
        )
    })?;
    Ok(Rule {
        glob,
        kinds,
        mode: raw.mode.unwrap_or(mode),
        verify: raw.verify,
        sources: raw.sources,
        matcher: pattern.compile_matcher(),
    })
}

/// A glob as matched against root-relative paths: `./src/`, `/src` and `src` are the same.
fn from_root(glob: &str) -> &str {
    glob.trim_prefix("./").trim_prefix('/').trim_suffix('/')
}

/// The `exclude` globs, compiled.
fn excludes(patterns: &[String]) -> anyhow::Result<globset::GlobSet> {
    let mut excludes = globset::GlobSetBuilder::new();
    for pattern in patterns {
        excludes.add(
            globset::Glob::new(from_root(pattern))
                .with_context(|| format!("exclude {pattern:?}"))?,
        );
    }
    Ok(excludes.build()?)
}

/// Each link where one pair's target is another pair's source, as `a → b → c`, sorted.
fn chains(pairs: &[Pair]) -> Vec<String> {
    let mut out = Vec::new();
    for first in pairs {
        for second in pairs
            .iter()
            .filter(|second| second.from.iter().any(|word| first.to.contains(word)))
        {
            out.push(format!(
                "{} → {} → {}",
                first.from.join(" "),
                first.to.join(" "),
                second.to.join(" ")
            ));
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests;
