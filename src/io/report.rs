use crate::core::plan::{Finding, Plan, Severity, apply_edits};
use crate::core::scan::Project;
use owo_colors::OwoColorize;
use std::fmt::Write;

pub fn pretty(p: &Project, plan: &Plan, findings: &[Finding], diff: bool, color: bool) -> String {
    let mut out = String::new();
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
                    _ => line.to_string(),
                };
                let _ = writeln!(out, "{painted}");
            }
        }
        if !plan.edits.is_empty() {
            out.push('\n');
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
                out.push('\n');
            }
            let _ = writeln!(
                out,
                "{}",
                if color {
                    f.path.display().underline().to_string()
                } else {
                    f.path.display().to_string()
                }
            );
            last = Some(&f.path);
        }
        let sev = match (f.severity, color) {
            (Severity::Error, true) => "error  ".red().to_string(),
            (Severity::Warning, true) => "warning".yellow().to_string(),
            (Severity::Error, false) => "error  ".into(),
            (Severity::Warning, false) => "warning".into(),
        };
        let pos = format!("{}:{}", f.line, f.col);
        let code = if color {
            f.code.dimmed().to_string()
        } else {
            f.code.to_string()
        };
        let _ = writeln!(out, "  {pos:<pos_w$}  {sev}  {:<msg_w$}  {code}", f.message);
    }

    let renames: Vec<_> = plan.folders.iter().chain(&plan.files).collect();
    if !renames.is_empty() {
        let _ = writeln!(out, "\nrenames:");
        for (old, new) in renames {
            let _ = writeln!(out, "  {} → {}", old.display(), new.display());
        }
    }

    let errors = findings
        .iter()
        .filter(|f| f.severity == Severity::Error)
        .count();
    let warnings = findings.len() - errors;
    let summary = if findings.is_empty() {
        "✔ no problems".to_string()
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
    let _ = writeln!(out, "\n{summary}");
    out
}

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

/// Supported languages, for people (`pretty`) and for tooling (`json`).
pub fn languages(json: bool) -> serde_json::Result<String> {
    use crate::core::lang::{Lang, injects, kinds};
    let rows: Vec<_> = Lang::all()
        .map(|l| {
            let s = l.spec();
            let files: Vec<String> = s
                .files
                .iter()
                .map(|f| f.to_string())
                .chain(s.prefixes.iter().map(|p| format!("{p}*")))
                .collect();
            let kinds: Vec<&str> = kinds(l).into_iter().map(|k| k.as_str()).collect();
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
        return serde_json::to_string_pretty(&v).map(|s| s + "\n");
    }
    let mut out = String::new();
    for (s, files, kinds, injects) in rows {
        let exts: Vec<String> = s
            .exts
            .iter()
            .map(|e| format!(".{e}"))
            .chain(files)
            .collect();
        let contract = s
            .contract
            .map(|c| format!("  [contract: {c}]"))
            .unwrap_or_default();
        let injects = if injects.is_empty() {
            String::new()
        } else {
            format!(
                "  [embeds: {}]",
                injects.into_iter().collect::<Vec<_>>().join(", ")
            )
        };
        let _ = writeln!(
            out,
            "{:<12} {:<40} {}{contract}{injects}",
            s.name,
            exts.join(" "),
            kinds.join(" ")
        );
    }
    Ok(out)
}
