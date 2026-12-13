//! Helpers shared by the planning tests.
#![allow(dead_code)]
use crate::config::Config;
use crate::core::plan::{Plan, apply_edits, build};
use crate::core::scan::Project;
use std::path::Path;

/// Plans `files` under a config made of `rules` (TOML `[files."glob"]` tables).
pub fn plan_with(files: &[(&str, &str)], rules: &str) -> (tempfile::TempDir, Project, Plan) {
    let d = tempfile::tempdir().unwrap();
    for (f, s) in files {
        std::fs::write(d.path().join(f), s).unwrap();
    }
    let cfg = format!("[[words]]\nfrom = \"bla\"\nto = \"hello\"\n{rules}");
    let c = Config::parse(&cfg).unwrap();
    let p = crate::core::scan::project(d.path(), &c);
    let pl = build(&p, &c);
    (d, p, pl)
}

pub fn plan_for(
    files: &[(&str, &str)],
    kinds: &str,
    keep: &str,
) -> (tempfile::TempDir, Project, Config, Plan) {
    let d = tempfile::tempdir().unwrap();
    for (f, s) in files {
        let p = d.path().join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, s).unwrap();
    }
    let cfg = format!(
        "keep = {keep}\n[[words]]\nfrom = \"bla\"\nto = \"hello\"\n[files.\"**/*\"]\nkinds = {kinds}\n"
    );
    let c = Config::parse(&cfg).unwrap();
    let p = crate::core::scan::project(d.path(), &c);
    let pl = build(&p, &c);
    (d, p, c, pl)
}
pub fn out(p: &Project, plan: &Plan, f: &str) -> String {
    let s = p.scans.iter().find(|s| s.rel == Path::new(f)).unwrap();
    apply_edits(
        &s.src,
        plan.edits
            .get(Path::new(f))
            .map(Vec::as_slice)
            .unwrap_or(&[]),
    )
}
pub fn codes(plan: &Plan) -> Vec<(usize, usize, &str)> {
    plan.findings
        .iter()
        .map(|f| (f.line, f.col, f.code.as_str()))
        .collect()
}
