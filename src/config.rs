use crate::words::{Mode, Pair};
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
    File,
    Folder,
}

impl Kind {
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
            Kind::File => "file",
            Kind::Folder => "folder",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Rule {
    #[allow(dead_code)] // read by tests; the glob text as written in the config
    pub glob: String,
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
    matchers: Vec<globset::GlobMatcher>,
}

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
    words: Vec<RawWord>,
    #[serde(default)]
    files: toml::Table,
}

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Config> {
        let src = std::fs::read_to_string(path)
            .map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        let mut c =
            Config::parse(&src).map_err(|e| anyhow::anyhow!("{}: {e:#}", path.display()))?;
        c.path = Some(path.to_path_buf());
        Ok(c)
    }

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
            let r: RawRule = v
                .try_into()
                .map_err(|e| anyhow::anyhow!("files.{glob:?}: {e}"))?;
            matchers.push(globset::Glob::new(&glob)?.compile_matcher());
            rules.push(Rule {
                glob,
                kinds: r.kinds,
                mode: r.mode,
                verify: r.verify,
            });
        }
        Ok(Config {
            path: None,
            pairs,
            keep: raw.keep.into_iter().collect(),
            rules,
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
        assert_eq!(
            c.rules.iter().map(|r| r.glob.as_str()).collect::<Vec<_>>(),
            ["**/*.{ts,js}", "helm/**/*.yml", "**/*"]
        );
        assert_eq!(c.rule_for(Path::new("src/a.ts")), Some(0));
        assert_eq!(c.rule_for(Path::new("helm/x.yml")), Some(1));
        assert_eq!(c.rule_for(Path::new("README.md")), Some(2));
        assert_eq!(c.rules[0].mode, Mode::Segment);
        assert_eq!(c.rules[1].mode, Mode::Substring);
        assert!(c.keep.contains("helloWorld"));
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
