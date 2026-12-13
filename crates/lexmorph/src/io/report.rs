//! Renders plans and findings: the eslint-style report, the diff and JSON.

use owo_colors::OwoColorize;
use plan::apply::Verified;
use plan::finding::{Finding, Severity};
use plan::{Plan, apply_edits};
use scan::Project;
use std::collections::BTreeSet;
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
pub fn json(plan: &Plan, findings: &[Finding], verify: &[Verified]) -> serde_json::Result<String> {
    #[derive(serde::Serialize)]
    struct Out<'a> {
        findings: &'a [Finding],
        verify: &'a [Verified],
        edits: &'a std::collections::BTreeMap<std::path::PathBuf, Vec<plan::Edit>>,
        files: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
        folders: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    }
    let out = Out {
        findings,
        verify,
        edits: &plan.edits,
        files: &plan.files,
        folders: &plan.folders,
    };
    serde_json::to_string(&out)
}

/// One row of `lexmorph languages`.
#[derive(serde::Serialize)]
struct LanguageRow<'a> {
    /// The language's name.
    name: &'a str,
    /// File extensions, without the dot.
    extensions: &'a [String],
    /// Exact file names, and prefixes as `prefix*`.
    files: Vec<String>,
    /// The kinds its query can produce.
    kinds: Vec<&'static str>,
    /// What a rename there changes outside the repository.
    contract: Option<&'a str>,
    /// Languages it embeds.
    injects: BTreeSet<&'static str>,
}

/// Writes the supported languages to `out`, for people or (`json`) for tooling.
///
/// # Errors
///
/// Fails when `out` cannot be written to.
pub fn languages(
    out: &mut dyn Write,
    languages: &config::languages::Languages,
    json: bool,
) -> Result<(), crate::error::Error> {
    use scan::language::{Language, injects, kinds};
    let rows: Vec<LanguageRow<'_>> = Language::all()
        .filter_map(|language| {
            let name = language.spec().name;
            let patterns = languages.get(name)?;
            let files = patterns
                .files
                .iter()
                .cloned()
                .chain(patterns.prefixes.iter().map(|prefix| format!("{prefix}*")))
                .collect();
            Some(LanguageRow {
                name,
                extensions: &patterns.extensions,
                files,
                kinds: kinds(language)
                    .into_iter()
                    .map(config::Kind::as_str)
                    .collect(),
                contract: patterns.contract.as_deref(),
                injects: injects(language),
            })
        })
        .collect();
    if json {
        serde_json::to_writer_pretty(&mut *out, &rows)?;
        writeln!(out)?;
        return Ok(());
    }
    for row in rows {
        write_language(out, row)?;
    }
    Ok(())
}

/// Writes one language as a line of the `languages` table.
fn write_language(out: &mut dyn Write, row: LanguageRow<'_>) -> std::io::Result<()> {
    let patterns: Vec<String> = row
        .extensions
        .iter()
        .map(|extension| format!(".{extension}"))
        .chain(row.files)
        .collect();
    let contract = row
        .contract
        .map_or_default(|contract| format!("  [contract: {contract}]"));
    let injects = if row.injects.is_empty() {
        String::new()
    } else {
        let names: Vec<&str> = row.injects.into_iter().collect();
        format!("  [embeds: {}]", names.join(", "))
    };
    writeln!(
        out,
        "{:<12} {:<40} {}{contract}{injects}",
        row.name,
        patterns.join(" "),
        row.kinds.join(" ")
    )
}
