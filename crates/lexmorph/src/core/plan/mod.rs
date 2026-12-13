//! Turns scans into a plan: the edits, the renames and the findings that explain what was left.

use crate::config::{Config, Kind, Rule};
use crate::core::decide::{Decision, Table, decide};
use crate::core::finding::{Code, Finding, Severity};
use crate::core::lang::Lang;
use crate::core::scan::{Cap, File, Occ, Problem, Project};
use crate::core::words::{HitKind, find, token};
use rayon::prelude::*;
use serde::Serialize;
use std::collections::BTreeMap;
use std::ops::Range;
use std::path::{Path, PathBuf};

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

/// Returns `src` with `edits` applied (edits must not overlap).
#[must_use]
pub fn apply_edits(src: &str, edits: &[Edit]) -> String {
    let mut sorted: Vec<&Edit> = edits.iter().collect();
    sorted.sort_by_key(|e| std::cmp::Reverse(e.range.start));
    let mut out = src.to_owned();
    for e in sorted {
        out.replace_range(e.range.clone(), &e.new);
    }
    out
}

/// What every file's plan needs from the whole project.
struct Shared<'a> {
    /// The config.
    cfg: &'a Config,
    /// Every defined name and its kinds.
    table: Table<'a>,
    /// Planned file renames.
    files: &'a BTreeMap<PathBuf, PathBuf>,
    /// Planned folder renames.
    folders: &'a BTreeMap<PathBuf, PathBuf>,
}

/// Plans the rename for a scanned project.
#[must_use]
pub fn build(p: &Project, cfg: &Config) -> Plan {
    let (files, folders, rename_findings) = crate::core::paths::plan_renames(p, cfg);
    let mut table = Table::default();
    for s in &p.scans {
        for o in &s.occs {
            if let (Cap::Def(k), Some(t)) = (o.cap, s.src.get(o.range.clone())) {
                table.entry(t).or_default().insert(k);
            }
        }
    }
    let shared = Shared {
        cfg,
        table,
        files: &files,
        folders: &folders,
    };
    // files are independent once the name table exists
    let per_file: Vec<Plan> = p.scans.par_iter().map(|s| plan_file(s, &shared)).collect();
    let mut plan = Plan {
        findings: rename_findings,
        ..Plan::default()
    };
    for f in per_file {
        plan.edits.extend(f.edits);
        plan.findings.extend(f.findings);
    }
    for (old, new) in &files {
        let what = Lang::from_path(old).and_then(|l| l.spec().contract);
        if let Some(what) = what.filter(|_| old.file_name() != new.file_name()) {
            let msg = format!("renaming this file changes the {what} contract");
            warn(&mut plan, old, (0, 0), Code::Contract, msg);
        }
    }
    for edits in plan.edits.values_mut() {
        edits.sort_by_key(|e| e.range.start);
    }
    plan.findings
        .sort_by(|a, b| (&a.path, a.line, a.col).cmp(&(&b.path, b.line, b.col)));
    Plan {
        files,
        folders,
        ..plan
    }
}

/// Records a warning at `(line, col)`.
fn warn(plan: &mut Plan, path: &Path, (line, col): (usize, usize), code: Code, message: String) {
    let severity = Severity::Warning;
    plan.findings.push(Finding {
        path: path.to_path_buf(),
        line,
        col,
        severity,
        code,
        message,
    });
}

/// Plans one file: its edits and the findings explaining what it leaves.
fn plan_file(s: &File, sh: &Shared<'_>) -> Plan {
    let mut plan = Plan::default();
    if let Some(problem) = &s.problem {
        let (code, msg) = match problem {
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
        warn(&mut plan, &s.rel, (0, 0), code, msg);
    }
    for &(at, lang) in &s.skipped {
        let msg = format!("embedded {lang} has syntax errors; skipped");
        warn(&mut plan, &s.rel, s.line_col(at), Code::ParseError, msg);
    }
    let Some(rule) = sh.cfg.rules.get(s.rule) else {
        return plan;
    };
    for o in &s.occs {
        plan_occ(&mut plan, s, o, rule, sh);
    }
    // renames in contract languages change something outside the repo
    if let Some(what) = Lang::from_path(&s.rel).and_then(|l| l.spec().contract) {
        let edits = plan.edits.get(&s.rel).cloned().unwrap_or_default();
        for e in edits
            .iter()
            .filter(|e| !matches!(e.kind, Kind::Comment | Kind::Text))
        {
            let msg = format!("renaming \"{}\" changes the {what} contract", e.old);
            warn(
                &mut plan,
                &s.rel,
                s.line_col(e.range.start),
                Code::Contract,
                msg,
            );
        }
    }
    plan
}

/// Plans one occurrence: edits for its renamed words, or a warning saying why not.
fn plan_occ(plan: &mut Plan, s: &File, o: &Occ, rule: &Rule, sh: &Shared<'_>) {
    let Some(t) = s.src.get(o.range.clone()) else {
        return;
    };
    let relative = t.starts_with("./") || t.starts_with("../");
    if (o.cap == Cap::Import && relative) || o.cap == Cap::Include {
        plan_path_ref(plan, s, o, t, rule, sh);
        return;
    }
    let text = |r: Range<usize>| t.get(r).unwrap_or_default();
    let hits: Vec<_> = find(t, &sh.cfg.pairs, rule.mode)
        .into_iter()
        .filter(|h| !sh.cfg.keep.contains(text(token(t, h.range.clone()))))
        .collect();
    let Some(first) = hits.first() else { return };
    let renames = hits.iter().any(|h| matches!(h.kind, HitKind::Rename(_)));
    let kind = match decide(o.cap, t, text(first.range.clone()), &sh.table, rule, sh.cfg) {
        Decision::Rename(k) => k,
        Decision::Leave => return,
        Decision::Warn(code, msg) => {
            if renames {
                warn(
                    plan,
                    &s.rel,
                    s.line_col(o.range.start + first.range.start),
                    code,
                    msg,
                );
            }
            return;
        }
    };
    for h in hits {
        let abs = o.range.start + h.range.start..o.range.start + h.range.end;
        let old = text(h.range.clone());
        let at = s.line_col(abs.start);
        match h.kind {
            HitKind::Rename(new) => {
                let edit = Edit {
                    range: abs,
                    old: old.to_owned(),
                    new,
                    kind,
                };
                plan.edits.entry(s.rel.clone()).or_default().push(edit);
            }
            HitKind::Possible => {
                let tok = text(token(t, h.range.clone()));
                let msg = format!(
                    "possible match \"{old}\" inside \"{tok}\"; set match = \"substring\" to rename"
                );
                warn(plan, &s.rel, at, Code::Possible, msg);
            }
            HitKind::MixedCase => {
                warn(
                    plan,
                    &s.rel,
                    at,
                    Code::MixedCase,
                    format!("\"{old}\" has mixed case; not renamed"),
                );
            }
        }
    }
}

/// Rewrites a relative import or include `t` whose target moves, or warns when it can't.
fn plan_path_ref(plan: &mut Plan, s: &File, o: &Occ, t: &str, rule: &Rule, sh: &Shared<'_>) {
    let relative = t.starts_with("./") || t.starts_with("../");
    // `#include "x.h"` is relative to the including file even without `./`
    let spec = if relative {
        t.to_owned()
    } else {
        format!("./{t}")
    };
    let rewritten =
        crate::core::paths::rewrite_specifier(&s.rel, &spec, sh.files, sh.folders).map(|n| {
            if relative {
                n
            } else {
                n.trim_start_matches("./").to_owned()
            }
        });
    if let Some(new) = rewritten {
        let edit = Edit {
            range: o.range.clone(),
            old: t.to_owned(),
            new,
            kind: Kind::File,
        };
        plan.edits.entry(s.rel.clone()).or_default().push(edit);
        return;
    }
    let hit = find(t, &sh.cfg.pairs, rule.mode)
        .into_iter()
        .find(|h| matches!(h.kind, HitKind::Rename(_)));
    if let Some(h) = hit {
        let word = t.get(h.range.clone()).unwrap_or(t);
        let msg = format!(
            "relative import \"{t}\" contains \"{word}\" but its target is not renamed; not rewritten"
        );
        warn(
            plan,
            &s.rel,
            s.line_col(o.range.start + h.range.start),
            Code::Import,
            msg,
        );
    }
}

#[cfg(test)]
mod tests;
