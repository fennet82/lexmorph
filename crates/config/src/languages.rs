//! Which language a file is in: the `[languages.<name>]` tables of `default.toml` and the config.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

/// How one language's files are recognized, and what renaming in them reaches.
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Patterns {
    /// File extensions, without the dot.
    #[serde(default)]
    pub extensions: Vec<String>,
    /// Exact file names (`Gemfile`).
    #[serde(default)]
    pub files: Vec<String>,
    /// File-name prefixes (`Dockerfile.`, `.env.`).
    #[serde(default)]
    pub prefixes: Vec<String>,
    /// What a rename here changes outside the repository (wire, API, database, ...).
    pub contract: Option<String>,
}

/// Every language's patterns, by language name.
pub type Languages = BTreeMap<String, Patterns>;

/// Adds the config's `[languages.<name>]` patterns to the defaults.
///
/// # Errors
///
/// Fails on a language lexmorph does not support, or a pattern two languages claim.
pub fn merge(defaults: &mut Languages, extra: Languages) -> anyhow::Result<()> {
    for (name, patterns) in extra {
        let Some(known) = defaults.get_mut(&name) else {
            anyhow::bail!(
                "languages.{name:?}: not a supported language (see `lexmorph languages`)"
            );
        };
        known.extensions.extend(patterns.extensions);
        known.files.extend(patterns.files);
        known.prefixes.extend(patterns.prefixes);
        if patterns.contract.is_some() {
            known.contract = patterns.contract;
        }
    }
    let mut owners: BTreeMap<String, &str> = BTreeMap::new();
    for (name, patterns) in defaults.iter() {
        let claimed = patterns
            .extensions
            .iter()
            .map(|extension| format!(".{extension}"))
            .chain(patterns.files.iter().cloned())
            .chain(patterns.prefixes.iter().map(|prefix| format!("{prefix}*")));
        for pattern in claimed {
            if let Some(other) = owners.insert(pattern.clone(), name)
                && other != name
            {
                anyhow::bail!("{pattern:?} is claimed by both {other} and {name}");
            }
        }
    }
    Ok(())
}

/// The language of `path`: exact file name first, then file-name prefix, then extension.
#[must_use]
pub fn of_path<'a>(languages: &'a Languages, path: &Path) -> Option<&'a str> {
    let name = path.file_name()?.to_str()?;
    let find = |hit: &dyn Fn(&Patterns) -> bool| {
        languages
            .iter()
            .find(|(_, patterns)| hit(patterns))
            .map(|(language, _)| language.as_str())
    };
    find(&|patterns| patterns.files.iter().any(|file| file == name))
        .or_else(|| {
            find(&|patterns| {
                patterns
                    .prefixes
                    .iter()
                    .any(|prefix| name.starts_with(prefix.as_str()))
            })
        })
        .or_else(|| {
            let extension = path.extension()?.to_str()?;
            find(&|patterns| patterns.extensions.iter().any(|known| known == extension))
        })
}

/// The language a fence info string or `language` attribute names (`ts`, `python`).
#[must_use]
pub fn of_token<'a>(languages: &'a Languages, token: &str) -> Option<&'a str> {
    let lowered = token.trim().to_ascii_lowercase();
    languages
        .iter()
        .find(|(name, patterns)| **name == lowered || patterns.extensions.contains(&lowered))
        .map(|(name, _)| name.as_str())
}

/// What a rename in `path` changes outside the repository, if its language says.
#[must_use]
pub fn contract<'a>(languages: &'a Languages, path: &Path) -> Option<&'a str> {
    let language = of_path(languages, path)?;
    languages.get(language)?.contract.as_deref()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Config;

    fn config(extra: &str) -> anyhow::Result<Config> {
        Config::parse(&format!("{extra}\n[[words]]\nfrom = \"a\"\nto = \"b\"\n"))
    }

    #[test]
    fn files_resolve_by_name_then_prefix_then_extension() {
        let languages = config("").unwrap().languages;
        let cases = [
            ("a/b.tsx", Some("tsx")),
            ("x.unknown", None),
            (".env", Some("dotenv")),
            ("app/.env.production", Some("dotenv")),
            ("Gemfile", Some("ruby")),
            ("Dockerfile", Some("dockerfile")),
            ("docker/Dockerfile.prod", Some("dockerfile")),
        ];
        for (path, expected) in cases {
            assert_eq!(of_path(&languages, Path::new(path)), expected, "{path}");
        }
        assert_eq!(of_token(&languages, " TS "), Some("typescript"));
        assert_eq!(
            contract(&languages, Path::new("db/schema.sql")),
            Some("database schema")
        );
    }

    #[test]
    fn a_config_adds_patterns_to_known_languages_only() {
        let extended = config("[languages.typescript]\nextensions = [\"tsm\"]").unwrap();
        assert_eq!(
            of_path(&extended.languages, Path::new("a.tsm")),
            Some("typescript")
        );
        assert_eq!(
            of_path(&extended.languages, Path::new("a.ts")),
            Some("typescript")
        );
        let repeated = config("[languages.typescript]\nextensions = [\"ts\"]").unwrap();
        assert_eq!(
            of_path(&repeated.languages, Path::new("a.ts")),
            Some("typescript")
        );
        let unknown = config("[languages.cobol]\nextensions = [\"cob\"]").unwrap_err();
        assert!(
            format!("{unknown:#}").contains("not a supported language"),
            "{unknown:#}"
        );
        let clash = config("[languages.c]\nextensions = [\"h\"]").unwrap_err();
        assert!(
            format!("{clash:#}").contains("claimed by both"),
            "{clash:#}"
        );
    }
}
