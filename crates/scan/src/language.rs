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
    /// The language's name (`typescript`).
    pub name: &'static str,
    /// File extensions, without the dot.
    pub extensions: &'static [&'static str],
    /// Exact file names (`Gemfile`).
    pub files: &'static [&'static str],
    /// File-name prefixes (`Dockerfile.`, `.env.`).
    pub prefixes: &'static [&'static str],
    /// What a rename here changes outside the repo (wire, API, database, ...).
    pub contract: Option<&'static str>,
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

/// Builds a [`Spec`]: name, extensions, file names, prefixes, contract, grammar, query files.
macro_rules! language {
    ($name:literal, [$($extension:literal),*], [$($file:literal),*], [$($prefix:literal),*], $contract:expr, $grammar:expr, $($query:literal)+) => {
        Spec {
            name: $name,
            extensions: &[$($extension),*],
            files: &[$($file),*],
            prefixes: &[$($prefix),*],
            contract: $contract,
            grammar: || $grammar.into(),
            query_source: concat!($(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/queries/", $query))),+),
            query: OnceLock::new(),
        }
    };
}

#[rustfmt::skip]
/// Order matters only for display; lookups go by name, file name, prefix, then extension.
pub static LANGS: [Spec; 38] = [
    language!("typescript", ["ts", "mts", "cts"], [], [], None, tree_sitter_typescript::LANGUAGE_TYPESCRIPT, "ts.scm"),
    language!("tsx", ["tsx"], [], [], None, tree_sitter_typescript::LANGUAGE_TSX, "ts.scm" "jsx.scm"),
    language!("javascript", ["js", "jsx", "mjs", "cjs"], [], [], None, tree_sitter_javascript::LANGUAGE, "js.scm" "jsx.scm"),
    language!("go", ["go"], [], [], None, tree_sitter_go::LANGUAGE, "go.scm"),
    language!("rust", ["rs"], [], [], None, tree_sitter_rust::LANGUAGE, "rust.scm"),
    language!("java", ["java"], [], [], None, tree_sitter_java::LANGUAGE, "java.scm"),
    language!("csharp", ["cs"], [], [], None, tree_sitter_c_sharp::LANGUAGE, "csharp.scm"),
    language!("python", ["py"], [], [], None, tree_sitter_python::LANGUAGE, "python.scm"),
    language!("yaml", ["yml", "yaml"], [], [], None, tree_sitter_yaml::LANGUAGE, "yaml.scm"),
    language!("json", ["json", "jsonc"], [], [], None, tree_sitter_json::LANGUAGE, "json.scm"),
    language!("toml", ["toml"], [], [], None, tree_sitter_toml_ng::LANGUAGE, "toml.scm"),
    language!("ini", ["ini", "cfg"], [], [], None, tree_sitter_ini::LANGUAGE, "ini.scm"),
    language!("xml", ["xml", "csproj", "props", "targets", "svg", "xaml"], [], [], None, tree_sitter_xml::LANGUAGE_XML, "xml.scm"),
    language!("dotenv", [], [".env"], [".env."], None, tree_sitter_bash::LANGUAGE, "dotenv.scm"),
    language!("markdown", ["md", "markdown"], [], [], None, tree_sitter_md::LANGUAGE, "markdown.scm"),
    language!("c", ["c"], [], [], None, tree_sitter_c::LANGUAGE, "c.scm"),
    language!("cpp", ["cc", "cpp", "cxx", "hpp", "hh", "hxx", "h"], [], [], None, tree_sitter_cpp::LANGUAGE, "cpp.scm"),
    language!("kotlin", ["kt", "kts"], [], [], None, tree_sitter_kotlin_ng::LANGUAGE, "kotlin.scm"),
    language!("swift", ["swift"], [], [], None, tree_sitter_swift::LANGUAGE, "swift.scm"),
    language!("php", ["php"], [], [], None, tree_sitter_php::LANGUAGE_PHP, "php.scm"),
    language!("ruby", ["rb", "rake"], ["Gemfile", "Rakefile"], [], None, tree_sitter_ruby::LANGUAGE, "ruby.scm"),
    language!("bash", ["sh", "bash", "zsh"], [], [], None, tree_sitter_bash::LANGUAGE, "bash.scm"),
    language!("hcl", ["tf", "tfvars", "hcl"], [], [], Some("infrastructure state"), tree_sitter_hcl::LANGUAGE, "hcl.scm"),
    language!("scala", ["scala", "sc"], [], [], None, tree_sitter_scala::LANGUAGE, "scala.scm"),
    language!("dart", ["dart"], [], [], None, tree_sitter_dart::LANGUAGE, "dart.scm"),
    language!("lua", ["lua"], [], [], None, tree_sitter_lua::LANGUAGE, "lua.scm"),
    language!("elixir", ["ex", "exs"], [], [], None, tree_sitter_elixir::LANGUAGE, "elixir.scm"),
    language!("html", ["html", "htm"], [], [], None, tree_sitter_html::LANGUAGE, "html.scm"),
    language!("vue", ["vue"], [], [], None, VUE, "vue.scm"),
    language!("svelte", ["svelte"], [], [], None, tree_sitter_svelte_ng::LANGUAGE, "svelte.scm"),
    language!("astro", ["astro"], [], [], None, ASTRO, "astro.scm"),
    language!("css", ["css"], [], [], None, tree_sitter_css::LANGUAGE, "css.scm"),
    language!("scss", ["scss"], [], [], None, SCSS, "scss.scm"),
    language!("less", ["less"], [], [], None, LESS, "less.scm"),
    language!("sql", ["sql"], [], [], Some("database schema"), tree_sitter_sequel::LANGUAGE, "sql.scm"),
    language!("graphql", ["graphql", "gql"], [], [], Some("API"), tree_sitter_graphql::LANGUAGE, "graphql.scm"),
    language!("protobuf", ["proto"], [], [], Some("wire"), tree_sitter_proto::LANGUAGE, "proto.scm"),
    language!("dockerfile", ["dockerfile"], ["Dockerfile"], ["Dockerfile."], None, DOCKERFILE, "dockerfile.scm"),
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
    pub fn by_token(token: &str) -> Option<Self> {
        let lowered = token.trim().to_ascii_lowercase();
        let hit = |spec: &Spec| spec.name == lowered || spec.extensions.contains(&lowered.as_str());
        Self::all().find(|spec| hit(spec.0))
    }

    /// Exact file name first, then file-name prefix, then extension.
    #[must_use]
    pub fn from_path(path: &Path) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let find = |hit: &dyn Fn(&Spec) -> bool| Self::all().find(|language| hit(language.0));
        find(&|spec| spec.files.contains(&name))
            .or_else(|| find(&|spec| spec.prefixes.iter().any(|prefix| name.starts_with(prefix))))
            .or_else(|| {
                let extension = path.extension()?.to_str()?;
                find(&|spec| spec.extensions.contains(&extension))
            })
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
            Role::Record(Capture::Name | Capture::Import | Capture::Include | Capture::Skip, _)
            | Role::Inject(_)
            | Role::InjectContent
            | Role::InjectLanguage
            | Role::External
            | Role::ExternalFrom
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
    fn from_path_by_name() {
        let name =
            |path: &str| Language::from_path(Path::new(path)).map(|language| language.spec().name);
        assert_eq!(name("a/b.tsx"), Some("tsx"));
        assert_eq!(name("x.unknown"), None);
        assert_eq!(name(".env"), Some("dotenv"));
        assert_eq!(name("app/.env.production"), Some("dotenv"));
        assert_eq!(name("Gemfile"), Some("ruby"));
        assert_eq!(name("Dockerfile"), Some("dockerfile"));
        assert_eq!(name("docker/Dockerfile.prod"), Some("dockerfile"));
    }
}
