//! Renders plans and findings: the eslint-style report, the diff and JSON.

use crate::core::finding::{Finding, Severity};
use crate::core::plan::{Plan, apply_edits};
use crate::core::scan::Project;
use owo_colors::OwoColorize;
use std::io::Write;

/// Writes the eslint-style report (and the diff, when `diff`) to `out`.
///
/// # Errors
///
/// Fails only when `out` cannot be written to.
pub fn pretty(
    out: &mut dyn Write,
    p: &Project,
    plan: &Plan,
    findings: &[Finding],
    diff: bool,
    color: bool,
) -> std::io::Result<()> {
    if diff {
        for (path, edits) in &plan.edits {
            let Some(src) = p.scan(path).map(|s| &s.src) else {
                continue;
            };
            let new_path = plan.files.get(path).unwrap_or(path);
            let new = apply_edits(src, edits);
            let d = similar::TextDiff::from_lines(src.as_str(), new.as_str());
            let text = d
                .unified_diff()
                .header(
                    &format!("a/{}", path.display()),
                    &format!("b/{}", new_path.display()),
                )
                .to_string();
            for line in text.lines() {
                let painted = match line.chars().next() {
                    Some('+') if color && !line.starts_with("+++") => line.green().to_string(),
                    Some('-') if color && !line.starts_with("---") => line.red().to_string(),
                    _ => line.to_owned(),
                };
                writeln!(out, "{painted}")?;
            }
        }
        if !plan.edits.is_empty() {
            writeln!(out)?;
        }
    }

    let mut sorted: Vec<&Finding> = findings.iter().collect();
    sorted.sort_by(|a, b| (&a.path, a.line, a.col).cmp(&(&b.path, b.line, b.col)));
    let pos_w = sorted
        .iter()
        .map(|f| format!("{}:{}", f.line, f.col).len())
        .max()
        .unwrap_or(0);
    let msg_w = sorted
        .iter()
        .map(|f| f.message.chars().count())
        .max()
        .unwrap_or(0);
    let mut last = None;
    for f in &sorted {
        if last != Some(&f.path) {
            if last.is_some() {
                writeln!(out)?;
            }
            writeln!(
                out,
                "{}",
                if color {
                    f.path.display().underline().to_string()
                } else {
                    f.path.display().to_string()
                }
            )?;
            last = Some(&f.path);
        }
        let sev = format!("{:<7}", f.severity);
        let sev = match (f.severity, color) {
            (Severity::Error, true) => sev.red().to_string(),
            (Severity::Warning, true) => sev.yellow().to_string(),
            (_, false) => sev,
        };
        let pos = format!("{}:{}", f.line, f.col);
        let code = if color {
            f.code.dimmed().to_string()
        } else {
            f.code.to_string()
        };
        writeln!(out, "  {pos:<pos_w$}  {sev}  {:<msg_w$}  {code}", f.message)?;
    }

    let renames: Vec<_> = plan.folders.iter().chain(&plan.files).collect();
    if !renames.is_empty() {
        writeln!(out, "\nrenames:")?;
        for (old, new) in renames {
            writeln!(out, "  {} → {}", old.display(), new.display())?;
        }
    }

    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings.len() - errors;
    let summary = if findings.is_empty() {
        "✔ no problems".to_owned()
    } else {
        format!(
            "✖ {} problems ({errors} errors, {warnings} warnings)",
            findings.len()
        )
    };
    let summary = match (color, errors > 0, findings.is_empty()) {
        (true, true, _) => summary.red().bold().to_string(),
        (true, false, false) => summary.yellow().bold().to_string(),
        (true, false, true) => summary.green().bold().to_string(),
        _ => summary,
    };
    writeln!(out, "\n{summary}")
}

/// The report as one JSON object.
///
/// # Errors
///
/// Fails only if serialization fails.
pub fn json(
    plan: &Plan,
    findings: &[Finding],
    verify: &[(String, bool)],
) -> serde_json::Result<String> {
    #[derive(serde::Serialize)]
    struct Verify<'a> {
        cmd: &'a str,
        ok: bool,
    }
    #[derive(serde::Serialize)]
    struct Out<'a> {
        findings: &'a [Finding],
        verify: Vec<Verify<'a>>,
        edits: &'a std::collections::BTreeMap<std::path::PathBuf, Vec<crate::core::plan::Edit>>,
        files: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
        folders: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    }
    let verify = verify
        .iter()
        .map(|(cmd, ok)| Verify { cmd, ok: *ok })
        .collect();
    let out = Out {
        findings,
        verify,
        edits: &plan.edits,
        files: &plan.files,
        folders: &plan.folders,
    };
    serde_json::to_string(&out)
}

/// Writes the supported languages to `out`, for people or (`json`) for tooling.
///
/// # Errors
///
/// Fails when `out` cannot be written to.
pub fn languages(out: &mut dyn Write, json: bool) -> Result<(), crate::error::Error> {
    use crate::core::lang::{Lang, injects, kinds};
    let rows: Vec<_> = Lang::all()
        .map(|l| {
            let s = l.spec();
            let files: Vec<String> = s
                .files
                .iter()
                .map(ToString::to_string)
                .chain(s.prefixes.iter().map(|p| format!("{p}*")))
                .collect();
            let kinds: Vec<&str> = kinds(l)
                .into_iter()
                .map(super::super::config::Kind::as_str)
                .collect();
            (s, files, kinds, injects(l))
        })
        .collect();
    if json {
        let v: Vec<_> = rows
            .iter()
            .map(|(s, files, kinds, injects)| {
                serde_json::json!({ "name": s.name, "extensions": s.exts, "files": files, "kinds": kinds, "contract": s.contract, "injects": injects })
            })
            .collect();
        serde_json::to_writer_pretty(&mut *out, &v)?;
        writeln!(out)?;
        return Ok(());
    }
    for (s, files, kinds, injects) in rows {
        let exts: Vec<String> = s
            .exts
            .iter()
            .map(|e| format!(".{e}"))
            .chain(files)
            .collect();
        let contract = s.contract.map_or_default(|c| format!("  [contract: {c}]"));
        let injects = if injects.is_empty() {
            String::new()
        } else {
            format!(
                "  [embeds: {}]",
                injects.into_iter().collect::<Vec<_>>().join(", ")
            )
        };
        writeln!(
            out,
            "{:<12} {:<40} {}{contract}{injects}",
            s.name,
            exts.join(" "),
            kinds.join(" ")
        )?;
    }
    Ok(())
}
