//! Compiles grammars vendored under `grammars/` (see each `SOURCE` file for provenance).
use std::path::Path;

fn main() {
    println!("cargo:rerun-if-changed=grammars");
    for name in ["scss", "less", "dockerfile", "astro", "vue"] {
        let dir = Path::new("grammars").join(name);
        let mut c = cc::Build::new();
        c.include(&dir).file(dir.join("parser.c")).warnings(false);
        if dir.join("scanner.c").exists() {
            c.file(dir.join("scanner.c"));
        }
        c.compile(&format!("ts-{name}"));
        if dir.join("scanner.cc").exists() {
            let mut cpp = cc::Build::new();
            // Vue's scanner bundles an old HTML scanner exporting the same symbols as the
            // tree-sitter-html crate; the linker would silently pick one. Rename Vue's copy.
            for f in ["create", "destroy", "scan", "serialize", "deserialize"] {
                let sym = format!("tree_sitter_html_external_scanner_{f}");
                cpp.define(
                    &sym,
                    Some(format!("{name}_html_external_scanner_{f}").as_str()),
                );
            }
            cpp.cpp(true)
                .include(&dir)
                .file(dir.join("scanner.cc"))
                .warnings(false)
                .compile(&format!("ts-{name}-scanner"));
        }
    }
}
