//! The `lexmorph.toml` model: words, kinds, per-glob rules and excludes, parsed and validated once.

use crate::core::words::{Mode, Pair};
use anyhow::Context;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Function,
    Type,
    Variable,
    Parameter,
    Field,
    Label,
    String,
    Comment,
    Text,
    Selector,
    File,
    Folder,
}

impl Kind {
    pub fn parse(s: &str) -> Option<Kind> {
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

    pub fn as_str(self) -> &'static str {
        match self {
            Kind::Function => "function",
            Kind::Type => "type",
            Kind::Variable => "variable",
            Kind::Parameter => "parameter",
            Kind::Field => "field",
            Kind::Label => "label",
            Kind::String => "string",
            Kind::Comment => "comment",
            Kind::Text => "text",
            Kind::Selector => "selector",
            Kind::File => "file",
            Kind::Folder => "folder",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Rule {
    pub kinds: BTreeSet<Kind>,
    pub mode: Mode,
    pub verify: Option<String>,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub path: Option<PathBuf>,
    pub pairs: Vec<Pair>,
    pub keep: HashSet<String>,
    pub rules: Vec<Rule>,
    /// built-in excludes plus the config's `exclude`
    pub exclude: globset::GlobSet,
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

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawWord {
    from: String,
    to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRule {
    #[serde(default)]
    kinds: BTreeSet<Kind>,
    #[serde(default, rename = "match")]
    mode: Mode,
    verify: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Raw {
    #[serde(default)]
    keep: Vec<String>,
    #[serde(default)]
    exclude: Vec<String>,
    words: Vec<RawWord>,
    #[serde(default)]
    files: toml::Table,
}

impl Config {
    /// Reads and parses the config at `path`.
    ///
    /// # Errors
    ///
    /// Fails when the file cannot be read or is not a valid config (see [`Config::parse`]).
    pub fn load(path: &Path) -> anyhow::Result<Config> {
        let src = std::fs::read_to_string(path).with_context(|| path.display().to_string())?;
        let mut c = Config::parse(&src).with_context(|| path.display().to_string())?;
        c.path = Some(path.to_path_buf());
        Ok(c)
    }

    /// Parses a config from TOML text.
    ///
    /// # Errors
    ///
    /// Fails on invalid TOML, unknown kinds, an empty or malformed `words` list, a word on both
    /// sides, or an invalid glob.
    pub fn parse(src: &str) -> anyhow::Result<Config> {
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
        let from: HashSet<&String> = pairs.iter().flat_map(|p| &p.from).collect();
        if let Some(w) = pairs.iter().flat_map(|p| &p.to).find(|w| from.contains(w)) {
            anyhow::bail!("word {w:?} appears on both the `from` and `to` side");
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
        Ok(Config {
            path: None,
            pairs,
            keep: raw.keep.into_iter().collect(),
            rules,
            exclude,
            matchers,
        })
    }

    pub fn reversed(&self) -> Config {
        Config {
            pairs: self.pairs.iter().map(Pair::reversed).collect(),
            ..self.clone()
        }
    }

    /// Index of the first rule whose glob matches the root-relative path.
    pub fn rule_for(&self, rel: &Path) -> Option<usize> {
        self.matchers.iter().position(|m| m.is_match(rel))
    }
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
        assert!(bad("[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[[words]]\nfrom = \"hello\"\nto = \"hi\"").contains("both"));
        assert!(
            bad("[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"*\"]\nkinds = [\"klass\"]")
                .contains("klass")
        );
        assert!(bad("").contains("words"));
    }
}
