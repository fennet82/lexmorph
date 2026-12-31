//! Renders plans and findings: the eslint-style report, the diff and JSON.

use owo_colors::OwoColorize;
use plan::apply::{Check, Verified};
use plan::finding::{Finding, Severity};
use plan::{Plan, apply_edits};
use scan::Project;
use std::collections::BTreeSet;
use std::io::Write;

/// What a command did with its plan.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// `run`: showed it.
    Preview,
    /// `lint`: reported it.
    Lint,
    /// `--write` or `--fix`: applied it.
    Written,
    /// `--write` or `--fix`: errors stopped it.
    Refused,
}

/// Everything a report says about one command.
#[derive(Clone, Copy, Debug)]
pub struct Report<'a> {
    /// The scanned project.
    pub project: &'a Project,
    /// The plan.
    pub plan: &'a Plan,
    /// The plan's findings and the command's own.
    pub findings: &'a [Finding],
    /// The `verify` commands the plan calls for.
    pub checks: &'a [Check],
    /// The `verify` commands that ran.
    pub verified: &'a [Verified],
    /// What became of the plan.
    pub outcome: Outcome,
    /// Whether the dictionary was used backwards.
    pub reverse: bool,
}

/// `count` and `noun`, plural unless it is one.
fn counted(count: usize, noun: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {noun}{plural}")
}

/// Writes the eslint-style report, with the diff of a preview, to `out`.
///
/// # Errors
///
/// Fails only when `out` cannot be written to.
pub fn pretty(out: &mut dyn Write, report: &Report<'_>, color: bool) -> std::io::Result<()> {
    let plan = report.plan;
    if report.outcome == Outcome::Preview {
        write_diff(out, report.project, plan, color)?;
    }
    write_findings(out, report.findings, color)?;

    let renames: Vec<_> = plan.folders.iter().chain(&plan.files).collect();
    if !renames.is_empty() {
        writeln!(out, "\nrenames:")?;
        for (old, new) in renames {
            writeln!(out, "  {} → {}", old.display(), new.display())?;
        }
    }
    writeln!(out, "\n{}", summary(report, color))?;
    write_outcome(out, report)
}

/// The line that counts the findings and the files checked.
fn summary(report: &Report<'_>, color: bool) -> String {
    let findings = report.findings;
    let errors = findings
        .iter()
        .filter(|finding| finding.severity == Severity::Error)
        .count();
    let checked = format!("{} checked", counted(report.project.scans.len(), "file"));
    let counts = format!(
        "{} ({}, {}), {checked}",
        counted(findings.len(), "problem"),
        counted(errors, "error"),
        counted(findings.len() - errors, "warning")
    );
    let (text, style) = if errors > 0 {
        (format!("✖ {counts}"), owo_colors::Style::new().red())
    } else if findings.is_empty() {
        let text = format!("✔ no problems, {checked}");
        (text, owo_colors::Style::new().green())
    } else {
        (format!("⚠ {counts}"), owo_colors::Style::new().yellow())
    };
    if color {
        text.style(style.bold()).to_string()
    } else {
        text
    }
}

/// Writes what was changed, or would be, and the `verify` commands.
fn write_outcome(out: &mut dyn Write, report: &Report<'_>) -> std::io::Result<()> {
    let changes = changes(report.plan);
    let failing = report
        .findings
        .iter()
        .any(|finding| finding.severity == Severity::Error);
    match (report.outcome, changes) {
        (Outcome::Lint, _) => Ok(()),
        (Outcome::Refused, _) => writeln!(out, "nothing written: fix the errors above first"),
        (Outcome::Preview, None) => writeln!(out, "dry run: nothing to rename"),
        (Outcome::Written, None) => writeln!(out, "nothing to rename"),
        (Outcome::Preview, Some(changes)) => {
            let next = if failing {
                "--write refuses until the errors are fixed"
            } else {
                "apply with --write"
            };
            writeln!(out, "dry run: {changes}; {next}")?;
            write_checks(out, report.checks)
        }
        (Outcome::Written, Some(changes)) => {
            writeln!(out, "wrote {changes}")?;
            write_verified(out, report)
        }
    }
}

/// The plan in numbers (`3 edits in 2 files, 1 rename`); `None` for an empty plan.
fn changes(plan: &Plan) -> Option<String> {
    let edits: usize = plan.edits.values().map(Vec::len).sum();
    let renames = plan.files.len() + plan.folders.len();
    let edited = (edits > 0).then(|| {
        let files = counted(plan.edits.len(), "file");
        format!("{} in {files}", counted(edits, "edit"))
    });
    let moves = (renames > 0).then(|| counted(renames, "rename"));
    let parts: Vec<String> = edited.into_iter().chain(moves).collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// Paths as a comma-separated list.
pub(crate) fn list(paths: &[std::path::PathBuf]) -> String {
    let shown: Vec<String> = paths
        .iter()
        .map(|path| path.display().to_string())
        .collect();
    shown.join(", ")
}

/// Writes the commands `--write` would run, and the config files they come from.
fn write_checks(out: &mut dyn Write, checks: &[Check]) -> std::io::Result<()> {
    for check in checks {
        let sources = list(&check.sources);
        writeln!(out, "--write then runs: {} ({sources})", check.command)?;
    }
    Ok(())
}

/// Writes how each `verify` command went, and how to undo the rename if one failed.
fn write_verified(out: &mut dyn Write, report: &Report<'_>) -> std::io::Result<()> {
    for check in report.verified {
        let label = if check.ok {
            "verify ok:"
        } else {
            "verify failed:"
        };
        writeln!(out, "{label} {}", check.command)?;
    }
    if report.verified.iter().all(|check| check.ok) {
        return Ok(());
    }
    let undo = if report.reverse {
        "lexmorph run --write"
    } else {
        "lexmorph run --write --reverse"
    };
    writeln!(out, "the rename is on disk; undo it with `{undo}`")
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
pub fn json(report: &Report<'_>) -> serde_json::Result<String> {
    #[derive(serde::Serialize)]
    struct Out<'a> {
        findings: &'a [Finding],
        written: bool,
        checks: &'a [Check],
        verify: &'a [Verified],
        edits: &'a std::collections::BTreeMap<std::path::PathBuf, Vec<plan::Edit>>,
        files: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
        folders: &'a std::collections::BTreeMap<std::path::PathBuf, std::path::PathBuf>,
    }
    let out = Out {
        findings: report.findings,
        written: report.outcome == Outcome::Written,
        checks: report.checks,
        verify: report.verified,
        edits: &report.plan.edits,
        files: &report.plan.files,
        folders: &report.plan.folders,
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
