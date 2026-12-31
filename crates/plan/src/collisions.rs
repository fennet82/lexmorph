//! Refuses renames whose new name already exists, and the `lint` findings.

use crate::finding::{Code, Finding};
use crate::{Edit, Plan, build};
use config::{Config, Kind};
use rayon::prelude::*;
use scan::{Capture, Project};
use std::collections::HashMap;
use std::ops::Range;
use words::token;

/// Errors for every rename whose result already exists in the project.
#[must_use]
pub fn collisions(project: &Project, config: &Config, plan: &Plan) -> Vec<Finding> {
    let reversed_plan = build(project, &config.reversed());
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut push = |out: &mut Vec<Finding>, scan: &scan::File, at: usize| {
        let (line, column) = scan.line_column(at);
        if seen.insert((scan.relative_path.clone(), line, column)) {
            let message = format!(
                "\"{}\" already exists; add it to keep or rename it",
                scan.source
                    .get(token(&scan.source, at..at))
                    .unwrap_or_default()
            );
            out.push(Finding::new(
                &scan.relative_path,
                (line, column),
                Code::Collision,
                message,
            ));
        }
    };
    for (path, edits) in &reversed_plan.edits {
        let Some(scan) = project.scan(path) else {
            continue;
        };
        // a target word that is itself renamed away (a chain or swap) frees its name
        for edit in edits
            .iter()
            .filter(|edit| edits_in(plan, scan, &edit.range).is_empty())
        {
            push(&mut out, scan, edit.range.start);
        }
    }
    // every identifier text forward would produce
    let produced: std::collections::HashSet<String> = project
        .scans
        .par_iter()
        .flat_map_iter(|scan| {
            scan.occurrences
                .iter()
                .filter(|occurrence| is_identifier(occurrence.capture))
                .filter_map(move |occurrence| {
                    let inside = edits_in(plan, scan, &occurrence.range);
                    (!inside.is_empty()).then(|| after_edits(scan, &occurrence.range, inside))
                })
        })
        .collect();
    // existing, untouched identifiers equal to one of them
    let clashes: Vec<(&scan::File, usize)> = project
        .scans
        .par_iter()
        .flat_map_iter(|scan| {
            scan.occurrences
                .iter()
                .filter(|occurrence| is_identifier(occurrence.capture))
                .filter(|occurrence| {
                    let text = scan
                        .source
                        .get(occurrence.range.clone())
                        .unwrap_or_default();
                    produced.contains(text)
                        && !config.keep.contains(text)
                        && edits_in(plan, scan, &occurrence.range).is_empty()
                })
                .map(move |occurrence| (scan, occurrence.range.start))
        })
        .collect();
    for (scan, at) in clashes {
        push(&mut out, scan, at);
    }
    out.extend(path_collisions(&reversed_plan, plan));
    out.extend(merges(project, plan, Untouched::Reported));
    out
}

/// Whether `capture` is a name in code or markup, not text or a path.
const fn is_identifier(capture: Capture) -> bool {
    matches!(capture, Capture::Def(_) | Capture::Name | Capture::Class)
}

/// The edits inside `range`; a file's edits are sorted by start (see [`build`]).
fn edits_in<'a>(plan: &'a Plan, scan: &scan::File, range: &Range<usize>) -> &'a [Edit] {
    let all = plan
        .edits
        .get(&scan.relative_path)
        .map_or(&[][..], Vec::as_slice);
    let from = all.partition_point(|edit| edit.range.start < range.start);
    let rest = all.get(from..).unwrap_or_default();
    let count = rest
        .iter()
        .take_while(|edit| edit.range.end <= range.end)
        .count();
    rest.get(..count).unwrap_or_default()
}

/// Whether [`merges`] looks at names the plan leaves alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Untouched {
    /// They count: renaming `bla` to an existing `hello` merges the two.
    Included,
    /// [`collisions`] reports them already, project-wide.
    Reported,
}

/// Errors for different names one file defines that would end up as the same name.
#[must_use]
pub fn merges(project: &Project, plan: &Plan, untouched: Untouched) -> Vec<Finding> {
    project
        .scans
        .iter()
        .filter(|scan| plan.edits.contains_key(&scan.relative_path))
        .flat_map(|scan| merges_in(scan, plan, untouched))
        .collect()
}

/// [`merges`] for one file.
fn merges_in(scan: &scan::File, plan: &Plan, untouched: Untouched) -> Vec<Finding> {
    // new name (selectors apart from code names) → the first old name that becomes it
    let mut owners: HashMap<(bool, String), &str> = HashMap::new();
    let mut out = Vec::new();
    for occurrence in &scan.occurrences {
        let Capture::Def(kind) = occurrence.capture else {
            continue;
        };
        let inside = edits_in(plan, scan, &occurrence.range);
        if inside.is_empty() && untouched == Untouched::Reported {
            continue;
        }
        let old = scan
            .source
            .get(occurrence.range.clone())
            .unwrap_or_default();
        let new = after_edits(scan, &occurrence.range, inside);
        let first = *owners
            .entry((kind == Kind::Selector, new.clone()))
            .or_insert(old);
        if first == old {
            continue;
        }
        let (line, column) = scan.line_column(occurrence.range.start);
        out.push(Finding::new(
            &scan.relative_path,
            (line, column),
            Code::Collision,
            format!(
                "\"{first}\" and \"{old}\" would both be \"{new}\"; add one to keep or rename it"
            ),
        ));
    }
    if untouched == Untouched::Included {
        out.extend(merges_into_used(scan, plan, &owners));
    }
    out
}

/// Errors for names the file only uses, such as imported ones, that a definition would now shadow.
fn merges_into_used(
    scan: &scan::File,
    plan: &Plan,
    owners: &HashMap<(bool, String), &str>,
) -> Vec<Finding> {
    scan.occurrences
        .iter()
        .filter(|occurrence| occurrence.capture == Capture::Name)
        .filter(|occurrence| edits_in(plan, scan, &occurrence.range).is_empty())
        // `x.hello` is a member, which a local name cannot shadow
        .filter(|occurrence| {
            let before = scan.source.get(..occurrence.range.start);
            let before = before.unwrap_or_default();
            ![".", "->", "::"].iter().any(|dot| before.ends_with(dot))
        })
        .filter_map(|occurrence| {
            let name = scan.source.get(occurrence.range.clone())?;
            let old = owners.get(&(false, name.to_owned()))?;
            (*old != name).then(|| {
                let message = format!(
                    "\"{old}\" would become \"{name}\", which this file already uses; add one to \
                     keep or rename it"
                );
                let at = scan.line_column(occurrence.range.start);
                Finding::new(&scan.relative_path, at, Code::Collision, message)
            })
        })
        .collect()
}

/// Errors for file and folder renames whose new path already exists and is not moved away.
fn path_collisions(reversed_plan: &Plan, plan: &Plan) -> Vec<Finding> {
    let mut out = Vec::new();
    // files that only move with their folder are covered by the folder's finding
    let own = reversed_plan
        .files
        .iter()
        .filter(|(old_path, new_path)| old_path.file_name() != new_path.file_name())
        .map(|(old_path, _)| old_path);
    let moved_away = |old: &&std::path::PathBuf| {
        plan.files.contains_key(*old) || plan.folders.contains_key(*old)
    };
    for old in own
        .chain(reversed_plan.folders.keys())
        .filter(|old| !moved_away(old))
    {
        let message = format!(
            "\"{}\" already exists; add it to keep or rename it",
            old.display()
        );
        out.push(Finding::new(old, (0, 0), Code::Collision, message));
    }
    out
}

/// Every planned change, reported as an error: what `lint` fails on.
#[must_use]
pub fn lint_findings(project: &Project, plan: &Plan) -> Vec<Finding> {
    let mut out = Vec::new();
    for (path, edits) in &plan.edits {
        let Some(scan) = project.scan(path) else {
            continue;
        };
        for edit in edits {
            let (line, column) = scan.line_column(edit.range.start);
            let message = format!(
                "\"{}\" → \"{}\" ({})",
                edit.old,
                edit.new,
                edit.kind.as_str()
            );
            out.push(Finding::new(path, (line, column), Code::Rename, message));
        }
    }
    for (old, new) in plan.files.iter().chain(&plan.folders) {
        let message = format!("rename to {}", new.display());
        out.push(Finding::new(old, (0, 0), Code::Rename, message));
    }
    out
}

/// The text at `range` once `inside`, the edits within it in order, are applied.
fn after_edits(scan: &scan::File, range: &Range<usize>, inside: &[Edit]) -> String {
    let mut text = scan
        .source
        .get(range.clone())
        .unwrap_or_default()
        .to_owned();
    for edit in inside.iter().rev() {
        text.replace_range(
            edit.range.start - range.start..edit.range.end - range.start,
            &edit.new,
        );
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::finding::Severity;
    use crate::testkit::*;

    #[test]
    fn collision_detected() {
        let (_dir, project, config, _) = plan_for(
            &[("a.ts", "const hello = 1; const bla = 2;\n")],
            r#"["variable"]"#,
            "[]",
        );
        let plan = build(&project, &config);
        let findings = collisions(&project, &config, &plan);
        assert_eq!(
            (
                findings.len(),
                findings[0].line,
                findings[0].column,
                findings[0].code.as_str(),
                findings[0].severity
            ),
            (1, 1, 7, "collision", Severity::Error)
        );
    }
    #[test]
    fn collision_with_external_target() {
        let source = "import { hello } from \"lib\";\nfunction bla() { return hello(); }\nbla();\n";
        let (_dir, project, config, plan) = plan_for(
            &[("a.ts", source)],
            r#"["function","variable","parameter","type","field"]"#,
            "[]",
        );
        assert!(
            collisions(&project, &config, &plan)
                .iter()
                .any(|finding| finding.code == "collision")
        );
    }
    #[test]
    fn a_name_the_file_only_uses_can_be_merged_into() {
        let source = "import { hello } from \"./b\";\nconst bla = 1;\nfoo.hello(bla + hello);\n";
        let (_dir, project, _, plan) = plan_for(&[("a.ts", source)], r#"["variable"]"#, "[]");
        let lines: Vec<usize> = merges(&project, &plan, Untouched::Included)
            .iter()
            .map(|finding| finding.line)
            .collect();
        assert_eq!(lines, [1, 3]);
    }
    #[test]
    fn members_named_like_the_new_name_are_not_merged_into() {
        let cases = [
            ("a.c", "int f(int bla) { return p->hello + bla; }\n"),
            ("a.rs", "fn f(bla: u8) { Other::hello(bla); }\n"),
        ];
        for case in cases {
            let (_dir, project, _, plan) = plan_for(&[case], r#"["parameter"]"#, "[]");
            assert_eq!(merges(&project, &plan, Untouched::Included).len(), 0);
        }
    }
    #[test]
    fn collision_with_disabled_kind_target() {
        let (_dir, project, config, plan) = plan_for(
            &[("a.ts", "const hello = 1;\nfunction bla() {}\nbla();\n")],
            r#"["function"]"#,
            "[]",
        );
        assert!(
            collisions(&project, &config, &plan)
                .iter()
                .any(|finding| finding.code == "collision" && finding.line == 1)
        );
    }
}
