use crate::config::Kind;
use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{LazyLock, OnceLock};
use tree_sitter::{Language, Query};

/// One supported language: how files are recognized and how they are parsed.
pub struct LangSpec {
    pub name: &'static str,
    pub exts: &'static [&'static str],
    /// exact file names (`Gemfile`)
    pub files: &'static [&'static str],
    /// file-name prefixes (`Dockerfile.`, `.env.`)
    pub prefixes: &'static [&'static str],
    /// renames here change an external contract (wire, API, database, ...)
    pub contract: Option<&'static str>,
    language: fn() -> Language,
    query_src: &'static str,
}

macro_rules! lang {
    ($name:literal, [$($ext:literal),*], [$($file:literal),*], [$($pre:literal),*], $contract:expr, $lang:expr, $($q:literal)+) => {
        LangSpec {
            name: $name,
            exts: &[$($ext),*],
            files: &[$($file),*],
            prefixes: &[$($pre),*],
            contract: $contract,
            language: || $lang.into(),
            query_src: concat!($(include_str!(concat!("../queries/", $q))),+),
        }
    };
}

#[rustfmt::skip]
pub static LANGS: &[LangSpec] = &[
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

// grammars compiled by build.rs from grammars/
unsafe extern "C" {
    fn tree_sitter_scss() -> *const ();
    fn tree_sitter_less() -> *const ();
    fn tree_sitter_dockerfile() -> *const ();
    fn tree_sitter_vue() -> *const ();
    fn tree_sitter_astro() -> *const ();
}
const SCSS: tree_sitter_language::LanguageFn =
    unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_scss) };
const LESS: tree_sitter_language::LanguageFn =
    unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_less) };
const VUE: tree_sitter_language::LanguageFn =
    unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_vue) };
const ASTRO: tree_sitter_language::LanguageFn =
    unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_astro) };
const DOCKERFILE: tree_sitter_language::LanguageFn =
    unsafe { tree_sitter_language::LanguageFn::from_raw(tree_sitter_dockerfile) };

static QUERIES: LazyLock<Vec<OnceLock<Query>>> =
    LazyLock::new(|| LANGS.iter().map(|_| OnceLock::new()).collect());

/// Index into [`LANGS`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Lang(pub usize);

impl Lang {
    /// By language name (`typescript`). Panics on a name no `LANGS` entry has: queries name them.
    pub fn by_name(name: &str) -> Lang {
        let i = LANGS.iter().position(|l| l.name == name);
        Lang(i.unwrap_or_else(|| panic!("query injects unknown language {name:?}")))
    }

    /// By a fence info string or `lang` attribute: a language name or extension (`ts`, `python`).
    pub fn by_token(token: &str) -> Option<Lang> {
        let t = token.trim().to_ascii_lowercase();
        let hit = |l: &LangSpec| l.name == t || l.exts.contains(&t.as_str());
        LANGS.iter().position(hit).map(Lang)
    }

    /// Exact file name first, then file-name prefix, then extension.
    pub fn from_path(p: &Path) -> Option<Lang> {
        let name = p.file_name()?.to_str()?;
        let find = |hit: &dyn Fn(&LangSpec) -> bool| LANGS.iter().position(hit).map(Lang);
        find(&|s| s.files.contains(&name))
            .or_else(|| find(&|s| s.prefixes.iter().any(|pre| name.starts_with(pre))))
            .or_else(|| {
                let ext = p.extension()?.to_str()?;
                find(&|s| s.exts.contains(&ext))
            })
    }

    pub fn spec(self) -> &'static LangSpec {
        &LANGS[self.0]
    }

    pub fn language(self) -> Language {
        (self.spec().language)()
    }

    /// Compiled once per language, on first use.
    pub fn query(self) -> &'static Query {
        QUERIES[self.0].get_or_init(|| {
            Query::new(&self.language(), self.spec().query_src)
                .unwrap_or_else(|e| panic!("queries for {}: {e}", self.spec().name))
        })
    }
}

/// Kinds a language's query can produce (from its `def.*` / `text.*` captures).
pub fn kinds(lang: Lang) -> BTreeSet<Kind> {
    lang.query()
        .capture_names()
        .iter()
        .filter_map(|c| match *c {
            "classes" => Some("selector"), // class tokens rename stylesheet selectors
            c => c.strip_prefix("def.").or_else(|| c.strip_prefix("text.")),
        })
        .filter_map(Kind::parse)
        .collect()
}

/// Languages this one embeds; "fenced code" when the language comes from the source text.
pub fn injects(lang: Lang) -> BTreeSet<&'static str> {
    lang.query()
        .capture_names()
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
        for (i, spec) in LANGS.iter().enumerate() {
            let mut p = tree_sitter::Parser::new();
            p.set_language(&Lang(i).language())
                .unwrap_or_else(|e| panic!("{}: {e}", spec.name));
            let _ = Lang(i).query();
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
