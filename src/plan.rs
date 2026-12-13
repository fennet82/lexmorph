use crate::config::{Config, Kind};
use crate::scan::{Cap, Project};
use crate::words::{HitKind, find, token};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::ops::Range;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub severity: Severity,
    pub code: &'static str,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct Edit {
    pub range: Range<usize>,
    pub old: String,
    pub new: String,
    pub kind: Kind,
}

#[derive(Debug, Default, Serialize)]
pub struct Plan {
    pub edits: BTreeMap<PathBuf, Vec<Edit>>,
    pub files: BTreeMap<PathBuf, PathBuf>,
    pub folders: BTreeMap<PathBuf, PathBuf>,
    pub findings: Vec<Finding>,
}

pub fn apply_edits(src: &str, edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let mut out = src.to_string();
    for e in sorted {
        out.replace_range(e.range.clone(), &e.new);
    }
    out
}

fn kinds_str<'a>(ks: impl IntoIterator<Item = &'a Kind>) -> String {
    ks.into_iter()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

pub fn build(p: &Project, cfg: &Config) -> Plan {
    let (files, folders, rename_findings) = crate::paths::plan_renames(p, cfg);
    let mut table: HashMap<&str, BTreeSet<Kind>> = HashMap::new();
    for s in &p.scans {
        for o in &s.occs {
            if let Cap::Def(k) = o.cap {
                table.entry(&s.src[o.range.clone()]).or_default().insert(k);
            }
        }
    }
    let warn = |plan: &mut Plan,
                path: &PathBuf,
                (line, col): (usize, usize),
                code: &'static str,
                message: String| {
        plan.findings.push(Finding {
            path: path.clone(),
            line,
            col,
            severity: Severity::Warning,
            code,
            message,
        });
    };
    // files are independent once the name table exists: plan each one in parallel
    use rayon::prelude::*;
    let per_file: Vec<Plan> = p.scans.par_iter().map(|s| {
        let mut plan = Plan::default();
        if let Some(problem) = s.problem {
            let msg = if problem == "not-utf8" { "file is not UTF-8; skipped" } else { "file has syntax errors; skipped" };
            warn(&mut plan, &s.rel, (0, 0), problem, msg.into());
        }
        for &(at, lang) in &s.skipped {
            let msg = format!("embedded {lang} has syntax errors; skipped");
            warn(&mut plan, &s.rel, s.line_col(at), "parse-error", msg);
        }
        let rule = &cfg.rules[s.rule];
        for o in &s.occs {
            let t = &s.src[o.range.clone()];
            let relative = t.starts_with("./") || t.starts_with("../");
            if (o.cap == Cap::Import && relative) || o.cap == Cap::Include {
                // `#include "x.h"` is relative to the including file even without `./`
                let spec = if relative { t.to_string() } else { format!("./{t}") };
                let rewritten = crate::paths::rewrite_specifier(&s.rel, &spec, &files, &folders)
                    .map(|n| if relative { n } else { n.trim_start_matches("./").to_string() });
                if let Some(new) = rewritten {
                    let edit = Edit { range: o.range.clone(), old: t.to_string(), new, kind: Kind::File };
                    plan.edits.entry(s.rel.clone()).or_default().push(edit);
                } else if let Some(h) = find(t, &cfg.pairs, rule.mode).into_iter().find(|h| matches!(h.kind, HitKind::Rename(_))) {
                    let at = s.line_col(o.range.start + h.range.start);
                    let word = &t[h.range.clone()];
                    let msg = format!("relative import \"{t}\" contains \"{word}\" but its target is not renamed; not rewritten");
                    warn(&mut plan, &s.rel, at, "import", msg);
                }
                continue;
            }
            let hits: Vec<_> = find(t, &cfg.pairs, rule.mode)
                .into_iter()
                .filter(|h| !cfg.keep.contains(&t[token(t, h.range.clone())]))
                .collect();
            let Some(first) = hits.first() else { continue };
            let at = s.line_col(o.range.start + first.range.start);
            let renames = hits.iter().any(|h| matches!(h.kind, HitKind::Rename(_)));
            let kind = match o.cap {
                Cap::Text(k) if rule.kinds.contains(&k) => k,
                Cap::Text(_) => continue,
                Cap::Include => continue,
                Cap::Import => {
                    if renames {
                        let word = &t[first.range.clone()];
                        warn(&mut plan, &s.rel, at, "import", format!("import \"{t}\" contains \"{word}\"; imports are not renamed"));
                    }
                    continue;
                }
                Cap::Def(_) | Cap::Name => match table.get(t) {
                    // ponytail: name-level decision, no scopes; same name = same decision project-wide
                    None => {
                        if renames {
                            warn(&mut plan, &s.rel, at, "external", format!("\"{t}\" is not defined in the project; not renamed"));
                        }
                        continue;
                    }
                    Some(ks) if ks.is_subset(&rule.kinds) => *ks.first().unwrap(),
                    Some(ks) if !ks.is_disjoint(&rule.kinds) => {
                        if renames {
                            let on = kinds_str(ks.intersection(&rule.kinds));
                            let msg = format!("\"{t}\" is defined as {}; only {on} enabled; not renamed", kinds_str(ks));
                            warn(&mut plan, &s.rel, at, "ambiguous", msg);
                        }
                        continue;
                    }
                    Some(_) => continue,
                },
            };
            for h in hits {
                let abs = o.range.start + h.range.start..o.range.start + h.range.end;
                let hit_text = &t[h.range.clone()];
                match h.kind {
                    HitKind::Rename(new) => plan.edits.entry(s.rel.clone()).or_default().push(Edit {
                        range: abs,
                        old: hit_text.to_string(),
                        new,
                        kind,
                    }),
                    HitKind::Possible => {
                        let tok = &t[token(t, h.range.clone())];
                        let msg = format!("possible match \"{hit_text}\" inside \"{tok}\"; set match = \"substring\" to rename");
                        warn(&mut plan, &s.rel, s.line_col(abs.start), "possible", msg);
                    }
                    HitKind::MixedCase => {
                        let msg = format!("\"{hit_text}\" has mixed case; not renamed");
                        warn(&mut plan, &s.rel, s.line_col(abs.start), "mixed-case", msg);
                    }
                }
            }
        }
        // renames in contract languages change something outside the repo
        if let Some(what) = crate::lang::Lang::from_path(&s.rel).and_then(|l| l.spec().contract) {
            let edits = plan.edits.get(&s.rel).cloned().unwrap_or_default();
            for e in edits.iter().filter(|e| !matches!(e.kind, Kind::Comment | Kind::Text)) {
                let msg = format!("renaming \"{}\" changes a {what} contract", e.old);
                warn(&mut plan, &s.rel, s.line_col(e.range.start), "contract", msg);
            }
        }
        plan
    }).collect();
    let mut plan = Plan {
        files,
        folders,
        findings: rename_findings,
        ..Default::default()
    };
    for f in per_file {
        plan.edits.extend(f.edits);
        plan.findings.extend(f.findings);
    }
    for (old, new) in &plan.files {
        let what = crate::lang::Lang::from_path(old).and_then(|l| l.spec().contract);
        if let Some(what) = what.filter(|_| old.file_name() != new.file_name()) {
            plan.findings.push(Finding {
                path: old.clone(),
                line: 0,
                col: 0,
                severity: Severity::Warning,
                code: "contract",
                message: format!("renaming this file changes a {what} contract"),
            });
        }
    }
    for edits in plan.edits.values_mut() {
        edits.sort_by_key(|e| e.range.start);
    }
    plan.findings
        .sort_by(|a, b| (&a.path, a.line, a.col).cmp(&(&b.path, b.line, b.col)));
    plan
}

/// Existing occurrences of the target word: what a forward run would collide with.
/// Two kinds: target-word hits a reverse run would rename (forward would not be undoable),
/// and existing names, of any kind or external, equal to a name forward would produce (duplicates).
pub fn collisions(p: &Project, cfg: &Config, plan: &Plan) -> Vec<Finding> {
    let rev = build(p, &cfg.reversed());
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |out: &mut Vec<Finding>, s: &crate::scan::FileScan, at: usize| {
        let (line, col) = s.line_col(at);
        if seen.insert((s.rel.clone(), line, col)) {
            let message = format!(
                "\"{}\" already exists; add it to keep or rename it",
                &s.src[token(&s.src, at..at)]
            );
            out.push(Finding {
                path: s.rel.clone(),
                line,
                col,
                severity: Severity::Error,
                code: "collision",
                message,
            });
        }
    };
    for (path, edits) in &rev.edits {
        for e in edits {
            push(&mut out, p.scan(path), e.range.start);
        }
    }
    use rayon::prelude::*;
    let is_ident = |c: Cap| matches!(c, Cap::Def(_) | Cap::Name);
    // plan.edits are sorted by start (see build)
    let edits_in = |s: &crate::scan::FileScan, r: &Range<usize>| -> &[Edit] {
        let all = plan.edits.get(&s.rel).map(Vec::as_slice).unwrap_or(&[]);
        let from = all.partition_point(|e| e.range.start < r.start);
        let n = all[from..]
            .iter()
            .take_while(|e| e.range.end <= r.end)
            .count();
        &all[from..from + n]
    };
    // every identifier text forward would produce
    let produced: std::collections::HashSet<String> = p
        .scans
        .par_iter()
        .flat_map_iter(|s| {
            s.occs
                .iter()
                .filter(|o| is_ident(o.cap))
                .filter_map(move |o| {
                    let inside = edits_in(s, &o.range);
                    (!inside.is_empty()).then(|| {
                        let mut t = s.src[o.range.clone()].to_string();
                        for e in inside.iter().rev() {
                            t.replace_range(
                                e.range.start - o.range.start..e.range.end - o.range.start,
                                &e.new,
                            );
                        }
                        t
                    })
                })
        })
        .collect();
    // existing, untouched identifiers equal to one of them
    let clashes: Vec<(&crate::scan::FileScan, usize)> = p
        .scans
        .par_iter()
        .flat_map_iter(|s| {
            s.occs
                .iter()
                .filter(|o| is_ident(o.cap))
                .filter(|o| {
                    let t = &s.src[o.range.clone()];
                    produced.contains(t)
                        && !cfg.keep.contains(t)
                        && edits_in(s, &o.range).is_empty()
                })
                .map(move |o| (s, o.range.start))
        })
        .collect();
    for (s, at) in clashes {
        push(&mut out, s, at);
    }
    // files that only move with their folder are covered by the folder's finding
    let own = rev
        .files
        .iter()
        .filter(|(o, n)| o.file_name() != n.file_name())
        .map(|(o, _)| o);
    for old in own.chain(rev.folders.keys()) {
        let message = format!(
            "\"{}\" already exists; add it to keep or rename it",
            old.display()
        );
        out.push(Finding {
            path: old.clone(),
            line: 0,
            col: 0,
            severity: Severity::Error,
            code: "collision",
            message,
        });
    }
    out
}

/// Every planned change, reported as an error: what `lint` fails on.
pub fn lint_findings(p: &Project, plan: &Plan) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, edits) in &plan.edits {
        let s = p.scan(path);
        for e in edits {
            let (line, col) = s.line_col(e.range.start);
            let message = format!("\"{}\" → \"{}\" ({})", e.old, e.new, e.kind.as_str());
            out.push(Finding {
                path: path.clone(),
                line,
                col,
                severity: Severity::Error,
                code: "rename",
                message,
            });
        }
    }
    for (old, new) in plan.files.iter().chain(&plan.folders) {
        let message = format!("rename to {}", new.display());
        out.push(Finding {
            path: old.clone(),
            line: 0,
            col: 0,
            severity: Severity::Error,
            code: "rename",
            message,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn plan_for(
        files: &[(&str, &str)],
        kinds: &str,
        keep: &str,
    ) -> (tempfile::TempDir, Project, Config, Plan) {
        let d = tempfile::tempdir().unwrap();
        for (f, s) in files {
            let p = d.path().join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, s).unwrap();
        }
        let cfg = format!(
            "keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = {kinds}\n"
        );
        let c = Config::parse(&cfg).unwrap();
        let p = crate::scan::project(d.path(), &c);
        let pl = build(&p, &c);
        (d, p, c, pl)
    }
    fn out(p: &Project, plan: &Plan, f: &str) -> String {
        let s = p.scans.iter().find(|s| s.rel == Path::new(f)).unwrap();
        apply_edits(
            &s.src,
            plan.edits
                .get(Path::new(f))
                .map(Vec::as_slice)
                .unwrap_or(&[]),
        )
    }
    fn codes(plan: &Plan) -> Vec<(usize, usize, &str)> {
        plan.findings
            .iter()
            .map(|f| (f.line, f.col, f.code))
            .collect()
    }

    const EX: &str = "const bla = (BLA: string) => { Bla: BLA };\n";
    #[test]
    fn example_all_kinds() {
        let (_d, p, _, pl) = plan_for(&[("a.ts", EX)], r#"["function","parameter","field"]"#, "[]");
        assert_eq!(
            out(&p, &pl, "a.ts"),
            "const hello = (HELLO: string) => { Hello: HELLO };\n"
        );
    }
    #[test]
    fn disabled_kind_untouched_silently() {
        let (_d, p, _, pl) = plan_for(&[("a.ts", EX)], r#"["function"]"#, "[]");
        assert_eq!(
            out(&p, &pl, "a.ts"),
            "const hello = (BLA: string) => { Bla: BLA };\n"
        );
        assert!(pl.findings.is_empty());
    }
    #[test]
    fn undefined_name_is_external() {
        let (_d, _, _, pl) = plan_for(
            &[("a.ts", "import { blaHelper } from \"lib\";\nblaHelper();\n")],
            r#"["function","variable"]"#,
            "[]",
        );
        assert_eq!(codes(&pl), vec![(1, 10, "external"), (2, 1, "external")]);
    }
    #[test]
    fn mixed_kinds_is_ambiguous() {
        let (_d, _, _, pl) = plan_for(
            &[
                ("a.ts", "type Bla = number;\n"),
                ("b.ts", "const Bla = 1;\n"),
            ],
            r#"["variable"]"#,
            "[]",
        );
        assert_eq!(pl.edits.len(), 0);
        assert!(pl.findings.iter().all(|f| f.code == "ambiguous") && pl.findings.len() == 2);
    }
    #[test]
    fn keep_is_untouched() {
        let (_d, p, _, pl) = plan_for(
            &[("a.ts", "const blaKeep = 1; const bla = 2;\n")],
            r#"["variable"]"#,
            r#"["blaKeep"]"#,
        );
        assert_eq!(
            out(&p, &pl, "a.ts"),
            "const blaKeep = 1; const hello = 2;\n"
        );
    }
    #[test]
    fn possible_and_import_warnings() {
        let (_d, _, _, pl) = plan_for(
            &[
                ("a.ts", "const tabla = 1;\n"),
                ("b.ts", "import x from \"bla-lib\";\n"),
            ],
            r#"["variable"]"#,
            "[]",
        );
        assert_eq!(codes(&pl), vec![(1, 9, "possible"), (1, 16, "import")]);
    }
    #[test]
    fn unicode_before_hit() {
        let (_d, p, _, pl) = plan_for(
            &[("a.ts", "const café = 1; const bla = 2;\n")],
            r#"["variable"]"#,
            "[]",
        );
        assert_eq!(out(&p, &pl, "a.ts"), "const café = 1; const hello = 2;\n");
    }
    #[test]
    fn collision_detected() {
        let (_d, p, c, _) = plan_for(
            &[("a.ts", "const hello = 1; const bla = 2;\n")],
            r#"["variable"]"#,
            "[]",
        );
        let pl = build(&p, &c);
        let f = collisions(&p, &c, &pl);
        assert_eq!(
            (f.len(), f[0].line, f[0].col, f[0].code, f[0].severity),
            (1, 1, 7, "collision", Severity::Error)
        );
    }
    #[test]
    fn relative_import_follows_rename() {
        let (_d, p, _, pl) = plan_for(
            &[
                ("src/bla/bla.ts", "export const bla = 1;\n"),
                ("src/main.ts", "import { bla } from \"./bla/bla\";\n"),
            ],
            r#"["variable","file","folder"]"#,
            "[]",
        );
        assert_eq!(
            out(&p, &pl, "src/main.ts"),
            "import { hello } from \"./hello/hello\";\n"
        );
    }
    #[test]
    fn collision_with_external_target() {
        let src = "import { hello } from \"lib\";\nfunction bla() { return hello(); }\nbla();\n";
        let (_d, p, c, pl) = plan_for(
            &[("a.ts", src)],
            r#"["function","variable","parameter","type","field"]"#,
            "[]",
        );
        assert!(
            collisions(&p, &c, &pl)
                .iter()
                .any(|f| f.code == "collision")
        );
    }
    #[test]
    fn collision_with_disabled_kind_target() {
        let (_d, p, c, pl) = plan_for(
            &[("a.ts", "const hello = 1;\nfunction bla() {}\nbla();\n")],
            r#"["function"]"#,
            "[]",
        );
        assert!(
            collisions(&p, &c, &pl)
                .iter()
                .any(|f| f.code == "collision" && f.line == 1)
        );
    }
    #[test]
    fn destructuring_follows_field() {
        let src = "interface Opts { blaSize: number }\nfunction f(o: Opts) { const { blaSize } = o; return blaSize; }\nfunction g({ blaSize }: Opts) { return blaSize; }\n";
        let (_d, p, _, pl) = plan_for(&[("a.ts", src)], r#"["field"]"#, "[]");
        assert_eq!(out(&p, &pl, "a.ts"), src.replace("blaSize", "helloSize"));
    }
    #[test]
    fn unrewritten_relative_import_warns() {
        let (_d, _, _, pl) = plan_for(
            &[("a.ts", "import x from \"./bla\";\n")],
            r#"["variable","file"]"#,
            "[]",
        );
        assert_eq!(codes(&pl), vec![(1, 18, "import")]);
    }
    #[test]
    fn yaml_block_scalar_is_string() {
        let (_d, p, _, pl) = plan_for(
            &[("v.yml", "script: |\n  run bla now\n")],
            r#"["string"]"#,
            "[]",
        );
        assert_eq!(out(&p, &pl, "v.yml"), "script: |\n  run hello now\n");
    }
    #[test]
    fn parse_error_is_warning() {
        let (_d, _, _, pl) = plan_for(&[("a.ts", "const bla = ;")], r#"["variable"]"#, "[]");
        assert_eq!(codes(&pl), vec![(0, 0, "parse-error")]);
    }
}
