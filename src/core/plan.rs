use crate::config::{Config, Kind};
use crate::core::scan::{Cap, Problem, Project};
use crate::core::words::{HitKind, find, token};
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

/// What a finding is about. Serialized and printed in kebab-case (`target-exists`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Code {
    Collision,
    TargetExists,
    External,
    Import,
    Ambiguous,
    Possible,
    MixedCase,
    Contract,
    FolderScope,
    ParseError,
    NotUtf8,
    Unreadable,
    Internal,
    Rename,
}

impl Code {
    pub fn as_str(self) -> &'static str {
        match self {
            Code::Collision => "collision",
            Code::TargetExists => "target-exists",
            Code::External => "external",
            Code::Import => "import",
            Code::Ambiguous => "ambiguous",
            Code::Possible => "possible",
            Code::MixedCase => "mixed-case",
            Code::Contract => "contract",
            Code::FolderScope => "folder-scope",
            Code::ParseError => "parse-error",
            Code::NotUtf8 => "not-utf8",
            Code::Unreadable => "unreadable",
            Code::Internal => "internal",
            Code::Rename => "rename",
        }
    }
}

impl std::fmt::Display for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

impl PartialEq<&str> for Code {
    fn eq(&self, other: &&str) -> bool {
        self.as_str() == *other
    }
}

#[derive(Clone, Debug, Serialize)]
pub struct Finding {
    pub path: PathBuf,
    pub line: usize,
    pub col: usize,
    pub severity: Severity,
    pub code: Code,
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
    let (files, folders, rename_findings) = crate::core::paths::plan_renames(p, cfg);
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
                code: Code,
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
            let (code, msg) = match problem {
                Problem::Unreadable => (Code::Unreadable, "file could not be read; skipped"),
                Problem::NotUtf8 => (Code::NotUtf8, "file is not UTF-8; skipped"),
                Problem::ParseError => (Code::ParseError, "file has syntax errors; skipped"),
                Problem::Grammar => (Code::Internal, "lexmorph could not load this language (a bug: please report); skipped"),
            };
            warn(&mut plan, &s.rel, (0, 0), code, msg.into());
        }
        for &(at, lang) in &s.skipped {
            let msg = format!("embedded {lang} has syntax errors; skipped");
            warn(&mut plan, &s.rel, s.line_col(at), Code::ParseError, msg);
        }
        let Some(rule) = cfg.rules.get(s.rule) else {
            return plan;
        };
        for o in &s.occs {
            let t = &s.src[o.range.clone()];
            let relative = t.starts_with("./") || t.starts_with("../");
            if (o.cap == Cap::Import && relative) || o.cap == Cap::Include {
                // `#include "x.h"` is relative to the including file even without `./`
                let spec = if relative { t.to_string() } else { format!("./{t}") };
                let rewritten = crate::core::paths::rewrite_specifier(&s.rel, &spec, &files, &folders)
                    .map(|n| if relative { n } else { n.trim_start_matches("./").to_string() });
                if let Some(new) = rewritten {
                    let edit = Edit { range: o.range.clone(), old: t.to_string(), new, kind: Kind::File };
                    plan.edits.entry(s.rel.clone()).or_default().push(edit);
                } else if let Some(h) = find(t, &cfg.pairs, rule.mode).into_iter().find(|h| matches!(h.kind, HitKind::Rename(_))) {
                    let at = s.line_col(o.range.start + h.range.start);
                    let word = &t[h.range.clone()];
                    let msg = format!("relative import \"{t}\" contains \"{word}\" but its target is not renamed; not rewritten");
                    warn(&mut plan, &s.rel, at, Code::Import, msg);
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
                        warn(&mut plan, &s.rel, at, Code::Import, format!("import \"{t}\" contains \"{word}\"; imports are not renamed"));
                    }
                    continue;
                }
                Cap::Def(_) | Cap::Name => match table.get(t) {
                    // ponytail: name-level decision, no scopes; same name = same decision project-wide
                    None => {
                        if renames {
                            warn(&mut plan, &s.rel, at, Code::External, format!("\"{t}\" is not defined in the project; not renamed"));
                        }
                        continue;
                    }
                    Some(ks) if ks.is_subset(&rule.kinds) => match ks.first() {
                        Some(&k) => k,
                        None => continue,
                    },
                    Some(ks) if !ks.is_disjoint(&rule.kinds) => {
                        if renames {
                            let on = kinds_str(ks.intersection(&rule.kinds));
                            let msg = format!("\"{t}\" is defined as {}; only {on} enabled; not renamed", kinds_str(ks));
                            warn(&mut plan, &s.rel, at, Code::Ambiguous, msg);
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
                        warn(&mut plan, &s.rel, s.line_col(abs.start), Code::Possible, msg);
                    }
                    HitKind::MixedCase => {
                        let msg = format!("\"{hit_text}\" has mixed case; not renamed");
                        warn(&mut plan, &s.rel, s.line_col(abs.start), Code::MixedCase, msg);
                    }
                }
            }
        }
        // renames in contract languages change something outside the repo
        if let Some(what) = crate::core::lang::Lang::from_path(&s.rel).and_then(|l| l.spec().contract) {
            let edits = plan.edits.get(&s.rel).cloned().unwrap_or_default();
            for e in edits.iter().filter(|e| !matches!(e.kind, Kind::Comment | Kind::Text)) {
                let msg = format!("renaming \"{}\" changes a {what} contract", e.old);
                warn(&mut plan, &s.rel, s.line_col(e.range.start), Code::Contract, msg);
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
        let what = crate::core::lang::Lang::from_path(old).and_then(|l| l.spec().contract);
        if let Some(what) = what.filter(|_| old.file_name() != new.file_name()) {
            plan.findings.push(Finding {
                path: old.clone(),
                line: 0,
                col: 0,
                severity: Severity::Warning,
                code: Code::Contract,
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
#[cfg(test)]
mod tests {
    use crate::core::testkit::*;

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
