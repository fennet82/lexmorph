//! Parses every file and records the occurrences of dictionary words with what each one is.

use crate::config::{Config, Kind};
use crate::core::capture;
use std::ops::Range;
use std::path::{Path, PathBuf};

/// What a query says a piece of text is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cap {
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
pub struct Occ {
    /// Byte range in the file.
    pub range: Range<usize>,
    /// What the text is.
    pub cap: Cap,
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
    pub rel: PathBuf,
    /// Index of the config rule that covers it.
    pub rule: usize,
    /// The file's text (empty when it was skipped).
    pub src: String,
    /// Occurrences, sorted and non-overlapping.
    pub occs: Vec<Occ>,
    /// Why the file was skipped, if it was.
    pub problem: Option<Problem>,
    /// Embedded regions skipped for syntax errors: (offset, language name).
    pub skipped: Vec<(usize, &'static str)>,
    /// Byte offsets of line starts, computed on first use.
    lines: std::sync::OnceLock<Vec<usize>>,
}

impl File {
    /// 1-based line and 1-based char column of a byte offset (line starts indexed once).
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let lines = self.lines.get_or_init(|| {
            std::iter::once(0)
                .chain(self.src.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        });
        let line = lines.partition_point(|&start| start <= offset);
        let start = line
            .checked_sub(1)
            .and_then(|i| lines.get(i))
            .copied()
            .unwrap_or(0);
        let col = self.src.get(start..offset).map_or(0, |t| t.chars().count());
        (line, col + 1)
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
    pub fn scan(&self, rel: &Path) -> Option<&File> {
        self.index.get(rel).and_then(|&i| self.scans.get(i))
    }
}

/// Every ASCII-lowercased word from both sides of every pair.
fn all_words(cfg: &Config) -> Vec<String> {
    cfg.pairs
        .iter()
        .flat_map(|p| p.from.iter().chain(&p.to))
        .cloned()
        .collect()
}

/// Reads and parses one file and collects its occurrences.
fn scan_file(
    parser: &mut tree_sitter::Parser,
    root: &Path,
    rel: &Path,
    rule: usize,
    words: &[String],
) -> File {
    let mut fs = File {
        rel: rel.to_path_buf(),
        rule,
        src: String::new(),
        occs: Vec::new(),
        problem: None,
        skipped: Vec::new(),
        lines: std::sync::OnceLock::default(),
    };
    let Some(lang) = crate::core::lang::Lang::from_path(rel) else {
        return fs;
    };
    let Ok(bytes) = std::fs::read(root.join(rel)) else {
        fs.problem = Some(Problem::Unreadable);
        return fs;
    };
    let Ok(src) = String::from_utf8(bytes) else {
        fs.problem = Some(Problem::NotUtf8);
        return fs;
    };
    fs.src = src;
    let has_word = |t: &str| {
        let l = t.to_ascii_lowercase();
        words.iter().any(|w| l.contains(w.as_str()))
    };
    // files without any word are not parsed, so their syntax errors go unreported
    if !has_word(&fs.src) {
        return fs;
    }
    let mut c = capture::Collector {
        parser,
        src: &fs.src,
        words,
        best: capture::Best::default(),
        skipped: Vec::new(),
    };
    if let Err(p) = c.collect(lang, None, 0) {
        fs.problem = Some(p);
        return fs;
    }
    let (best, skipped) = (c.best, c.skipped);
    fs.skipped = skipped;
    let mut occs: Vec<Occ> = best
        .into_iter()
        .map(|(range, (cap, _))| Occ { range, cap })
        .collect();
    occs.sort_by_key(|o| (o.range.start, std::cmp::Reverse(o.range.end)));
    // drop partial overlaps, keeping the higher priority
    let mut kept: Vec<Occ> = Vec::with_capacity(occs.len());
    for o in occs {
        match kept.last_mut() {
            Some(l) if o.range.start < l.range.end => {
                if capture::priority(o.cap) > capture::priority(l.cap) {
                    *l = o;
                }
            }
            _ => kept.push(o),
        }
    }
    kept.retain(|o| o.cap != Cap::Skip);
    fs.occs = kept;
    fs
}

/// Walks and scans the project under `root`, in parallel.
#[must_use]
pub fn project(root: &Path, cfg: &Config) -> Project {
    use rayon::prelude::*;
    let files = crate::core::walk::walk(root, cfg);
    let words = all_words(cfg);
    let scans: Vec<File> = files
        .par_iter()
        .filter_map(|(rel, rule)| rule.map(|r| (rel, r)))
        .map_init(tree_sitter::Parser::new, |p, (rel, rule)| {
            scan_file(p, root, rel, rule, &words)
        })
        .collect();
    let index = scans
        .iter()
        .enumerate()
        .map(|(i, s)| (s.rel.clone(), i))
        .collect();
    Project {
        root: root.to_path_buf(),
        files,
        scans,
        index,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Cap::*;
    use Kind::{Comment, Field, Function, Label, Parameter};
    use std::fs;

    const CFG: &str = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = []\n";

    fn scan_one(name: &str, src: &[u8]) -> File {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(name), src).unwrap();
        project(d.path(), &Config::parse(CFG).unwrap())
            .scans
            .remove(0)
    }

    #[test]
    fn ts_example() {
        let s = scan_one("a.ts", b"const bla = (BLA: string) => { Bla: BLA };\n");
        assert_eq!(
            s.occs,
            vec![
                Occ {
                    range: 6..9,
                    cap: Def(Function)
                },
                Occ {
                    range: 13..16,
                    cap: Def(Parameter)
                },
                Occ {
                    range: 31..34,
                    cap: Def(Field)
                },
                Occ {
                    range: 36..39,
                    cap: Name
                }
            ]
        );
    }
    #[test]
    fn embedded_parse_error_skips_region() {
        let s = scan_one("a.md", b"bla notes\n\n```ts\nconst = bla;\n```\n");
        assert_eq!(s.problem, None);
        assert_eq!(s.skipped.len(), 1);
        assert_eq!(s.occs.len(), 1, "{:?}", s.occs);
    }

    #[test]
    fn ts_label() {
        let s = scan_one("a.ts", b"bla: for (;;) { break bla; }\n");
        assert_eq!(
            s.occs,
            vec![
                Occ {
                    range: 0..3,
                    cap: Def(Label)
                },
                Occ {
                    range: 22..25,
                    cap: Name
                }
            ]
        );
    }
    #[test]
    fn js_comment_and_import() {
        let s = scan_one("a.js", b"function bla() {} // bla");
        assert_eq!(
            s.occs,
            vec![
                Occ {
                    range: 9..12,
                    cap: Def(Function)
                },
                Occ {
                    range: 18..24,
                    cap: Text(Comment)
                }
            ]
        );
        let s = scan_one("b.js", b"import { x } from \"./bla/bla\";");
        assert_eq!(
            s.occs,
            vec![Occ {
                range: 19..28,
                cap: Import
            }]
        );
    }
    #[test]
    fn no_word_no_occs() {
        assert_eq!(scan_one("a.ts", b"const x = 1;").occs, []);
    }
    #[test]
    fn parse_error_flagged() {
        let s = scan_one("a.ts", b"const bla = ;");
        assert_eq!((s.problem, s.occs.len()), (Some(Problem::ParseError), 0));
    }
    #[test]
    fn non_utf8_is_skipped() {
        assert_eq!(
            scan_one("a.ts", &[0xff, b'b', b'l', b'a']).problem,
            Some(Problem::NotUtf8)
        );
    }
}
