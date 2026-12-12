use std::path::Path;
use std::sync::LazyLock;
use tree_sitter::{Language, Query};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Lang {
    Ts,
    Tsx,
    Js,
    Go,
    Rust,
    Java,
    CSharp,
    Python,
    Yaml,
}

macro_rules! query {
    ($lang:expr, $file:literal) => {{
        static Q: LazyLock<Query> = LazyLock::new(|| {
            Query::new(
                &$lang.language(),
                include_str!(concat!("../queries/", $file)),
            )
            .expect($file)
        });
        &Q
    }};
}

impl Lang {
    pub fn from_path(p: &Path) -> Option<Lang> {
        Some(match p.extension()?.to_str()? {
            "ts" | "mts" | "cts" => Lang::Ts,
            "tsx" => Lang::Tsx,
            "js" | "jsx" | "mjs" | "cjs" => Lang::Js,
            "go" => Lang::Go,
            "rs" => Lang::Rust,
            "java" => Lang::Java,
            "cs" => Lang::CSharp,
            "py" => Lang::Python,
            "yml" | "yaml" => Lang::Yaml,
            _ => return None,
        })
    }

    pub fn language(self) -> Language {
        match self {
            Lang::Ts => tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(),
            Lang::Tsx => tree_sitter_typescript::LANGUAGE_TSX.into(),
            Lang::Js => tree_sitter_javascript::LANGUAGE.into(),
            Lang::Go => tree_sitter_go::LANGUAGE.into(),
            Lang::Rust => tree_sitter_rust::LANGUAGE.into(),
            Lang::Java => tree_sitter_java::LANGUAGE.into(),
            Lang::CSharp => tree_sitter_c_sharp::LANGUAGE.into(),
            Lang::Python => tree_sitter_python::LANGUAGE.into(),
            Lang::Yaml => tree_sitter_yaml::LANGUAGE.into(),
        }
    }

    /// Compiled once per language.
    pub fn query(self) -> &'static Query {
        match self {
            Lang::Ts => query!(Lang::Ts, "ts.scm"),
            Lang::Tsx => query!(Lang::Tsx, "ts.scm"),
            Lang::Js => query!(Lang::Js, "js.scm"),
            Lang::Go => query!(Lang::Go, "go.scm"),
            Lang::Rust => query!(Lang::Rust, "rust.scm"),
            Lang::Java => query!(Lang::Java, "java.scm"),
            Lang::CSharp => query!(Lang::CSharp, "csharp.scm"),
            Lang::Python => query!(Lang::Python, "python.scm"),
            Lang::Yaml => query!(Lang::Yaml, "yaml.scm"),
        }
    }
}
