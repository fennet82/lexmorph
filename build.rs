//! Compiles grammars vendored under `grammars/` (see each `SOURCE` file for provenance).
fn main() {
    println!("cargo:rerun-if-changed=grammars");
    for name in ["scss", "less", "dockerfile", "astro", "vue"] {
        let dir = std::path::Path::new("grammars").join(name);
        cc::Build::new()
            .include(&dir)
            .file(dir.join("parser.c"))
            .file(dir.join("scanner.c"))
            .warnings(false)
            .compile(&format!("ts-{name}"));
    }
}
