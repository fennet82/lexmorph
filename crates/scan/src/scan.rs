//! Parses every file and records the occurrences of dictionary words with what each one is.

#![forbid(unsafe_code)]

pub mod capture;
pub mod language;
pub mod links;
pub mod walk;

use capture::{Imported, Origin};
use config::{Config, Kind};
use std::collections::HashSet;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// What a query says a piece of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Capture {
    /// A definition of a name of this kind.
    Def(Kind),
    /// A use of a name; renamed when its definition is.
    Name,
    /// Comment or string text; renamed when its kind is enabled.
    Text(Kind),
    /// A module import; flagged, never renamed.
    Import,
    /// A relative file reference; rewritten when its target moves.
    Include,
    /// A CSS class or id used in markup; resolves only against selectors.
    Class,
    /// Suppresses every other capture of the same range (dependency names).
    Skip,
}

/// A captured piece of text that contains a dictionary word.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Occurrence {
    /// Byte range in the file.
    pub range: Range<usize>,
    /// What the text is.
    pub capture: Capture,
}

/// Why a file in scope was skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Problem {
    /// The file could not be read.
    Unreadable,
    /// The file is not UTF-8.
    NotUtf8,
    /// The file has syntax errors.
    ParseError,
    /// lexmorph could not load the language's grammar or query (a bug), and why.
    Grammar(String),
}

/// One scanned file: its text and the occurrences in it.
#[derive(Debug)]
pub struct File {
    /// Project-relative path.
    pub relative_path: PathBuf,
    /// Index of the config rule that covers it.
    pub rule: usize,
    /// The file's text (empty when it was skipped).
    pub source: String,
    /// Occurrences, sorted and non-overlapping.
    pub occurrences: Vec<Occurrence>,
    /// Why the file was skipped, if it was.
    pub problem: Option<Problem>,
    /// Embedded regions skipped for syntax errors: (offset, language name).
    pub skipped: Vec<(usize, &'static str)>,
    /// Names bound by a library import, such as `chart` or `np`: name → module.
    pub externals: std::collections::BTreeMap<String, String>,
    /// Names in imports that may have to be left alone.
    imported: Vec<Imported>,
    /// Byte offsets of line starts, computed on first use.
    lines: std::sync::OnceLock<Vec<usize>>,
}

impl File {
    /// 1-based line and 1-based char column of a byte offset (line starts indexed once).
    pub fn line_column(&self, offset: usize) -> (usize, usize) {
        let lines = self.lines.get_or_init(|| {
            std::iter::once(0)
                .chain(
                    self.source
                        .match_indices('\n')
                        .map(|(offset, _)| offset + 1),
                )
                .collect()
        });
        let line = lines.partition_point(|&start| start <= offset);
        let start = line
            .checked_sub(1)
            .and_then(|index| lines.get(index))
            .copied()
            .unwrap_or(0);
        let column = self
            .source
            .get(start..offset)
            .map_or(0, |prefix| prefix.chars().count());
        (line, column + 1)
    }
}

/// Every file in the project, and the scans of those in scope.
#[derive(Debug)]
pub struct Project {
    /// The project root.
    pub root: PathBuf,
    /// Every walked file, with the index of its rule (`None`: no rule covers it).
    pub files: Vec<(PathBuf, Option<usize>)>,
    /// Scans of the files a rule covers.
    pub scans: Vec<File>,
    /// Path → position in `scans`.
    index: std::collections::HashMap<PathBuf, usize>,
}

impl Project {
    /// The scan of an in-scope file.
    #[must_use]
    pub fn scan(&self, relative_path: &Path) -> Option<&File> {
        self.index
            .get(relative_path)
            .and_then(|&index| self.scans.get(index))
    }
}

/// Every ASCII-lowercased word from both sides of every pair.
fn all_words(config: &Config) -> Vec<String> {
    config
        .pairs
        .iter()
        .flat_map(|pair| pair.from.iter().chain(&pair.to))
        .cloned()
        .collect()
}

/// Reads and parses one file and collects its occurrences.
fn scan_file(
    parser: &mut tree_sitter::Parser,
    root: &Path,
    relative_path: &Path,
    rule: usize,
    words: &[String],
    crates: &HashSet<String>,
    config: &Config,
) -> File {
    let mut scanned = File {
        relative_path: relative_path.to_path_buf(),
        rule,
        source: String::new(),
        occurrences: Vec::new(),
        problem: None,
        skipped: Vec::new(),
        externals: std::collections::BTreeMap::new(),
        imported: Vec::new(),
        lines: std::sync::OnceLock::default(),
    };
    let Some(language) = language::Language::from_path(&config.languages, relative_path) else {
        return scanned;
    };
    let Ok(bytes) = std::fs::read(root.join(relative_path)) else {
        scanned.problem = Some(Problem::Unreadable);
        return scanned;
    };
    let Ok(source) = String::from_utf8(bytes) else {
        scanned.problem = Some(Problem::NotUtf8);
        return scanned;
    };
    scanned.source = source;
    let has_word = |text: &str| {
        let lowered = text.to_ascii_lowercase();
        words.iter().any(|word| lowered.contains(word.as_str()))
    };
    // files without any word are not parsed, so their syntax errors go unreported
    if !has_word(&scanned.source) {
        return scanned;
    }
    let mut collector = capture::Collector {
        parser,
        source: &scanned.source,
        words,
        crates,
        config,
        best: capture::Best::default(),
        skipped: Vec::new(),
        externals: std::collections::BTreeMap::new(),
        imported: Vec::new(),
    };
    if let Err(problem) = collector.collect(language, None, 0) {
        scanned.problem = Some(problem);
        return scanned;
    }
    let (best, skipped) = (collector.best, collector.skipped);
    scanned.skipped = skipped;
    scanned.externals = collector.externals;
    scanned.imported = collector.imported;
    let mut occurrences: Vec<Occurrence> = best
        .into_iter()
        .map(|(range, (capture, _))| Occurrence { range, capture })
        .collect();
    occurrences.sort_by_key(|occurrence| {
        (
            occurrence.range.start,
            std::cmp::Reverse(occurrence.range.end),
        )
    });
    scanned.occurrences = without_overlaps(occurrences);
    scanned
}

/// Resolves overlaps in sorted occurrences: the higher priority wins.
///
/// Text around a name inside it (`"bla {bla}"`) stays, in pieces.
fn without_overlaps(occurrences: Vec<Occurrence>) -> Vec<Occurrence> {
    let mut kept: Vec<Occurrence> = Vec::with_capacity(occurrences.len());
    for occurrence in occurrences {
        let Some(last) = kept
            .last_mut()
            .filter(|last| occurrence.range.start < last.range.end)
        else {
            kept.push(occurrence);
            continue;
        };
        if capture::priority(occurrence.capture) <= capture::priority(last.capture) {
            continue;
        }
        if !matches!(last.capture, Capture::Text(_)) {
            *last = occurrence;
            continue;
        }
        let rest = Occurrence {
            range: occurrence.range.end..last.range.end,
            capture: last.capture,
        };
        last.range.end = occurrence.range.start;
        kept.push(occurrence);
        if !rest.range.is_empty() {
            kept.push(rest);
        }
    }
    kept.retain(|occurrence| occurrence.capture != Capture::Skip && !occurrence.range.is_empty());
    kept
}

/// Walks and scans the project under `root`, in parallel.
#[must_use]
pub fn project(root: &Path, config: &Config) -> Project {
    use rayon::prelude::*;
    let files = walk::walk(root, config);
    let words = all_words(config);
    let crates = own_crates(root, &files);
    let scans: Vec<File> = files
        .par_iter()
        .filter_map(|(relative_path, rule)| rule.map(|rule_index| (relative_path, rule_index)))
        .map_init(tree_sitter::Parser::new, |parser, (relative_path, rule)| {
            scan_file(parser, root, relative_path, rule, &words, &crates, config)
        })
        .collect();
    let modules = project_modules(root, &files);
    let submodules = submodules(&files);
    let mut scans = scans;
    for scan in &mut scans {
        for imported in std::mem::take(&mut scan.imported) {
            let is_import = if imported.origin == Origin::Library {
                !is_project_module(&imported.module, &modules)
            } else {
                is_submodule(&imported, &scan.source, &submodules, &crates)
            };
            if is_import {
                leave_import(scan, &imported);
            }
        }
        scan.externals
            .retain(|_, module| !is_project_module(module, &modules));
    }
    let index = scans
        .iter()
        .enumerate()
        .map(|(index, scan)| (scan.relative_path.clone(), index))
        .collect();
    Project {
        root: root.to_path_buf(),
        files,
        scans,
        index,
    }
}

/// The names every `Cargo.toml` in the project declares, as Rust code writes them.
fn own_crates(root: &Path, files: &[(PathBuf, Option<usize>)]) -> HashSet<String> {
    files
        .iter()
        .filter(|(relative_path, _)| relative_path.ends_with("Cargo.toml"))
        // an unreadable manifest only means its crate's imports are flagged, not renamed
        .filter_map(|(relative_path, _)| std::fs::read_to_string(root.join(relative_path)).ok())
        .flat_map(|manifest| {
            manifest
                .lines()
                .filter_map(|line| line.strip_prefix("name")?.trim_start().strip_prefix('='))
                .map(|name| name.trim().trim_matches('"').replace('-', "_"))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Python and Rust modules, as (parent folder, name): what `from parent import name` can mean.
fn submodules(files: &[(PathBuf, Option<usize>)]) -> HashSet<(&str, &str)> {
    /// The file or folder name of `path`, without an extension.
    fn name(path: &Path) -> Option<&str> {
        path.file_stem()?.to_str()
    }
    files
        .iter()
        .filter(|(path, _)| {
            path.extension()
                .is_some_and(|extension| extension == "py" || extension == "rs")
        })
        .flat_map(|(path, _)| path.ancestors())
        .filter_map(|path| {
            Some((
                path.parent().and_then(name).unwrap_or_default(),
                name(path)?,
            ))
        })
        .collect()
}

/// Whether `imported` names one of the project's `submodules`.
fn is_submodule(
    imported: &Imported,
    source: &str,
    submodules: &HashSet<(&str, &str)>,
    crates: &HashSet<String>,
) -> bool {
    let name = source.get(imported.range.clone()).unwrap_or_default();
    let parent = imported
        .module
        .rsplit(['.', ':'])
        .next()
        .unwrap_or_default();
    // these say nothing about the folder's name
    let anywhere = matches!(parent, "" | "crate" | "self" | "super") || crates.contains(parent);
    if anywhere {
        submodules.iter().any(|(_, module)| *module == name)
    } else {
        submodules.contains(&(parent, name))
    }
}

/// Marks `imported` as an import, never renamed; for a bound name, its uses in the file too.
fn leave_import(scan: &mut File, imported: &Imported) {
    let File {
        source,
        occurrences,
        ..
    } = scan;
    let name = source.get(imported.range.clone());
    for occurrence in occurrences {
        let is_use = imported.origin == Origin::Bound
            && matches!(occurrence.capture, Capture::Def(_) | Capture::Name)
            && source.get(occurrence.range.clone()) == name
            // `self.bla` is another name
            && !source
                .get(..occurrence.range.start)
                .is_some_and(|before| before.ends_with('.'));
        if occurrence.range == imported.range || is_use {
            occurrence.capture = Capture::Import;
        }
    }
}

/// Names an import can use to reach the project: folders, file stems, the `package.json` name.
fn project_modules(root: &Path, files: &[(PathBuf, Option<usize>)]) -> HashSet<String> {
    let mut modules: HashSet<String> = files
        .iter()
        .flat_map(|(relative_path, _)| {
            let stem = relative_path.file_stem();
            relative_path
                .parent()
                .into_iter()
                .flat_map(Path::iter)
                .chain(stem)
                .filter_map(|name| name.to_str().map(str::to_owned))
        })
        .collect();
    // without a readable package.json, folders and file names still count
    let package = std::fs::read_to_string(root.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
    if let Some(name) = package
        .as_ref()
        .and_then(|value| value.get("name")?.as_str())
    {
        modules.insert(name.to_owned());
    }
    modules
}

/// Whether an import's module (`my-lib/x`, `@/store`, `myapp.models`) names part of the project.
///
/// Errs toward the project: a library module that shares a name with a project folder is
/// treated as the project's, which only costs the `external` warning.
fn is_project_module(module: &str, modules: &HashSet<String>) -> bool {
    modules.contains(module)
        || modules.iter().any(|name| {
            name.contains('/')
                && module
                    .strip_prefix(name.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
        || module
            .split(['/', '.'])
            .any(|segment| modules.contains(segment))
}

#[cfg(test)]
mod tests {
    use super::*;
    use Capture::*;
    use Kind::{Comment, Field, Function, Label, Parameter};
    use std::fs;

    const CONFIG: &str =
        "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = []\n";

    fn scan_one(name: &str, source: &[u8]) -> File {
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join(name), source).unwrap();
        project(dir.path(), &Config::parse(CONFIG).unwrap())
            .scans
            .remove(0)
    }

    #[test]
    fn ts_example() {
        let scanned = scan_one("a.ts", b"const bla = (BLA: string) => { Bla: BLA };\n");
        assert_eq!(
            scanned.occurrences,
            vec![
                Occurrence {
                    range: 6..9,
                    capture: Def(Function)
                },
                Occurrence {
                    range: 13..16,
                    capture: Def(Parameter)
                },
                Occurrence {
                    range: 31..34,
                    capture: Def(Field)
                },
                Occurrence {
                    range: 36..39,
                    capture: Name
                }
            ]
        );
    }
    #[test]
    fn embedded_parse_error_skips_region() {
        let scanned = scan_one("a.md", b"bla notes\n\n```ts\nconst = bla;\n```\n");
        assert_eq!(scanned.problem, None);
        assert_eq!(scanned.skipped.len(), 1);
        assert_eq!(scanned.occurrences.len(), 1, "{:?}", scanned.occurrences);
    }

    #[test]
    fn ts_label() {
        let scanned = scan_one("a.ts", b"bla: for (;;) { break bla; }\n");
        assert_eq!(
            scanned.occurrences,
            vec![
                Occurrence {
                    range: 0..3,
                    capture: Def(Label)
                },
                Occurrence {
                    range: 22..25,
                    capture: Name
                }
            ]
        );
    }
    #[test]
    fn js_comment_and_import() {
        let scanned = scan_one("a.js", b"function bla() {} // bla");
        assert_eq!(
            scanned.occurrences,
            vec![
                Occurrence {
                    range: 9..12,
                    capture: Def(Function)
                },
                Occurrence {
                    range: 18..24,
                    capture: Text(Comment)
                }
            ]
        );
        let scanned = scan_one("b.js", b"import { x } from \"./bla/bla\";");
        assert_eq!(
            scanned.occurrences,
            vec![Occurrence {
                range: 19..28,
                capture: Import
            }]
        );
    }
    #[test]
    fn no_word_no_occs() {
        assert_eq!(scan_one("a.ts", b"const x = 1;").occurrences, []);
    }
    #[test]
    fn parse_error_flagged() {
        let scanned = scan_one("a.ts", b"const bla = ;");
        assert_eq!(
            (scanned.problem, scanned.occurrences.len()),
            (Some(Problem::ParseError), 0)
        );
    }
    #[test]
    fn non_utf8_is_skipped() {
        assert_eq!(
            scan_one("a.ts", &[0xff, b'b', b'l', b'a']).problem,
            Some(Problem::NotUtf8)
        );
    }
}
