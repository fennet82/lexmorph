//! Config files as written, and merging the ones a config extends.

use crate::Kind;
use crate::languages::{self, Languages};
use anyhow::Context;
use indexmap::IndexMap;
use serde::Deserialize;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};
use words::{Mode, Pair};

/// The defaults every config builds on, shipped as `default.toml`.
const DEFAULTS: &str = include_str!("../default.toml");

/// One config file as written: `default.toml`, an extended file or the user's own.
#[derive(Debug, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub(crate) struct Layer {
    /// `extends`: config files this one builds on, relative to it.
    extends: Vec<String>,
    /// `keep`.
    pub(crate) keep: Vec<String>,
    /// `exclude`.
    pub(crate) exclude: Vec<String>,
    /// `allow_chains`.
    pub(crate) allow_chains: Option<bool>,
    /// `match`, for rules that do not set it.
    #[serde(rename = "match")]
    pub(crate) mode: Option<Mode>,
    /// `max_injection_depth`.
    pub(crate) max_injection_depth: Option<usize>,
    /// `[languages.<name>]`.
    pub(crate) languages: Languages,
    /// `[[words]]`.
    pub(crate) words: Vec<RawWord>,
    /// `[files."glob"]` tables, in file order.
    pub(crate) files: IndexMap<String, RawRule>,
}

/// A `[[words]]` entry as written.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawWord {
    /// The word to replace.
    pub(crate) from: String,
    /// Its replacement.
    pub(crate) to: String,
    /// The file it is written in.
    #[serde(skip)]
    source: PathBuf,
}

impl RawWord {
    /// The entry as a word pair.
    pub(crate) fn pair(&self) -> Pair {
        Pair::new(&self.from, &self.to)
    }

    /// The file it is written in, as ` (path)` for an error message.
    pub(crate) fn origin(&self) -> String {
        if self.source.as_os_str().is_empty() {
            return String::new();
        }
        format!(" ({})", self.source.display())
    }
}

/// `path` as a `path: ` prefix for an error message; nothing for text that is not from a file.
pub(crate) fn prefix(path: Option<&PathBuf>) -> String {
    path.filter(|path| !path.as_os_str().is_empty())
        .map_or_default(|path| format!("{}: ", path.display()))
}

/// A `[files."glob"]` table as written.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawRule {
    /// `kinds`.
    pub(crate) kinds: Option<BTreeSet<Kind>>,
    /// `match`.
    #[serde(rename = "match")]
    pub(crate) mode: Option<Mode>,
    /// `verify`.
    pub(crate) verify: Option<String>,
    /// The files that set any part of it, nearest first.
    #[serde(skip)]
    pub(crate) sources: Vec<PathBuf>,
}

impl RawRule {
    /// This rule over `base`, the same glob in a farther file: each key it sets wins.
    fn over(self, base: Self) -> Self {
        Self {
            kinds: self.kinds.or(base.kinds),
            mode: self.mode.or(base.mode),
            verify: self.verify.or(base.verify),
            sources: [self.sources, base.sources].concat(),
        }
    }
}

impl Layer {
    /// `default.toml`.
    pub(crate) fn defaults() -> anyhow::Result<Self> {
        toml::from_str(DEFAULTS).context("default.toml")
    }

    /// This layer over `base`, a farther one: lists add up, and any other key it sets wins.
    fn over(self, mut base: Self) -> anyhow::Result<Self> {
        languages::merge(&mut base.languages, self.languages)?;
        base.words.retain(|word| {
            !self
                .words
                .iter()
                .any(|own| own.pair().from == word.pair().from)
        });
        Ok(Self {
            extends: self.extends,
            keep: [base.keep, self.keep].concat(),
            exclude: [base.exclude, self.exclude].concat(),
            allow_chains: self.allow_chains.or(base.allow_chains),
            mode: self.mode.or(base.mode),
            max_injection_depth: self.max_injection_depth.or(base.max_injection_depth),
            languages: base.languages,
            words: base.words.into_iter().chain(self.words).collect(),
            files: rules_over(self.files, base.files),
        })
    }
}

/// `own` rules over `base` ones: a repeated glob keeps its place in `base`.
///
/// A new one goes right after the own rule before it, or first: both files' orders are kept.
fn rules_over(
    own: IndexMap<String, RawRule>,
    mut base: IndexMap<String, RawRule>,
) -> IndexMap<String, RawRule> {
    let mut place = 0;
    for (glob, rule) in own {
        if let Some((index, _, inherited)) = base.get_full_mut(&glob) {
            let farther = std::mem::take(inherited);
            *inherited = rule.over(farther);
            place = index;
        } else {
            base.shift_insert(place, glob, rule);
        }
        place += 1;
    }
    base
}

/// The config files of one run, farthest first; each is read once, however often it is extended.
#[derive(Debug, Default)]
pub(crate) struct Files {
    /// The files read, with the path each is shown as.
    layers: Vec<(PathBuf, Layer)>,
    /// The canonical paths of the files read.
    seen: Vec<PathBuf>,
    /// The files being read, from the main one down to the current one.
    open: Vec<(PathBuf, PathBuf)>,
}

impl Files {
    /// The files read, the main one last.
    pub(crate) fn sources(&self) -> Vec<PathBuf> {
        self.layers.iter().map(|(path, _)| path.clone()).collect()
    }

    /// Reads the config at `path`, after the files it extends.
    pub(crate) fn read(&mut self, path: &Path) -> anyhow::Result<()> {
        // `./../shared/a.toml` reads better without the `./`
        let path: PathBuf = path
            .components()
            .filter(|component| *component != Component::CurDir)
            .collect();
        let shown = || path.display().to_string();
        let canonical = path.canonicalize().with_context(shown)?;
        anyhow::ensure!(
            !canonical.is_dir(),
            "{}: is a folder; name the .toml file",
            path.display()
        );
        if self.open.iter().any(|(open, _)| *open == canonical) {
            let chain: Vec<String> = self
                .open
                .iter()
                .map(|(_, open)| open)
                .chain([&path])
                .map(|open| open.display().to_string())
                .collect();
            anyhow::bail!("extends cycle: {}", chain.join(" → "));
        }
        if self.seen.contains(&canonical) {
            return Ok(());
        }
        let source = std::fs::read_to_string(&path).with_context(shown)?;
        self.seen.push(canonical.clone());
        self.open.push((canonical, path.clone()));
        self.add(&source, &path).with_context(shown)?;
        self.open.pop();
        Ok(())
    }

    /// Adds the config text `source`, written in `path`, after the files it extends.
    pub(crate) fn add(&mut self, source: &str, path: &Path) -> anyhow::Result<()> {
        let mut layer: Layer = toml::from_str(source)?;
        for word in &mut layer.words {
            word.source = path.to_path_buf();
        }
        for rule in layer.files.values_mut() {
            rule.sources = vec![path.to_path_buf()];
        }
        let folder = path.parent().unwrap_or_else(|| Path::new(""));
        for base in std::mem::take(&mut layer.extends) {
            let context = || format!("extends {base:?}");
            anyhow::ensure!(
                !base.contains("://"),
                "extends {base:?}: only local files are supported"
            );
            self.read(&folder.join(&base)).with_context(context)?;
        }
        self.layers.push((path.to_path_buf(), layer));
        Ok(())
    }

    /// Every file merged over `default.toml`, nearer files winning.
    pub(crate) fn merge(self) -> anyhow::Result<Layer> {
        self.layers
            .into_iter()
            .try_fold(Layer::defaults()?, |base, (path, layer)| {
                layer.over(base).with_context(|| path.display().to_string())
            })
    }
}
