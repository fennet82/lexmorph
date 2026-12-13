//! Helpers shared by the planning tests.
use crate::{Plan, apply_edits, build};
use config::Config;
use scan::Project;
use std::path::Path;

/// Plans `files` under a config made of `rules` (TOML `[files."glob"]` tables).
pub(super) fn plan_with(files: &[(&str, &str)], rules: &str) -> (tempfile::TempDir, Project, Plan) {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in files {
        std::fs::write(dir.path().join(file), text).unwrap();
    }
    let config_text = format!("[[words]]\nfrom = \"bla\"\nto = \"hello\"\n{rules}");
    let config = Config::parse(&config_text).unwrap();
    let project = scan::project(dir.path(), &config);
    let plan = build(&project, &config);
    (dir, project, plan)
}

/// Plans `files` with one `**/*` rule of `kinds` and the given `keep` list.
pub(super) fn plan_for(
    files: &[(&str, &str)],
    kinds: &str,
    keep: &str,
) -> (tempfile::TempDir, Project, Config, Plan) {
    let dir = tempfile::tempdir().unwrap();
    for (file, text) in files {
        let file_path = dir.path().join(file);
        std::fs::create_dir_all(file_path.parent().unwrap()).unwrap();
        std::fs::write(file_path, text).unwrap();
    }
    let config_text = format!(
        "keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = {kinds}\n"
    );
    let config = Config::parse(&config_text).unwrap();
    let project = scan::project(dir.path(), &config);
    let plan = build(&project, &config);
    (dir, project, config, plan)
}
/// File `file`'s text after the plan's edits.
pub(super) fn out(project: &Project, plan: &Plan, file: &str) -> String {
    let scan = project
        .scans
        .iter()
        .find(|scan| scan.relative_path == Path::new(file))
        .unwrap();
    apply_edits(
        &scan.source,
        plan.edits.get(Path::new(file)).map_or(&[], Vec::as_slice),
    )
}
/// Each finding as `(line, column, code)`.
pub(super) fn codes(plan: &Plan) -> Vec<(usize, usize, &str)> {
    plan.findings
        .iter()
        .map(|finding| (finding.line, finding.column, finding.code.as_str()))
        .collect()
}
