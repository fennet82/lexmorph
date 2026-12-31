//! The supported languages: file matching, grammar and highlight query for each.

use crate::Capture;
use crate::capture::{Role, role};
use config::Kind;
use grammars::{ASTRO, DOCKERFILE, LESS, SCSS, VUE};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;
use tree_sitter::Query;

/// One supported language: how files are recognized and how they are parsed.
pub struct Spec {
    /// The language's name (`typescript`), its key in `[languages.<name>]`.
    pub name: &'static str,
    /// Builds the grammar.
    grammar: fn() -> tree_sitter::Language,
    /// The query files, concatenated.
    query_source: &'static str,
    /// Compiled on first use.
    query: OnceLock<Result<Query, String>>,
}

impl std::fmt::Debug for Spec {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Spec")
            .field("name", &self.name)
            .finish_non_exhaustive()
    }
}

/// Builds a [`Spec`]: name, grammar, query files.
macro_rules! language {
    ($name:literal, $grammar:expr, $($query:literal)+) => {
        Spec {
            name: $name,
            grammar: || $grammar.into(),
            query_source: concat!($(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/queries/", $query))),+),
            query: OnceLock::new(),
        }
    };
}

#[rustfmt::skip]
/// Order matters only for display; `[languages.<name>]` in `default.toml` says which files are which.
pub static LANGS: [Spec; 38] = [
    language!("typescript", tree_sitter_typescript::LANGUAGE_TYPESCRIPT, "ts.scm"),
    language!("tsx", tree_sitter_typescript::LANGUAGE_TSX, "ts.scm" "jsx.scm"),
    language!("javascript", tree_sitter_javascript::LANGUAGE, "js.scm" "jsx.scm"),
    language!("go", tree_sitter_go::LANGUAGE, "go.scm"),
    language!("rust", tree_sitter_rust::LANGUAGE, "rust.scm"),
    language!("java", tree_sitter_java::LANGUAGE, "java.scm"),
    language!("csharp", tree_sitter_c_sharp::LANGUAGE, "csharp.scm"),
    language!("python", tree_sitter_python::LANGUAGE, "python.scm"),
    language!("yaml", tree_sitter_yaml::LANGUAGE, "yaml.scm"),
    language!("json", tree_sitter_json::LANGUAGE, "json.scm"),
    language!("toml", tree_sitter_toml_ng::LANGUAGE, "toml.scm"),
    language!("ini", tree_sitter_ini::LANGUAGE, "ini.scm"),
    language!("xml", tree_sitter_xml::LANGUAGE_XML, "xml.scm"),
    language!("dotenv", tree_sitter_bash::LANGUAGE, "dotenv.scm"),
    language!("markdown", tree_sitter_md::LANGUAGE, "markdown.scm"),
    language!("c", tree_sitter_c::LANGUAGE, "c.scm"),
    language!("cpp", tree_sitter_cpp::LANGUAGE, "cpp.scm"),
    language!("kotlin", tree_sitter_kotlin_ng::LANGUAGE, "kotlin.scm"),
    language!("swift", tree_sitter_swift::LANGUAGE, "swift.scm"),
    language!("php", tree_sitter_php::LANGUAGE_PHP, "php.scm"),
    language!("ruby", tree_sitter_ruby::LANGUAGE, "ruby.scm"),
    language!("bash", tree_sitter_bash::LANGUAGE, "bash.scm"),
    language!("hcl", tree_sitter_hcl::LANGUAGE, "hcl.scm"),
    language!("scala", tree_sitter_scala::LANGUAGE, "scala.scm"),
    language!("dart", tree_sitter_dart::LANGUAGE, "dart.scm"),
    language!("lua", tree_sitter_lua::LANGUAGE, "lua.scm"),
    language!("elixir", tree_sitter_elixir::LANGUAGE, "elixir.scm"),
    language!("html", tree_sitter_html::LANGUAGE, "html.scm"),
    language!("vue", VUE, "vue.scm"),
    language!("svelte", tree_sitter_svelte_ng::LANGUAGE, "svelte.scm"),
    language!("astro", ASTRO, "astro.scm"),
    language!("css", tree_sitter_css::LANGUAGE, "css.scm"),
    language!("scss", SCSS, "scss.scm"),
    language!("less", LESS, "less.scm"),
    language!("sql", tree_sitter_sequel::LANGUAGE, "sql.scm"),
    language!("graphql", tree_sitter_graphql::LANGUAGE, "graphql.scm"),
    language!("protobuf", tree_sitter_proto::LANGUAGE, "proto.scm"),
    language!("dockerfile", DOCKERFILE, "dockerfile.scm"),
];

/// A supported language: an entry of [`LANGS`].
#[derive(Clone, Copy)]
pub struct Language(&'static Spec);

impl PartialEq for Language {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Language {}

impl std::fmt::Debug for Language {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name)
    }
}

impl Language {
    /// Every supported language, in table order.
    pub fn all() -> impl Iterator<Item = Self> {
        LANGS.iter().map(Language)
    }

    /// By language name (`typescript`).
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::all().find(|language| language.0.name == name)
    }

    /// By a fence info string or `language` attribute: a language name or extension (`ts`, `python`).
    #[must_use]
    pub fn by_token(languages: &config::languages::Languages, token: &str) -> Option<Self> {
        config::languages::of_token(languages, token).and_then(Self::by_name)
    }

    /// The language of `path`, as the config's `[languages.<name>]` patterns recognize it.
    #[must_use]
    pub fn from_path(languages: &config::languages::Languages, path: &Path) -> Option<Self> {
        config::languages::of_path(languages, path).and_then(Self::by_name)
    }

    /// The language's static description.
    #[must_use]
    pub const fn spec(self) -> &'static Spec {
        self.0
    }

    /// The tree-sitter grammar.
    #[must_use]
    pub fn grammar(self) -> tree_sitter::Language {
        (self.0.grammar)()
    }

    /// The language's query, compiled once on first use.
    ///
    /// # Errors
    ///
    /// Only for a broken query file, which `every_language_loads` guards against.
    pub fn query(self) -> Result<&'static Query, &'static str> {
        self.0
            .query
            .get_or_init(|| {
                Query::new(&self.grammar(), self.0.query_source)
                    .map_err(|error| format!("{}: {error}", self.0.name))
            })
            .as_ref()
            .map_err(String::as_str)
    }
}

/// Kinds a language's query can produce (from its `def.*`, `text.*` and `classes` captures).
#[must_use]
pub fn kinds(language: Language) -> BTreeSet<Kind> {
    let Ok(query) = language.query() else {
        return BTreeSet::new();
    };
    query
        .capture_names()
        .iter()
        .filter_map(|name| match role(name)? {
            Role::Record(Capture::Def(kind) | Capture::Text(kind), _) => Some(kind),
            // class tokens rename stylesheet selectors
            Role::Record(Capture::Class, _) => Some(Kind::Selector),
            Role::Record(
                Capture::Name
                | Capture::Import
                | Capture::Module
                | Capture::Include
                | Capture::Skip,
                _,
            )
            | Role::Inject(_)
            | Role::InjectContent
            | Role::InjectLanguage
            | Role::External
            | Role::ExternalFrom
            | Role::Imported(_)
            | Role::Module
            | Role::Helper => None,
        })
        .collect()
}

/// Languages this one embeds; "fenced code" when the language comes from the source text.
#[must_use]
pub fn injects(language: Language) -> BTreeSet<&'static str> {
    let Ok(query) = language.query() else {
        return BTreeSet::new();
    };
    query
        .capture_names()
        .iter()
        .filter_map(|name| match role(name)? {
            Role::Inject(child) => Some(child.spec().name),
            Role::InjectContent => Some("fenced code"),
            Role::Record(..)
            | Role::InjectLanguage
            | Role::External
            | Role::ExternalFrom
            | Role::Imported(_)
            | Role::Module
            | Role::Helper => None,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_loads() {
        for language in Language::all() {
            let mut parser = tree_sitter::Parser::new();
            parser.set_language(&language.grammar()).unwrap();
            for name in language.query().unwrap().capture_names() {
                // an unknown capture, or an injection of an unknown language
                assert!(
                    role(name).is_some(),
                    "{language:?}: unknown capture @{name}"
                );
            }
        }
    }
    #[test]
    fn default_config_names_every_language() {
        let config = config::Config::parse("[[words]]\nfrom = \"a\"\nto = \"b\"\n").unwrap();
        let configured: Vec<&str> = config.languages.keys().map(String::as_str).collect();
        let mut supported: Vec<&str> = Language::all()
            .map(|language| language.spec().name)
            .collect();
        supported.sort_unstable();
        assert_eq!(configured, supported);
    }
}
