//! Refuses renames whose new name already exists, and the `lint` findings.

use crate::config::Config;
use crate::core::finding::{Code, Finding, Severity};
use crate::core::plan::{Edit, Plan, build};
use crate::core::scan::{Cap, Project};
use crate::core::words::token;
use rayon::prelude::*;
use std::ops::Range;

/// Errors for every rename whose result already exists in the project.
#[must_use]
pub fn collisions(p: &Project, cfg: &Config, plan: &Plan) -> Vec<Finding> {
    let rev = build(p, &cfg.reversed());
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |out: &mut Vec<Finding>, s: &crate::core::scan::File, at: usize| {
        let (line, col) = s.line_col(at);
        if seen.insert((s.rel.clone(), line, col)) {
            let message = format!(
                "\"{}\" already exists; add it to keep or rename it",
                s.src.get(token(&s.src, at..at)).unwrap_or_default()
            );
            out.push(Finding {
                path: s.rel.clone(),
                line,
                col,
                severity: Severity::Error,
                code: Code::Collision,
                message,
            });
        }
    };
    // plan.edits are sorted by start (see build)
    let edits_in = |s: &crate::core::scan::File, r: &Range<usize>| -> &[Edit] {
        let all = plan.edits.get(&s.rel).map_or(&[][..], Vec::as_slice);
        let from = all.partition_point(|e| e.range.start < r.start);
        let rest = all.get(from..).unwrap_or_default();
        let n = rest.iter().take_while(|e| e.range.end <= r.end).count();
        rest.get(..n).unwrap_or_default()
    };
    for (path, edits) in &rev.edits {
        let Some(s) = p.scan(path) else { continue };
        // a target word that is itself renamed away (a chain or swap) frees its name
        for e in edits.iter().filter(|e| edits_in(s, &e.range).is_empty()) {
            push(&mut out, s, e.range.start);
        }
    }
    let is_ident = |c: Cap| matches!(c, Cap::Def(_) | Cap::Name | Cap::Class);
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
                        let mut t = s.src.get(o.range.clone()).unwrap_or_default().to_owned();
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
    let clashes: Vec<(&crate::core::scan::File, usize)> = p
        .scans
        .par_iter()
        .flat_map_iter(|s| {
            s.occs
                .iter()
                .filter(|o| is_ident(o.cap))
                .filter(|o| {
                    let t = s.src.get(o.range.clone()).unwrap_or_default();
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
    let moved_away = |old: &&std::path::PathBuf| {
        plan.files.contains_key(*old) || plan.folders.contains_key(*old)
    };
    for old in own.chain(rev.folders.keys()).filter(|old| !moved_away(old)) {
        let message = format!(
            "\"{}\" already exists; add it to keep or rename it",
            old.display()
        );
        out.push(Finding {
            path: old.clone(),
            line: 0,
            col: 0,
            severity: Severity::Error,
            code: Code::Collision,
            message,
        });
    }
    out
}

/// Every planned change, reported as an error: what `lint` fails on.
#[must_use]
pub fn lint_findings(p: &Project, plan: &Plan) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, edits) in &plan.edits {
        let Some(s) = p.scan(path) else { continue };
        for e in edits {
            let (line, col) = s.line_col(e.range.start);
            let message = format!("\"{}\" → \"{}\" ({})", e.old, e.new, e.kind.as_str());
            out.push(Finding {
                path: path.clone(),
                line,
                col,
                severity: Severity::Error,
                code: Code::Rename,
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
            code: Code::Rename,
            message,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::testkit::*;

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
            (
                f.len(),
                f[0].line,
                f[0].col,
                f[0].code.as_str(),
                f[0].severity
            ),
            (1, 1, 7, "collision", Severity::Error)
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
}
