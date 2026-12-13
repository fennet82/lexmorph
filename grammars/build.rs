//! Compiles grammars vendored under `grammars/` (see each `SOURCE` file for provenance).
fn main() {
    println!("cargo:rerun-if-changed=.");
    for name in ["scss", "less", "dockerfile", "astro", "vue"] {
        let dir = std::path::Path::new(name);
        cc::Build::new()
            .include(&dir)
            .file(dir.join("parser.c"))
            .file(dir.join("scanner.c"))
            .warnings(false)
            .compile(&format!("ts-{name}"));
    }
}
