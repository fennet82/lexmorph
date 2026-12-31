//! Which names in an import are modules: those keep their file's name.
use crate::File;
use crate::capture::{Imported, Origin};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// The project's own Rust crates, as code names them, and the folder their modules are in.
pub type Crates = HashMap<String, PathBuf>;

/// The project's Python and Rust modules, as paths without an extension, by their last name.
#[derive(Debug)]
pub struct Modules<'a> {
    /// Name → every module with that name.
    paths: HashMap<String, HashSet<PathBuf>>,
    /// The project's Rust crates.
    crates: &'a Crates,
}

impl<'a> Modules<'a> {
    /// The modules `files` are, and those `mod` items in `scans` declare.
    pub fn new(files: &[(PathBuf, Option<usize>)], scans: &[File], crates: &'a Crates) -> Self {
        let from_files = files.iter().flat_map(|(path, _)| {
            let is_module = path
                .extension()
                .is_some_and(|extension| extension == "py" || extension == "rs");
            let own = is_module.then(|| [path.with_extension(""), folder(path, crates)]);
            // a package is a module too
            let packages = path.ancestors().skip(1).filter(|_| is_module);
            own.into_iter()
                .flatten()
                .chain(packages.map(Path::to_path_buf))
                .collect::<Vec<_>>()
        });
        let declared = scans.iter().flat_map(|scan| {
            let folder = folder(&scan.relative_path, crates);
            scan.modules.iter().map(move |module| folder.join(module))
        });
        let mut paths: HashMap<String, HashSet<PathBuf>> = HashMap::new();
        for path in from_files.chain(declared) {
            let name = path.file_name().and_then(|name| name.to_str());
            if let Some(name) = name.map(str::to_owned) {
                paths.entry(name).or_default().insert(path);
            }
        }
        Self { paths, crates }
    }

    /// Whether `name`, which `file` imports as `imported`, is a module.
    ///
    /// Only where the import path can be followed; any other name is taken for a definition.
    #[must_use]
    pub fn contains(&self, file: &Path, name: &str, imported: &Imported) -> bool {
        let Some(named) = self.paths.get(name) else {
            return false;
        };
        if file.extension().is_some_and(|extension| extension == "rs") {
            return self
                .rust_parent(file, imported)
                .is_some_and(|parent| named.contains(&parent.join(name)));
        }
        let module = imported.module.trim_start_matches('.');
        let dots = imported.module.len() - module.len();
        let below: PathBuf = module.split('.').chain([name]).collect();
        if dots == 0 {
            // a source root such as `src/` is not part of the import
            return named.iter().any(|path| path.ends_with(&below));
        }
        file.ancestors()
            .nth(dots)
            .is_some_and(|folder| named.contains(&folder.join(below)))
    }

    /// The module a Rust `use` in `file` takes a name from; `None` when it is not the project's.
    fn rust_parent(&self, file: &Path, imported: &Imported) -> Option<PathBuf> {
        let mut segments = imported
            .module
            .split("::")
            .filter(|segment| !segment.is_empty())
            .peekable();
        let here = folder(file, self.crates).join(&imported.inside);
        let mut parent = match segments.peek().copied() {
            Some("crate") => {
                segments.next();
                file.ancestors()
                    .find(|ancestor| ancestor.ends_with("src"))?
                    .to_path_buf()
            }
            Some("self") => {
                segments.next();
                here
            }
            Some(first) if self.crates.contains_key(first) => {
                segments.next();
                self.crates.get(first)?.clone()
            }
            Some(_) | None => here,
        };
        for segment in segments {
            if segment == "super" {
                parent = parent.parent()?.to_path_buf();
            } else {
                parent.push(segment);
            }
        }
        Some(parent)
    }
}

/// The folder the modules declared in the Rust file at `path` are in.
fn folder(path: &Path, crates: &Crates) -> PathBuf {
    let parent = path.parent().unwrap_or(path);
    let stem = path.file_stem().and_then(|stem| stem.to_str());
    // a crate's root file can also be named after the crate
    let is_root = stem.is_none_or(|stem| {
        matches!(stem, "lib" | "main" | "mod")
            || crates.get(stem).is_some_and(|source| source == parent)
    });
    if is_root {
        parent.to_path_buf()
    } else {
        path.with_extension("")
    }
}

/// Whether `imported`, in `scan`, must be left alone; `is_project` tells the project's modules.
pub fn is_left(
    scan: &File,
    imported: &Imported,
    modules: &Modules<'_>,
    is_project: impl Fn(&str) -> bool,
) -> bool {
    if imported.origin == Origin::Library {
        return !is_project(&imported.module);
    }
    scan.source
        .get(imported.range.clone())
        .is_some_and(|name| modules.contains(&scan.relative_path, name, imported))
}
