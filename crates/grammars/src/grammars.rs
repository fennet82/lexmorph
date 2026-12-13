//! Grammars without an up-to-date crate, compiled by `build.rs` from the generated C sources in
//! this folder (each subfolder's `SOURCE` names its upstream). This crate holds lexmorph's only
//! `unsafe`: the FFI declarations every tree-sitter grammar crate has.

#![expect(unsafe_code, reason = "FFI declarations of the C grammars")]

use tree_sitter_language::LanguageFn;

unsafe extern "C" {
    fn tree_sitter_scss() -> *const ();
    fn tree_sitter_less() -> *const ();
    fn tree_sitter_dockerfile() -> *const ();
    fn tree_sitter_vue() -> *const ();
    fn tree_sitter_astro() -> *const ();
}

/// The SCSS grammar.
// SAFETY: each symbol is a generated tree-sitter `TSLanguage` constructor compiled by build.rs,
// the exact contract `LanguageFn::from_raw` documents.
pub const SCSS: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_scss) };
/// The Less grammar.
// SAFETY: as above.
pub const LESS: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_less) };
/// The Dockerfile grammar.
// SAFETY: as above.
pub const DOCKERFILE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_dockerfile) };
/// The Vue single-file component grammar.
// SAFETY: as above.
pub const VUE: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_vue) };
/// The Astro component grammar.
// SAFETY: as above.
pub const ASTRO: LanguageFn = unsafe { LanguageFn::from_raw(tree_sitter_astro) };
