//! The supported languages: file matching, grammar and highlight query for each.

use crate::config::Kind;
use lexmorph_grammars::{ASTRO, DOCKERFILE, LESS, SCSS, VUE};
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::OnceLock;
use tree_sitter::{Language, Query};

/// One supported language: how files are recognized and how they are parsed.
pub struct Spec {
    /// The language's name (`typescript`).
    pub name: &'static str,
    /// File extensions, without the dot.
    pub exts: &'static [&'static str],
    /// Exact file names (`Gemfile`).
    pub files: &'static [&'static str],
    /// File-name prefixes (`Dockerfile.`, `.env.`).
    pub prefixes: &'static [&'static str],
    /// What a rename here changes outside the repo (wire, API, database, ...).
    pub contract: Option<&'static str>,
    /// Builds the grammar.
    language: fn() -> Language,
    /// The query files, concatenated.
    query_src: &'static str,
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
macro_rules! lang {
    ($name:literal, [$($ext:literal),*], [$($file:literal),*], [$($pre:literal),*], $contract:expr, $lang:expr, $($q:literal)+) => {
        Spec {
            name: $name,
            exts: &[$($ext),*],
            files: &[$($file),*],
            prefixes: &[$($pre),*],
            contract: $contract,
            language: || $lang.into(),
            query_src: concat!($(include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/queries/", $q))),+),
            query: OnceLock::new(),
        }
    };
}

#[rustfmt::skip]
/// Order matters only for display; lookups go by name, file name, prefix, then extension.
pub static LANGS: [Spec; 38] = [
    lang!("typescript", ["ts", "mts", "cts"], [], [], None, tree_sitter_typescript::LANGUAGE_TYPESCRIPT, "ts.scm"),
    lang!("tsx", ["tsx"], [], [], None, tree_sitter_typescript::LANGUAGE_TSX, "ts.scm" "jsx.scm"),
    lang!("javascript", ["js", "jsx", "mjs", "cjs"], [], [], None, tree_sitter_javascript::LANGUAGE, "js.scm" "jsx.scm"),
    lang!("go", ["go"], [], [], None, tree_sitter_go::LANGUAGE, "go.scm"),
    lang!("rust", ["rs"], [], [], None, tree_sitter_rust::LANGUAGE, "rust.scm"),
    lang!("java", ["java"], [], [], None, tree_sitter_java::LANGUAGE, "java.scm"),
    lang!("csharp", ["cs"], [], [], None, tree_sitter_c_sharp::LANGUAGE, "csharp.scm"),
    lang!("python", ["py"], [], [], None, tree_sitter_python::LANGUAGE, "python.scm"),
    lang!("yaml", ["yml", "yaml"], [], [], None, tree_sitter_yaml::LANGUAGE, "yaml.scm"),
    lang!("json", ["json", "jsonc"], [], [], None, tree_sitter_json::LANGUAGE, "json.scm"),
    lang!("toml", ["toml"], [], [], None, tree_sitter_toml_ng::LANGUAGE, "toml.scm"),
    lang!("ini", ["ini", "cfg"], [], [], None, tree_sitter_ini::LANGUAGE, "ini.scm"),
    lang!("xml", ["xml", "csproj", "props", "targets", "svg", "xaml"], [], [], None, tree_sitter_xml::LANGUAGE_XML, "xml.scm"),
    lang!("dotenv", [], [".env"], [".env."], None, tree_sitter_bash::LANGUAGE, "dotenv.scm"),
    lang!("markdown", ["md", "markdown"], [], [], None, tree_sitter_md::LANGUAGE, "markdown.scm"),
    lang!("c", ["c"], [], [], None, tree_sitter_c::LANGUAGE, "c.scm"),
    lang!("cpp", ["cc", "cpp", "cxx", "hpp", "hh", "hxx", "h"], [], [], None, tree_sitter_cpp::LANGUAGE, "cpp.scm"),
    lang!("kotlin", ["kt", "kts"], [], [], None, tree_sitter_kotlin_ng::LANGUAGE, "kotlin.scm"),
    lang!("swift", ["swift"], [], [], None, tree_sitter_swift::LANGUAGE, "swift.scm"),
    lang!("php", ["php"], [], [], None, tree_sitter_php::LANGUAGE_PHP, "php.scm"),
    lang!("ruby", ["rb", "rake"], ["Gemfile", "Rakefile"], [], None, tree_sitter_ruby::LANGUAGE, "ruby.scm"),
    lang!("bash", ["sh", "bash", "zsh"], [], [], None, tree_sitter_bash::LANGUAGE, "bash.scm"),
    lang!("hcl", ["tf", "tfvars", "hcl"], [], [], Some("infrastructure state"), tree_sitter_hcl::LANGUAGE, "hcl.scm"),
    lang!("scala", ["scala", "sc"], [], [], None, tree_sitter_scala::LANGUAGE, "scala.scm"),
    lang!("dart", ["dart"], [], [], None, tree_sitter_dart::LANGUAGE, "dart.scm"),
    lang!("lua", ["lua"], [], [], None, tree_sitter_lua::LANGUAGE, "lua.scm"),
    lang!("elixir", ["ex", "exs"], [], [], None, tree_sitter_elixir::LANGUAGE, "elixir.scm"),
    lang!("html", ["html", "htm"], [], [], None, tree_sitter_html::LANGUAGE, "html.scm"),
    lang!("vue", ["vue"], [], [], None, VUE, "vue.scm"),
    lang!("svelte", ["svelte"], [], [], None, tree_sitter_svelte_ng::LANGUAGE, "svelte.scm"),
    lang!("astro", ["astro"], [], [], None, ASTRO, "astro.scm"),
    lang!("css", ["css"], [], [], None, tree_sitter_css::LANGUAGE, "css.scm"),
    lang!("scss", ["scss"], [], [], None, SCSS, "scss.scm"),
    lang!("less", ["less"], [], [], None, LESS, "less.scm"),
    lang!("sql", ["sql"], [], [], Some("database schema"), tree_sitter_sequel::LANGUAGE, "sql.scm"),
    lang!("graphql", ["graphql", "gql"], [], [], Some("API"), tree_sitter_graphql::LANGUAGE, "graphql.scm"),
    lang!("protobuf", ["proto"], [], [], Some("wire"), tree_sitter_proto::LANGUAGE, "proto.scm"),
    lang!("dockerfile", ["dockerfile"], ["Dockerfile"], ["Dockerfile."], None, DOCKERFILE, "dockerfile.scm"),
];

/// A supported language: an entry of [`LANGS`].
#[derive(Clone, Copy)]
pub struct Lang(&'static Spec);

impl PartialEq for Lang {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self.0, other.0)
    }
}

impl Eq for Lang {}

impl std::fmt::Debug for Lang {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.0.name)
    }
}

impl Lang {
    /// Every supported language, in table order.
    pub fn all() -> impl Iterator<Item = Self> {
        LANGS.iter().map(Lang)
    }

    /// By language name (`typescript`).
    #[must_use]
    pub fn by_name(name: &str) -> Option<Self> {
        Self::all().find(|l| l.0.name == name)
    }

    /// By a fence info string or `lang` attribute: a language name or extension (`ts`, `python`).
    #[must_use]
    pub fn by_token(token: &str) -> Option<Self> {
        let t = token.trim().to_ascii_lowercase();
        let hit = |l: &Spec| l.name == t || l.exts.contains(&t.as_str());
        Self::all().find(|l| hit(l.0))
    }

    /// Exact file name first, then file-name prefix, then extension.
    #[must_use]
    pub fn from_path(p: &Path) -> Option<Self> {
        let name = p.file_name()?.to_str()?;
        let find = |hit: &dyn Fn(&Spec) -> bool| Self::all().find(|l| hit(l.0));
        find(&|s| s.files.contains(&name))
            .or_else(|| find(&|s| s.prefixes.iter().any(|pre| name.starts_with(pre))))
            .or_else(|| {
                let ext = p.extension()?.to_str()?;
                find(&|s| s.exts.contains(&ext))
            })
    }

    /// The language's static description.
    #[must_use]
    pub const fn spec(self) -> &'static Spec {
        self.0
    }

    /// The tree-sitter grammar.
    #[must_use]
    pub fn language(self) -> Language {
        (self.0.language)()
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
                Query::new(&self.language(), self.0.query_src)
                    .map_err(|e| format!("{}: {e}", self.0.name))
            })
            .as_ref()
            .map_err(String::as_str)
    }
}

/// Kinds a language's query can produce (from its `def.*` / `text.*` captures).
pub fn kinds(lang: Lang) -> BTreeSet<Kind> {
    let Ok(q) = lang.query() else {
        return BTreeSet::new();
    };
    q.capture_names()
        .iter()
        .filter_map(|c| match *c {
            "classes" => Some("selector"), // class tokens rename stylesheet selectors
            c => c.strip_prefix("def.").or_else(|| c.strip_prefix("text.")),
        })
        .filter_map(Kind::parse)
        .collect()
}

/// Languages this one embeds; "fenced code" when the language comes from the source text.
#[must_use]
pub fn injects(lang: Lang) -> BTreeSet<&'static str> {
    let Ok(q) = lang.query() else {
        return BTreeSet::new();
    };
    q.capture_names()
        .iter()
        .filter_map(|c| match c.strip_prefix("inject.")? {
            "lang" => None,
            "content" => Some("fenced code"),
            n => Some(n),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_language_loads() {
        use crate::core::capture::{cap_of, is_directive};
        for l in Lang::all() {
            let mut p = tree_sitter::Parser::new();
            p.set_language(&l.language()).unwrap();
            for name in l.query().unwrap().capture_names() {
                assert!(
                    cap_of(name).is_some() || is_directive(name),
                    "{l:?}: unknown capture @{name}"
                );
                if let Some(child) = name.strip_prefix("inject.") {
                    let known =
                        matches!(child, "content" | "lang") || Lang::by_name(child).is_some();
                    assert!(known, "{l:?} injects unknown language {child}");
                }
            }
        }
    }
    #[test]
    fn from_path_by_name() {
        let name = |p: &str| Lang::from_path(Path::new(p)).map(|l| l.spec().name);
        assert_eq!(name("a/b.tsx"), Some("tsx"));
        assert_eq!(name("x.unknown"), None);
        assert_eq!(name(".env"), Some("dotenv"));
        assert_eq!(name("app/.env.production"), Some("dotenv"));
        assert_eq!(name("Gemfile"), Some("ruby"));
        assert_eq!(name("Dockerfile"), Some("dockerfile"));
        assert_eq!(name("docker/Dockerfile.prod"), Some("dockerfile"));
    }
}
