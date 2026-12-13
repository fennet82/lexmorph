//! Renders plans and findings: the eslint-style report, the diff and JSON.

use owo_colors::OwoColorize;
use plan::finding::{Finding, Severity};
use plan::{Plan, apply_edits};
use scan::Project;
use std::io::Write;

/// Writes the eslint-style report (and the diff, when `diff`) to `out`.
///
/// # Errors
///
/// Fails only when `out` cannot be written to.
pub fn pretty(
    out: &mut dyn Write,
    project: &Project,
    plan: &Plan,
    findings: &[Finding],
    diff: bool,
    color: bool,
) -> std::io::Result<()> {
    if diff {
        write_diff(out, project, plan, color)?;
    }
    write_findings(out, findings, color)?;

    let renames: Vec<_> = plan.folders.iter().chain(&plan.files).collect();
    if !renames.is_empty() {
        writeln!(out, "\nrenames:")?;
        for (old, new) in renames {
            writeln!(out, "  {} → {}", old.display(), new.display())?;
        }
    }

    let errors = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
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

/// Writes the unified diff of every edited file.
fn write_diff(
    out: &mut dyn Write,
    project: &Project,
    plan: &Plan,
    color: bool,
) -> std::io::Result<()> {
    for (path, edits) in &plan.edits {
        let Some(source) = project.scan(path).map(|scan| &scan.source) else {
            continue;
        };
        let new_path = plan.files.get(path).unwrap_or(path);
        let new = apply_edits(source, edits);
        let diff = similar::TextDiff::from_lines(source.as_str(), new.as_str());
        let text = diff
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
    Ok(())
}

/// Writes the findings table, grouped by path.
fn write_findings(out: &mut dyn Write, findings: &[Finding], color: bool) -> std::io::Result<()> {
    let mut sorted: Vec<&Finding> = findings.iter().collect();
    sorted.sort_by(|left, right| {
        (&left.path, left.line, left.column).cmp(&(&right.path, right.line, right.column))
    });
    let position_width = sorted
        .iter()
        .map(|finding| format!("{}:{}", finding.line, finding.column).len())
        .max()
        .unwrap_or(0);
    let message_width = sorted
        .iter()
        .map(|finding| finding.message.chars().count())
        .max()
        .unwrap_or(0);
    let mut last = None;
    for finding in &sorted {
        if last != Some(&finding.path) {
            if last.is_some() {
                writeln!(out)?;
            }
            writeln!(
                out,
                "{}",
                if color {
                    finding.path.display().underline().to_string()
                } else {
                    finding.path.display().to_string()
                }
            )?;
            last = Some(&finding.path);
        }
        let severity_label = format!("{:<7}", finding.severity);
        let severity_label = match (finding.severity, color) {
            (Severity::Error, true) => severity_label.red().to_string(),
            (Severity::Warning, true) => severity_label.yellow().to_string(),
            (_, false) => severity_label,
        };
        let position = format!("{}:{}", finding.line, finding.column);
        let code = if color {
            finding.code.dimmed().to_string()
        } else {
            finding.code.to_string()
        };
        writeln!(
            out,
            "  {position:<position_width$}  {severity_label}  {:<message_width$}  {code}",
            finding.message
        )?;
    }
    Ok(())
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
        #[serde(rename = "cmd")]
        command: &'a str,
        ok: bool,
    }
    #[derive(serde::Serialize)]
    struct Out<'a> {
        findings: &'a [Finding],
        verify: Vec<Verify<'a>>,
        edits: &'a std::collections::BTreeMap<std::path::PathBuf, Vec<plan::Edit>>,
        files: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
        folders: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    }
    let verify = verify
        .iter()
        .map(|(command, ok)| Verify { command, ok: *ok })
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
    use scan::language::{Language, injects, kinds};
    let rows: Vec<_> = Language::all()
        .map(|language| {
            let spec = language.spec();
            let files: Vec<String> = spec
                .files
                .iter()
                .map(ToString::to_string)
                .chain(spec.prefixes.iter().map(|prefix| format!("{prefix}*")))
                .collect();
            let kinds: Vec<&str> = kinds(language)
                .into_iter()
                .map(config::Kind::as_str)
                .collect();
            (spec, files, kinds, injects(language))
        })
        .collect();
    if json {
        let json_rows: Vec<_> = rows
            .iter()
            .map(|(spec, files, kinds, injects)| {
                serde_json::json!({ "name": spec.name, "extensions": spec.extensions, "files": files, "kinds": kinds, "contract": spec.contract, "injects": injects })
            })
            .collect();
        serde_json::to_writer_pretty(&mut *out, &json_rows)?;
        writeln!(out)?;
        return Ok(());
    }
    for (spec, files, kinds, injects) in rows {
        let extensions: Vec<String> = spec
            .extensions
            .iter()
            .map(|extension| format!(".{extension}"))
            .chain(files)
            .collect();
        let contract = spec
            .contract
            .map_or_default(|contract| format!("  [contract: {contract}]"));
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
            spec.name,
            extensions.join(" "),
            kinds.join(" ")
        )?;
    }
    Ok(())
}
