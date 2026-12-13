//! The `lexmorph.toml` model: words, kinds, per-glob rules and excludes, parsed and validated once.

use crate::core::words::{Mode, Pair};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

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
        f.write_str(self.as_str())
    }
}

impl Kind {
    /// Parses a kind's config name (`"function"`).
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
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
        ALL.into_iter().find(|k| k.as_str() == s)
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
    /// Built-in excludes plus the config's `exclude`.
    pub exclude: globset::GlobSet,
    /// Compiled rule globs, one per rule.
    matchers: Vec<globset::GlobMatcher>,
}

/// Never walked, whatever the globs say: lockfiles, generated bundles, third-party trees.
pub const BUILTIN_EXCLUDES: &[&str] = &[
    "**/package-lock.json",
    "**/yarn.lock",
    "**/pnpm-lock.yaml",
    "**/Cargo.lock",
    "**/go.sum",
    "**/poetry.lock",
    "**/Pipfile.lock",
    "**/Gemfile.lock",
    "**/composer.lock",
    "**/*.lock",
    "**/*.min.js",
    "**/*.min.css",
    "**/*.map",
    "**/node_modules",
    "**/vendor",
];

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
    #[serde(default, rename = "match")]
    mode: Mode,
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
    #[serde(default)]
    allow_chains: bool,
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
        let src = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let mut c = Self::parse(&src).with_context(|| path.display().to_string())?;
        c.path = Some(path.to_path_buf());
        Ok(c)
    }

    /// Parses a config from TOML text.
    ///
    /// # Errors
    ///
    /// Fails on invalid TOML, unknown kinds, an empty or malformed `words` list, a word renamed
    /// twice, two words renamed to one, a chain or swap without `allow_chains`, or an invalid glob.
    pub fn parse(src: &str) -> anyhow::Result<Self> {
        let raw: Raw = toml::from_str(src)?;
        anyhow::ensure!(
            !raw.words.is_empty(),
            "`words` must have at least one entry"
        );
        let mut pairs = Vec::new();
        for w in &raw.words {
            for s in [&w.from, &w.to] {
                let ok = !s.trim().is_empty()
                    && s.split(' ')
                        .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric()));
                anyhow::ensure!(
                    ok,
                    "word {s:?} must be ASCII alphanumeric words separated by single spaces"
                );
            }
            pairs.push(Pair::new(&w.from, &w.to));
        }
        for (i, a) in pairs.iter().enumerate() {
            for b in pairs.iter().skip(i + 1) {
                let (from, to) = (a.from.join(" "), a.to.join(" "));
                anyhow::ensure!(a.from != b.from, "word {from:?} is renamed twice");
                anyhow::ensure!(
                    a.to != b.to,
                    "words {from:?} and {:?} both rename to {to:?}; `--reverse` could not undo that",
                    b.from.join(" ")
                );
            }
        }
        let chains = chains(&pairs);
        if let Some(first) = chains.first() {
            anyhow::ensure!(
                raw.allow_chains,
                "chained rename {first}: a word is both renamed and a rename target; set \
                 `allow_chains = true` to rename every word once, in one pass"
            );
        }
        let mut rules = Vec::new();
        let mut matchers = Vec::new();
        for (glob, v) in raw.files {
            let r: RawRule = v.try_into().with_context(|| format!("files.{glob:?}"))?;
            matchers.push(globset::Glob::new(&glob)?.compile_matcher());
            rules.push(Rule {
                kinds: r.kinds,
                mode: r.mode,
                verify: r.verify,
            });
        }
        let mut ex = globset::GlobSetBuilder::new();
        for g in BUILTIN_EXCLUDES
            .iter()
            .copied()
            .chain(raw.exclude.iter().map(String::as_str))
        {
            ex.add(globset::Glob::new(g).with_context(|| format!("exclude {g:?}"))?);
        }
        let exclude = ex.build()?;
        Ok(Self {
            path: None,
            pairs,
            chains,
            keep: raw.keep.into_iter().collect(),
            rules,
            exclude,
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
    pub fn rule_for(&self, rel: &Path) -> Option<usize> {
        self.matchers.iter().position(|m| m.is_match(rel))
    }
}

/// Each link where one pair's target is another pair's source, as `a → b → c`, sorted.
fn chains(pairs: &[Pair]) -> Vec<String> {
    let mut out = Vec::new();
    for a in pairs {
        for b in pairs
            .iter()
            .filter(|b| b.from.iter().any(|w| a.to.contains(w)))
        {
            out.push(format!(
                "{} → {} → {}",
                a.from.join(" "),
                a.to.join(" "),
                b.to.join(" ")
            ));
        }
    }
    out.sort();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const EX: &str = r#"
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
        let c = Config::parse(EX).unwrap();
        assert_eq!(c.rule_for(Path::new("src/a.ts")), Some(0));
        assert_eq!(c.rule_for(Path::new("helm/x.yml")), Some(1));
        assert_eq!(c.rule_for(Path::new("README.md")), Some(2));
        assert_eq!(c.rules[0].mode, Mode::Segment);
        assert_eq!(c.rules[1].mode, Mode::Substring);
        assert!(c.keep.contains("helloWorld"));
    }
    #[test]
    fn parses_exclude() {
        let e = format!(
            "{:#}",
            Config::parse("exclude = [\"a/[\"]\n[[words]]\nfrom = \"a\"\nto = \"b\"").unwrap_err()
        );
        assert!(e.contains("a/["), "{e}");
    }
    #[test]
    fn reversed_swaps_pairs() {
        let c = Config::parse(EX).unwrap().reversed();
        assert_eq!(c.pairs, vec![Pair::new("hello", "bla")]);
    }
    #[test]
    fn rejects_bad_configs() {
        let bad = |s: &str| format!("{:#}", Config::parse(s).unwrap_err());
        assert!(bad("[[words]]\nfrom = \"bla!\"\nto = \"x\"").contains("alphanumeric"));
        assert!(
            bad("[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"*\"]\nkinds = [\"klass\"]")
                .contains("klass")
        );
        assert!(bad("").contains("words"));
    }
    #[test]
    fn dictionary_graph() {
        let parse = |words: &[(&str, &str)], allow: bool| {
            let entries: String = words
                .iter()
                .flat_map(|(from, to)| ["[[words]]\nfrom = \"", from, "\"\nto = \"", to, "\"\n"])
                .collect();
            Config::parse(&format!("allow_chains = {allow}\n{entries}"))
                .map_err(|e| format!("{e:#}"))
        };
        // one word to two targets, or two words to one target, are errors whatever the setting
        for allow in [false, true] {
            let fan_out = parse(&[("bla", "hello"), ("Bla", "cat")], allow).unwrap_err();
            assert!(fan_out.contains("\"bla\" is renamed twice"), "{fan_out}");
            let merge = parse(&[("bla", "cat"), ("hello", "cat")], allow).unwrap_err();
            assert!(
                merge.contains("\"bla\" and \"hello\" both rename to \"cat\""),
                "{merge}"
            );
        }
        let chain = [("bla", "hello"), ("hello", "cat")];
        let refused = parse(&chain, false).unwrap_err();
        assert!(
            refused.contains("bla → hello → cat") && refused.contains("allow_chains"),
            "{refused}"
        );
        assert_eq!(parse(&chain, true).unwrap().chains, ["bla → hello → cat"]);
        let swap = parse(&[("bla", "hello"), ("hello", "bla")], true).unwrap();
        assert_eq!(swap.chains, ["bla → hello → bla", "hello → bla → hello"]);
        assert_eq!(swap.reversed().chains, swap.chains);
        assert_eq!(
            parse(&[("bla", "hello")], false).unwrap().chains,
            Vec::<String>::new()
        );
    }
}
