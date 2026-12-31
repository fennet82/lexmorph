//! The `lexmorph.toml` model: words, kinds, per-glob rules and excludes, parsed and validated once.

#![forbid(unsafe_code)]

pub mod languages;

use anyhow::Context;
use languages::Languages;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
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
#[derive(Clone, Debug)]
pub struct Rule {
    /// The kinds renamed in these files.
    pub kinds: BTreeSet<Kind>,
    /// Whether the word must be a whole segment or may sit inside one.
    pub mode: Mode,
    /// Shell command run after `--write`; failing it fails the command.
    pub verify: Option<String>,
}

/// A validated `lexmorph.toml`.
#[derive(Clone, Debug)]
pub struct Config {
    /// Where the config was loaded from, if from a file.
    pub path: Option<PathBuf>,
    /// The dictionary, as `from` → `to` word pairs.
    pub pairs: Vec<Pair>,
    /// Allowed chains and swaps (`bla → hello → cat`), each to be reported as a warning.
    pub chains: Vec<String>,
    /// Exact tokens never renamed.
    pub keep: HashSet<String>,
    /// The rules, in file order; the first match wins.
    pub rules: Vec<Rule>,
    /// The `default.toml` excludes plus the config's `exclude`.
    pub exclude: globset::GlobSet,
    /// How each language's files are recognized: `default.toml` plus the config's additions.
    pub languages: Languages,
    /// How many levels of code inside code (`<script>` in HTML in Markdown) are parsed.
    pub max_injection_depth: usize,
    /// Compiled rule globs, one per rule.
    matchers: Vec<globset::GlobMatcher>,
}

/// The defaults every config extends, shipped as `default.toml`.
const DEFAULTS: &str = include_str!("../default.toml");

/// `default.toml` as written: a value for every key a config may leave out.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Defaults {
    /// `allow_chains`.
    allow_chains: bool,
    /// `match`, for rules that do not set it.
    #[serde(rename = "match")]
    mode: Mode,
    /// `max_injection_depth`.
    max_injection_depth: usize,
    /// Globs never walked, before the config's own `exclude`.
    exclude: Vec<String>,
    /// `[languages.<name>]` tables.
    languages: Languages,
}

/// The `[languages.<name>]` tables of `default.toml`, before any config adds to them.
///
/// # Errors
///
/// Fails only if the shipped `default.toml` is invalid, which the tests rule out.
pub fn default_languages() -> anyhow::Result<Languages> {
    let defaults: Defaults = toml::from_str(DEFAULTS).context("default.toml")?;
    Ok(defaults.languages)
}

/// A `[[words]]` entry as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWord {
    /// The word to replace.
    from: String,
    /// Its replacement.
    to: String,
}

/// A `[files."glob"]` table as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    /// `kinds`.
    #[serde(default)]
    kinds: BTreeSet<Kind>,
    /// `match`.
    #[serde(rename = "match")]
    mode: Option<Mode>,
    /// `verify`.
    verify: Option<String>,
}

/// The whole file as written, before validation.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    /// `keep`.
    #[serde(default)]
    keep: Vec<String>,
    /// `exclude`.
    #[serde(default)]
    exclude: Vec<String>,
    /// `allow_chains`.
    allow_chains: Option<bool>,
    /// `match`, for rules that do not set it.
    #[serde(rename = "match")]
    mode: Option<Mode>,
    /// `max_injection_depth`.
    max_injection_depth: Option<usize>,
    /// `[languages.<name>]` additions.
    #[serde(default)]
    languages: Languages,
    /// `[[words]]`.
    words: Vec<RawWord>,
    /// `[files."glob"]` tables, in file order.
    #[serde(default)]
    files: toml::Table,
}

impl Config {
    /// Reads and parses the config at `path`.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or is not a valid config (see [`Config::parse`]).
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        let source = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let mut config = Self::parse(&source).with_context(|| path.display().to_string())?;
        config.path = Some(path.to_path_buf());
        Ok(config)
    }

    /// Parses a config from TOML text.
    ///
    /// # Errors
    ///
    /// Fails on invalid TOML, unknown kinds, an empty or malformed `words` list, a word renamed
    /// twice, two words renamed to one, a chain or swap without `allow_chains`, or an invalid glob.
    pub fn parse(source: &str) -> anyhow::Result<Self> {
        let raw: Raw = toml::from_str(source)?;
        anyhow::ensure!(
            !raw.words.is_empty(),
            "`words` must have at least one entry"
        );
        let mut defaults: Defaults = toml::from_str(DEFAULTS).context("default.toml")?;
        let pairs = dictionary(&raw.words)?;
        let chains = chains(&pairs);
        if let Some(first) = chains.first() {
            anyhow::ensure!(
                raw.allow_chains.unwrap_or(defaults.allow_chains),
                "chained rename {first}: a word is both renamed and a rename target; set \
                 `allow_chains = true` to rename every word once, in one pass"
            );
        }
        let (rules, matchers) = rules(raw.files, raw.mode.unwrap_or(defaults.mode))?;
        languages::merge(&mut defaults.languages, raw.languages)?;
        Ok(Self {
            path: None,
            pairs,
            chains,
            keep: raw.keep.into_iter().collect(),
            rules,
            exclude: excludes(&defaults.exclude, &raw.exclude)?,
            languages: defaults.languages,
            max_injection_depth: raw
                .max_injection_depth
                .unwrap_or(defaults.max_injection_depth),
            matchers,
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
        self.matchers
            .iter()
            .position(|matcher| matcher.is_match(relative))
    }
}

/// The `words` list as pairs, refusing malformed words, fan-outs and merges.
fn dictionary(words: &[RawWord]) -> anyhow::Result<Vec<Pair>> {
    for word in words.iter().flat_map(|entry| [&entry.from, &entry.to]) {
        anyhow::ensure!(
            is_word(word),
            "word {word:?} must be ASCII alphanumeric words separated by single spaces"
        );
    }
    let pairs: Vec<Pair> = words
        .iter()
        .map(|entry| Pair::new(&entry.from, &entry.to))
        .collect();
    for (index, earlier) in pairs.iter().enumerate() {
        for later in pairs.iter().skip(index + 1) {
            unique(earlier, later)?;
        }
    }
    Ok(pairs)
}

/// Whether `word` is ASCII alphanumeric words separated by single spaces.
fn is_word(word: &str) -> bool {
    !word.trim().is_empty()
        && word
            .split(' ')
            .all(|part| !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_alphanumeric()))
}

/// Refuses two pairs with the same source (fan-out) or the same target (merge).
fn unique(earlier: &Pair, later: &Pair) -> anyhow::Result<()> {
    let (from, to) = (earlier.from.join(" "), earlier.to.join(" "));
    anyhow::ensure!(earlier.from != later.from, "word {from:?} is renamed twice");
    anyhow::ensure!(
        earlier.to != later.to,
        "words {from:?} and {:?} both rename to {to:?}; `--reverse` could not undo that",
        later.from.join(" ")
    );
    Ok(())
}

/// The `[files."glob"]` tables as rules and their glob matchers, in order.
fn rules(files: toml::Table, mode: Mode) -> anyhow::Result<(Vec<Rule>, Vec<globset::GlobMatcher>)> {
    let mut rules = Vec::with_capacity(files.len());
    let mut matchers = Vec::with_capacity(files.len());
    for (glob, table) in files {
        let rule: RawRule = table
            .try_into()
            .with_context(|| format!("files.{glob:?}"))?;
        let pattern =
            globset::Glob::new(from_root(&glob)).with_context(|| format!("files.{glob:?}"))?;
        matchers.push(pattern.compile_matcher());
        rules.push(Rule {
            kinds: rule.kinds,
            mode: rule.mode.unwrap_or(mode),
            verify: rule.verify,
        });
    }
    Ok((rules, matchers))
}

/// A glob as matched against root-relative paths: `./src/`, `/src` and `src` are the same.
fn from_root(glob: &str) -> &str {
    let glob = glob.strip_prefix("./").unwrap_or(glob);
    let glob = glob.strip_prefix('/').unwrap_or(glob);
    glob.strip_suffix('/').unwrap_or(glob)
}

/// The `default.toml` excludes followed by the config's own.
fn excludes(defaults: &[String], extra: &[String]) -> anyhow::Result<globset::GlobSet> {
    let mut excludes = globset::GlobSetBuilder::new();
    for pattern in defaults.iter().chain(extra) {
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
mod tests {
    use super::*;

    const EXAMPLE: &str = r#"
keep = ["helloWorld"]
[[words]]
from = "bla"
to = "hello"
[files."**/*.{ts,js}"]
kinds = ["function", "type", "file"]
verify = "npx tsc --noEmit"
[files."helm/**/*.yml"]
kinds = ["field", "string"]
match = "substring"
[files."**/*"]
kinds = ["comment"]
"#;

    #[test]
    fn parses_in_order_first_match_wins() {
        let config = Config::parse(EXAMPLE).unwrap();
        assert_eq!(config.rule_for(Path::new("src/a.ts")), Some(0));
        assert_eq!(config.rule_for(Path::new("helm/x.yml")), Some(1));
        assert_eq!(config.rule_for(Path::new("README.md")), Some(2));
        assert_eq!(config.rules[0].mode, Mode::Segment);
        assert_eq!(config.rules[1].mode, Mode::Substring);
        assert!(config.keep.contains("helloWorld"));
    }
    #[test]
    fn parses_exclude() {
        let error = format!(
            "{:#}",
            Config::parse("exclude = [\"a/[\"]\n[[words]]\nfrom = \"a\"\nto = \"b\"").unwrap_err()
        );
        assert!(error.contains("a/["), "{error}");
    }
    #[test]
    fn globs_may_be_written_as_paths() {
        for written in ["src/bla", "src/bla/", "/src/bla", "./src/bla/"] {
            let config = Config::parse(&format!(
                "exclude = [\"{written}\"]\n[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"./src/*.ts\"]\nkinds = []"
            ))
            .unwrap();
            assert!(config.exclude.is_match("src/bla"), "{written}");
            assert_eq!(config.rule_for(Path::new("src/a.ts")), Some(0));
        }
    }
    #[test]
    fn a_bad_rule_glob_is_named() {
        let text = "[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"a/[\"]\nkinds = []";
        let error = format!("{:#}", Config::parse(text).unwrap_err());
        assert!(error.contains("files.\"a/[\""), "{error}");
    }
    #[test]
    fn reversed_swaps_pairs() {
        let config = Config::parse(EXAMPLE).unwrap().reversed();
        assert_eq!(config.pairs, vec![Pair::new("hello", "bla")]);
    }
    #[test]
    fn rejects_bad_configs() {
        let bad = |text: &str| format!("{:#}", Config::parse(text).unwrap_err());
        assert!(bad("[[words]]\nfrom = \"bla!\"\nto = \"x\"").contains("alphanumeric"));
        assert!(
            bad("[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"*\"]\nkinds = [\"klass\"]")
                .contains("klass")
        );
        assert!(bad("").contains("words"));
    }
    #[test]
    fn fan_out_and_merge_are_errors_whatever_the_setting() {
        for allow in [false, true] {
            let fan_out = graph(&[("bla", "hello"), ("Bla", "cat")], allow).unwrap_err();
            assert!(fan_out.contains("\"bla\" is renamed twice"), "{fan_out}");
            let merge = graph(&[("bla", "cat"), ("hello", "cat")], allow).unwrap_err();
            let expected = "\"bla\" and \"hello\" both rename to \"cat\"";
            assert!(merge.contains(expected), "{merge}");
        }
    }

    #[test]
    fn chains_need_allow_chains() {
        let chain = [("bla", "hello"), ("hello", "cat")];
        let refused = graph(&chain, false).unwrap_err();
        assert!(refused.contains("bla → hello → cat"), "{refused}");
        assert!(refused.contains("allow_chains"), "{refused}");
        assert_eq!(graph(&chain, true).unwrap().chains, ["bla → hello → cat"]);
        assert_eq!(
            graph(&[("bla", "hello")], false).unwrap().chains,
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_swap_is_a_chain_both_ways() {
        let swap = graph(&[("bla", "hello"), ("hello", "bla")], true).unwrap();
        assert_eq!(swap.chains, ["bla → hello → bla", "hello → bla → hello"]);
        assert_eq!(swap.reversed().chains, swap.chains);
    }

    /// Parses a dictionary of `words` with `allow_chains = allow`; errors as their full chain.
    fn graph(words: &[(&str, &str)], allow: bool) -> Result<Config, String> {
        let entries: String = words
            .iter()
            .flat_map(|(from, to)| ["[[words]]\nfrom = \"", from, "\"\nto = \"", to, "\"\n"])
            .collect();
        Config::parse(&format!("allow_chains = {allow}\n{entries}"))
            .map_err(|error| format!("{error:#}"))
    }
}
