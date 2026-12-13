use crate::config::{Config, Kind};
use std::ops::Range;
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cap {
    Def(Kind),
    Name,
    Text(Kind),
    Import,
    /// C/C++ `#include "x"`: a path relative to the including file
    Include,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Occ {
    pub range: Range<usize>,
    pub cap: Cap,
}

pub struct FileScan {
    pub rel: PathBuf,
    pub rule: usize,
    pub src: String,
    pub occs: Vec<Occ>,
    pub problem: Option<&'static str>,
    /// Embedded regions skipped for syntax errors: (offset, language name)
    pub skipped: Vec<(usize, &'static str)>,
    lines: std::sync::OnceLock<Vec<usize>>,
}

impl FileScan {
    /// 1-based line and 1-based char column of a byte offset (line starts indexed once).
    pub fn line_col(&self, offset: usize) -> (usize, usize) {
        let lines = self.lines.get_or_init(|| {
            std::iter::once(0)
                .chain(self.src.match_indices('\n').map(|(i, _)| i + 1))
                .collect()
        });
        let line = lines.partition_point(|&start| start <= offset);
        (line, self.src[lines[line - 1]..offset].chars().count() + 1)
    }
}

pub struct Project {
    pub root: PathBuf,
    pub files: Vec<(PathBuf, Option<usize>)>,
    pub scans: Vec<FileScan>,
    index: std::collections::HashMap<PathBuf, usize>,
}

impl Project {
    /// The scan of an in-scope file.
    pub fn scan(&self, rel: &Path) -> &FileScan {
        &self.scans[self.index[rel]]
    }
}

fn kind_of(name: &str) -> Kind {
    Kind::parse(name).unwrap_or_else(|| panic!("query capture uses unknown kind {name:?}"))
}

fn cap_of(name: &str) -> Cap {
    match name.split_once('.') {
        Some(("def", k)) => Cap::Def(kind_of(k)),
        Some(("text", k)) => Cap::Text(kind_of(k)),
        _ if name == "name" || name == "name.value" => Cap::Name,
        _ if name == "import" => Cap::Import,
        _ if name == "include" => Cap::Include,
        _ => panic!("unknown query capture @{name}"),
    }
}

fn priority(c: Cap) -> u8 {
    match c {
        Cap::Def(_) => 3,
        Cap::Import | Cap::Include => 2,
        Cap::Name => 1,
        Cap::Text(_) => 0,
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

fn walk(root: &Path, cfg: &Config) -> Vec<(PathBuf, Option<usize>)> {
    let skip = cfg.path.as_ref().and_then(|p| p.canonicalize().ok());
    let mut out: Vec<_> = ignore::WalkBuilder::new(root)
        .require_git(false)
        .hidden(false)
        .filter_entry({
            let (root, exclude) = (root.to_path_buf(), cfg.exclude.clone());
            move |e| {
                let rel = e.path().strip_prefix(&root).unwrap_or(e.path());
                e.file_name() != ".git" && (rel.as_os_str().is_empty() || !exclude.is_match(rel))
            }
        })
        .build()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .filter(|e| skip.is_none() || e.path().canonicalize().ok() != skip)
        .filter_map(|e| e.path().strip_prefix(root).ok().map(Path::to_path_buf))
        .map(|rel| {
            let rule = cfg.rule_for(&rel);
            (rel, rule)
        })
        .collect();
    out.sort();
    out
}

/// range -> (cap, pattern index)
type Best = std::collections::HashMap<Range<usize>, (Cap, usize)>;

fn insert(best: &mut Best, r: Range<usize>, cap: Cap, pattern: usize) {
    let better = match best.get(&r) {
        None => true,
        Some(&(old, idx)) => {
            priority(cap) > priority(old) || (priority(cap) == priority(old) && pattern < idx)
        }
    };
    if better {
        best.insert(r, (cap, pattern));
    }
}

/// Runs `lang`'s query over `src` (only `region` of it for embedded code), then the regions it injects.
/// Err when `lang`'s own parse has syntax errors.
#[allow(clippy::too_many_arguments)]
fn collect(
    parser: &mut tree_sitter::Parser,
    lang: crate::lang::Lang,
    src: &str,
    region: Option<tree_sitter::Range>,
    words: &[String],
    best: &mut Best,
    skipped: &mut Vec<(usize, &'static str)>,
    depth: usize,
) -> Result<(), ()> {
    use streaming_iterator::StreamingIterator;
    parser
        .set_language(&lang.language())
        .expect("grammar version");
    parser
        .set_included_ranges(region.as_slice())
        .expect("ranges are ordered");
    let tree = parser
        .parse(src, None)
        .filter(|t| !t.root_node().has_error())
        .ok_or(())?;
    let has = |t: &str| {
        let t = t.as_bytes();
        words.iter().any(|w| {
            t.windows(w.len())
                .any(|x| x.eq_ignore_ascii_case(w.as_bytes()))
        })
    };
    let q = lang.query();
    let names = q.capture_names();
    // child content range -> (pattern index, region, language); lowest pattern wins
    let mut inject: std::collections::HashMap<
        Range<usize>,
        (usize, tree_sitter::Range, crate::lang::Lang),
    > = Default::default();
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut it = cursor.matches(q, tree.root_node(), src.as_bytes());
    while let Some(m) = it.next() {
        for c in m.captures() {
            let name = names[c.index as usize];
            let mut r = c.node.byte_range();
            if let Some(child) = name.strip_prefix("inject.") {
                let child = match child {
                    "lang" => continue,
                    "content" => m
                        .captures()
                        .iter()
                        .find(|c| names[c.index as usize] == "inject.lang")
                        .and_then(|c| crate::lang::Lang::by_token(&src[c.node.byte_range()])),
                    n => Some(crate::lang::Lang::by_name(n)),
                };
                if let Some(l) = child.filter(|_| depth < 3 && has(&src[r.clone()])) {
                    let e = inject
                        .entry(r)
                        .or_insert((m.pattern_index, c.node.range(), l));
                    if m.pattern_index < e.0 {
                        *e = (m.pattern_index, c.node.range(), l);
                    }
                }
                continue;
            }
            if name.starts_with('_') {
                continue; // predicate helper, e.g. @_m in (#eq? @_m "require")
            }
            if name == "classes" {
                // `class="a b"`: each token is a name, looked up like an identifier
                let text = &src[r.clone()];
                for tok in text.split_ascii_whitespace().filter(|t| has(t)) {
                    let start = r.start + (tok.as_ptr() as usize - text.as_ptr() as usize);
                    insert(best, start..start + tok.len(), Cap::Name, m.pattern_index);
                }
                continue;
            }
            if name == "name.value" {
                // `--from=stage`: only the part after `=` is the name
                r.start += src[r.clone()].find('=').map_or(0, |i| i + 1);
            }
            if has(&src[r.clone()]) {
                insert(best, r, cap_of(name), m.pattern_index);
            }
        }
    }
    for (_, region, l) in inject.into_values() {
        if collect(
            parser,
            l,
            src,
            Some(region),
            words,
            best,
            skipped,
            depth + 1,
        )
        .is_err()
        {
            skipped.push((region.start_byte, l.spec().name));
        }
    }
    Ok(())
}

fn scan_file(
    parser: &mut tree_sitter::Parser,
    root: &Path,
    rel: &Path,
    rule: usize,
    words: &[String],
) -> FileScan {
    let mut fs = FileScan {
        rel: rel.to_path_buf(),
        rule,
        src: String::new(),
        occs: Vec::new(),
        problem: None,
        skipped: Vec::new(),
        lines: Default::default(),
    };
    let Some(lang) = crate::lang::Lang::from_path(rel) else {
        return fs;
    };
    let Ok(bytes) = std::fs::read(root.join(rel)) else {
        fs.problem = Some("not-utf8");
        return fs;
    };
    let Ok(src) = String::from_utf8(bytes) else {
        fs.problem = Some("not-utf8");
        return fs;
    };
    fs.src = src;
    let has_word = |t: &str| {
        let l = t.to_ascii_lowercase();
        words.iter().any(|w| l.contains(w.as_str()))
    };
    // ponytail: prefilter on raw text skips parsing for files without any dictionary word
    if !has_word(&fs.src) {
        return fs;
    }
    let mut best = Best::default();
    if collect(
        parser,
        lang,
        &fs.src,
        None,
        words,
        &mut best,
        &mut fs.skipped,
        0,
    )
    .is_err()
    {
        fs.problem = Some("parse-error");
        return fs;
    }
    let mut occs: Vec<Occ> = best
        .into_iter()
        .map(|(range, (cap, _))| Occ { range, cap })
        .collect();
    occs.sort_by_key(|o| (o.range.start, std::cmp::Reverse(o.range.end)));
    // drop partial overlaps, keeping the higher priority
    let mut kept: Vec<Occ> = Vec::with_capacity(occs.len());
    for o in occs {
        match kept.last() {
            Some(l) if o.range.start < l.range.end => {
                if priority(o.cap) > priority(l.cap) {
                    *kept.last_mut().unwrap() = o;
                }
            }
            _ => kept.push(o),
        }
    }
    fs.occs = kept;
    fs
}

pub fn project(root: &Path, cfg: &Config) -> Project {
    use rayon::prelude::*;
    let files = walk(root, cfg);
    let words = all_words(cfg);
    let scans: Vec<FileScan> = files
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

    fn scan_one(name: &str, src: &[u8]) -> FileScan {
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
        assert!(scan_one("a.ts", b"const x = 1;").occs.is_empty());
    }
    #[test]
    fn parse_error_flagged() {
        let s = scan_one("a.ts", b"const bla = ;");
        assert_eq!((s.problem, s.occs.len()), (Some("parse-error"), 0));
    }
    #[test]
    fn non_utf8_is_skipped() {
        assert_eq!(
            scan_one("a.ts", &[0xff, b'b', b'l', b'a']).problem,
            Some("not-utf8")
        );
    }
    #[test]
    fn walk_skips_config_file() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join("lexmorph.toml"), CFG).unwrap();
        fs::write(d.path().join("a.ts"), "const bla = 1;").unwrap();
        let c = Config::load(&d.path().join("lexmorph.toml")).unwrap();
        assert_eq!(
            project(d.path(), &c).files,
            vec![(PathBuf::from("a.ts"), Some(0))]
        );
    }
    #[test]
    fn hidden_dirs_scanned_but_not_git() {
        let d = tempfile::tempdir().unwrap();
        fs::create_dir_all(d.path().join(".github/workflows")).unwrap();
        fs::create_dir_all(d.path().join(".git")).unwrap();
        fs::write(d.path().join(".github/workflows/ci.yml"), "name: bla\n").unwrap();
        fs::write(d.path().join(".git/config.yml"), "name: bla\n").unwrap();
        let files: Vec<_> = project(d.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from(".github/workflows/ci.yml")]);
    }
    #[test]
    fn builtin_excludes_win_over_globs() {
        let d = tempfile::tempdir().unwrap();
        for f in [
            "package-lock.json",
            "node_modules/x/a.ts",
            "dist/app.min.js",
            "migrations/1.sql",
            "a.ts",
        ] {
            let p = d.path().join(f);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, "bla").unwrap();
        }
        let cfg = format!("exclude = [\"migrations/**\"]\n{CFG}");
        let files: Vec<_> = project(d.path(), &Config::parse(&cfg).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(files, vec![PathBuf::from("a.ts")]);
    }
    #[test]
    fn gitignore_respected_without_git() {
        let d = tempfile::tempdir().unwrap();
        fs::write(d.path().join(".gitignore"), "node_modules\n").unwrap();
        fs::create_dir_all(d.path().join("node_modules/x")).unwrap();
        fs::write(d.path().join("node_modules/x/bla.ts"), "const bla = 1;").unwrap();
        fs::write(d.path().join("a.ts"), "const bla = 1;").unwrap();
        let files: Vec<_> = project(d.path(), &Config::parse(CFG).unwrap())
            .files
            .into_iter()
            .map(|f| f.0)
            .collect();
        assert_eq!(
            files,
            vec![PathBuf::from(".gitignore"), PathBuf::from("a.ts")]
        );
    }
}
