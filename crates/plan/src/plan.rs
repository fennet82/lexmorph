//! Turns scans into a plan: the edits, the renames and the findings that explain what was left.

#![forbid(unsafe_code)]

pub mod apply;
pub mod collisions;
pub mod coverage;
pub mod decide;
pub mod finding;
pub mod paths;
#[cfg(test)]
mod testkit;

use crate::decide::{Decision, Table, decide};
use crate::finding::{Code, Finding};
use config::{Config, Kind, Rule};
use rayon::prelude::*;
use scan::{Capture, File, Occurrence, Problem, Project};
use serde::Serialize;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};
use words::{Hit, HitKind, find, token};

/// One text replacement in a file.
#[derive(Clone, Debug, Serialize)]
pub struct Edit {
    /// Byte range of the replaced text.
    pub range: Range<usize>,
    /// The text being replaced.
    pub old: String,
    /// The replacement.
    pub new: String,
    /// What was renamed.
    pub kind: Kind,
}

/// Everything a run would change, and the findings explaining what it would not.
#[derive(Debug, Default, Serialize)]
pub struct Plan {
    /// Edits per file, sorted by position.
    pub edits: BTreeMap<PathBuf, Vec<Edit>>,
    /// File renames, old → new path.
    pub files: BTreeMap<PathBuf, PathBuf>,
    /// Folder renames, old → new path.
    pub folders: BTreeMap<PathBuf, PathBuf>,
    /// Findings, sorted by path and position.
    pub findings: Vec<Finding>,
}

/// Returns `source` with `edits` applied (edits must not overlap).
#[must_use]
pub fn apply_edits(source: &str, edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|edit| std::cmp::Reverse(edit.range.start));
    let mut out = source.to_owned();
    for edit in sorted {
        out.replace_range(edit.range.clone(), &edit.new);
    }
    out
}

/// What every file's plan needs from the whole project.
struct Shared<'a> {
    /// The config.
    config: &'a Config,
    /// Every defined name and its kinds.
    table: Table<'a>,
    /// Planned file renames.
    files: &'a BTreeMap<PathBuf, PathBuf>,
    /// Planned folder renames.
    folders: &'a BTreeMap<PathBuf, PathBuf>,
}

/// Plans the rename for a scanned project.
#[must_use]
pub fn build(project: &Project, config: &Config) -> Plan {
    let (files, folders, rename_findings) = paths::plan_renames(project, config);
    let shared = Shared {
        config,
        table: definitions(project),
        files: &files,
        folders: &folders,
    };
    // files are independent once the name table exists
    let per_file: Vec<Plan> = project
        .scans
        .par_iter()
        .map(|scan| plan_file(scan, &shared))
        .collect();
    let mut plan = Plan {
        findings: rename_findings,
        ..Plan::default()
    };
    for file_plan in per_file {
        plan.edits.extend(file_plan.edits);
        plan.findings.extend(file_plan.findings);
    }
    for (old, new) in &files {
        contract_rename(&mut plan, config, old, new);
    }
    for edits in plan.edits.values_mut() {
        edits.sort_by_key(|edit| edit.range.start);
    }
    plan.findings.sort_by(|left, right| {
        (&left.path, left.line, left.column).cmp(&(&right.path, right.line, right.column))
    });
    Plan {
        files,
        folders,
        ..plan
    }
}

/// Every defined name in the project and the kinds it is defined as.
fn definitions(project: &Project) -> Table<'_> {
    let mut table = Table::default();
    let definitions = project.scans.iter().flat_map(|scan| {
        scan.occurrences
            .iter()
            .filter_map(|occurrence| match occurrence.capture {
                Capture::Def(kind) => Some((scan.source.get(occurrence.range.clone())?, kind)),
                Capture::Name
                | Capture::Class
                | Capture::Text(_)
                | Capture::Import
                | Capture::Module
                | Capture::Include
                | Capture::Skip => None,
            })
    });
    for (name, kind) in definitions {
        table.entry(name).or_default().insert(kind);
    }
    table
}

/// Warns when moving `old` to `new` renames a file of a contract language.
fn contract_rename(plan: &mut Plan, config: &Config, old: &Path, new: &Path) {
    let what = config::languages::contract(&config.languages, old);
    if let Some(what) = what.filter(|_| old.file_name() != new.file_name()) {
        let message = format!("renaming this file changes the {what} contract");
        warn(plan, old, (0, 0), Code::Contract, message);
    }
}

/// Records a finding at `at`, a line and column.
fn warn(plan: &mut Plan, path: &Path, at: (usize, usize), code: Code, message: String) {
    plan.findings.push(Finding::new(path, at, code, message));
}

/// Plans one file: its edits and the findings explaining what it leaves.
fn plan_file(scan: &File, shared: &Shared<'_>) -> Plan {
    let mut plan = Plan::default();
    if let Some(problem) = &scan.problem {
        let (code, message) = match problem {
            Problem::Unreadable => (Code::Unreadable, "file could not be read; skipped".into()),
            Problem::NotUtf8 => (Code::NotUtf8, "file is not UTF-8; skipped".into()),
            Problem::ParseError => (Code::ParseError, "file has syntax errors; skipped".into()),
            Problem::Grammar(why) => (
                Code::Internal,
                format!(
                    "lexmorph could not load this language ({why}; a bug: please report); skipped"
                ),
            ),
        };
        warn(&mut plan, &scan.relative_path, (0, 0), code, message);
    }
    for &(at, language) in &scan.skipped {
        let message = format!("embedded {language} has syntax errors; skipped");
        warn(
            &mut plan,
            &scan.relative_path,
            scan.line_column(at),
            Code::ParseError,
            message,
        );
    }
    let Some(rule) = shared.config.rules.get(scan.rule) else {
        return plan;
    };
    for occurrence in &scan.occurrences {
        plan_occurrence(&mut plan, scan, occurrence, rule, shared);
    }
    // renames in contract languages change something outside the repo
    if let Some(what) = config::languages::contract(&shared.config.languages, &scan.relative_path) {
        let edits = plan
            .edits
            .get(&scan.relative_path)
            .cloned()
            .unwrap_or_default();
        for edit in edits
            .iter()
            .filter(|edit| !matches!(edit.kind, Kind::Comment | Kind::Text))
        {
            let message = format!("renaming \"{}\" changes the {what} contract", edit.old);
            warn(
                &mut plan,
                &scan.relative_path,
                scan.line_column(edit.range.start),
                Code::Contract,
                message,
            );
        }
    }
    plan
}

/// Plans one occurrence: edits for its renamed words, or a warning saying why not.
fn plan_occurrence(
    plan: &mut Plan,
    scan: &File,
    occurrence: &Occurrence,
    rule: &Rule,
    shared: &Shared<'_>,
) {
    let Some(snippet) = scan.source.get(occurrence.range.clone()) else {
        return;
    };
    let relative = snippet.starts_with("./") || snippet.starts_with("../");
    if (occurrence.capture == Capture::Import && relative) || occurrence.capture == Capture::Include
    {
        plan_path_reference(plan, scan, occurrence, snippet, rule, shared);
        return;
    }
    let text = |range: Range<usize>| snippet.get(range).unwrap_or_default();
    let hits: Vec<_> = find(snippet, &shared.config.pairs, rule.mode)
        .into_iter()
        .filter(|hit| {
            !shared
                .config
                .keep
                .contains(text(token(snippet, hit.range.clone())))
        })
        .collect();
    let Some(first) = hits.first() else { return };
    let renames = hits
        .iter()
        .any(|hit| matches!(hit.kind, HitKind::Rename(_)));
    if let Some((offset, message)) = library_name(scan, occurrence, snippet, first) {
        if renames {
            let at = scan.line_column(occurrence.range.start + offset);
            warn(plan, &scan.relative_path, at, Code::External, message);
        }
        return;
    }
    let kind = match decide(
        occurrence.capture,
        snippet,
        text(first.range.clone()),
        &shared.table,
        rule,
        shared.config,
    ) {
        Decision::Rename(renamed_kind) => renamed_kind,
        Decision::Leave => return,
        Decision::Warn(code, message) => {
            if renames {
                warn(
                    plan,
                    &scan.relative_path,
                    scan.line_column(occurrence.range.start + first.range.start),
                    code,
                    message,
                );
            }
            return;
        }
    };
    for hit in hits {
        let absolute =
            occurrence.range.start + hit.range.start..occurrence.range.start + hit.range.end;
        let old = text(hit.range.clone());
        let at = scan.line_column(absolute.start);
        match hit.kind {
            HitKind::Rename(new) => {
                let edit = Edit {
                    range: absolute,
                    old: old.to_owned(),
                    new,
                    kind,
                };
                plan.edits
                    .entry(scan.relative_path.clone())
                    .or_default()
                    .push(edit);
            }
            HitKind::Possible => {
                let token = text(token(snippet, hit.range.clone()));
                let message = format!(
                    "possible match \"{old}\" inside \"{token}\"; set match = \"substring\" to rename"
                );
                warn(plan, &scan.relative_path, at, Code::Possible, message);
            }
            HitKind::MixedCase => {
                warn(
                    plan,
                    &scan.relative_path,
                    at,
                    Code::MixedCase,
                    format!("\"{old}\" has mixed case; not renamed"),
                );
            }
        }
    }
}

/// Where in `snippet` to warn, and why, if a library owns the name or what it is a member of.
fn library_name(
    scan: &File,
    occurrence: &Occurrence,
    snippet: &str,
    first: &Hit,
) -> Option<(usize, String)> {
    if occurrence.capture != Capture::Name {
        return None;
    }
    if is_library_name(scan, snippet) {
        let message = format!("\"{snippet}\" comes from a library import; not renamed");
        return Some((first.range.start, message));
    }
    let receiver = receiver_root(&scan.source, occurrence.range.start)
        .filter(|receiver| scan.externals.contains_key(*receiver))?;
    let message = format!(
        "\"{snippet}\" is a member of \"{receiver}\", which comes from a library import; not renamed"
    );
    Some((0, message))
}

/// Whether `name` is bound by a library import here and nothing in this file redefines it.
fn is_library_name(scan: &File, name: &str) -> bool {
    scan.externals.contains_key(name)
        && !scan.occurrences.iter().any(|occurrence| {
            matches!(occurrence.capture, Capture::Def(_))
                && scan.source.get(occurrence.range.clone()) == Some(name)
        })
}

/// The first name of the member chain before `start` (`chart` in `chart.options.x`).
///
/// `None` when `start` is not reached through `.`, `?.` or `->`, or the chain starts with a call
/// or an index (`load().x`), whose receiver cannot be read from the text.
fn receiver_root(source: &str, start: usize) -> Option<&str> {
    let before = source.get(..start)?;
    let chain = before
        .strip_suffix("?.")
        .or_else(|| before.strip_suffix('.'))
        .or_else(|| before.strip_suffix("->"))?;
    let in_chain =
        |character: char| character.is_alphanumeric() || matches!(character, '_' | '$' | '.' | '?');
    let begin = chain
        .char_indices()
        .rev()
        .find(|&(_, character)| !in_chain(character))
        .map_or(0, |(index, character)| index + character.len_utf8());
    let root = chain.get(begin..)?.split(['.', '?']).next()?;
    (!root.is_empty()).then_some(root)
}

/// Rewrites a relative import or include `snippet` whose target moves, or warns when it can't.
fn plan_path_reference(
    plan: &mut Plan,
    scan: &File,
    occurrence: &Occurrence,
    snippet: &str,
    rule: &Rule,
    shared: &Shared<'_>,
) {
    let relative = snippet.starts_with("./") || snippet.starts_with("../");
    let path = snippet.replace("%20", " ");
    // what `rewrite_specifier` needs in front: `/x` starts at the project root, and
    // `#include "x.h"` is relative to the including file even without `./`
    let (from, prefix) = match path.starts_with('/') {
        true => (Path::new(""), "."),
        false if relative => (scan.relative_path.as_path(), ""),
        false => (scan.relative_path.as_path(), "./"),
    };
    let specifier = format!("{prefix}{path}");
    let rewritten = paths::rewrite_specifier(from, &specifier, shared.files, shared.folders).map(
        |rewritten_path| {
            let new = rewritten_path
                .strip_prefix(prefix)
                .unwrap_or(&rewritten_path);
            if snippet.contains("%20") {
                new.replace(' ', "%20")
            } else {
                new.to_owned()
            }
        },
    );
    if let Some(new) = rewritten {
        let edit = Edit {
            range: occurrence.range.clone(),
            old: snippet.to_owned(),
            new,
            kind: Kind::File,
        };
        plan.edits
            .entry(scan.relative_path.clone())
            .or_default()
            .push(edit);
        return;
    }
    let hit = find(snippet, &shared.config.pairs, rule.mode)
        .into_iter()
        .find(|hit| matches!(hit.kind, HitKind::Rename(_)));
    if let Some(hit) = hit {
        let word = snippet.get(hit.range.clone()).unwrap_or(snippet);
        let message = format!(
            "relative import \"{snippet}\" contains \"{word}\" but its target is not renamed; not rewritten"
        );
        warn(
            plan,
            &scan.relative_path,
            scan.line_column(occurrence.range.start + hit.range.start),
            Code::Import,
            message,
        );
    }
}

#[cfg(test)]
mod tests;
