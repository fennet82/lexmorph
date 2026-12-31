//! Checks that the rules reach files at all: a config that covers nothing must not look clean.

use crate::finding::{Code, Finding};
use config::{Config, Rule};
use scan::Project;
use std::collections::BTreeSet;
use std::path::Path;

/// An error if no rule covers a file, else a warning per rule of the main config that is unused.
///
/// `path` is the main config's, for the findings. Rules only an extended file sets are not
/// reported: a shared config covers languages some of its projects do not have.
#[must_use]
pub fn coverage(project: &Project, config: &Config, path: &Path) -> Vec<Finding> {
    let used: BTreeSet<usize> = project.files.iter().filter_map(|(_, rule)| *rule).collect();
    if used.is_empty() {
        let message = "no rule matches any file; nothing was checked".to_owned();
        return vec![Finding::new(path, (0, 0), Code::NoFiles, message)];
    }
    let main = config.sources.last();
    config
        .rules
        .iter()
        .enumerate()
        .filter(|(index, rule)| {
            !used.contains(index) && main.is_some_and(|main| rule.sources.contains(main))
        })
        .map(|(_, rule)| {
            Finding::new(
                path,
                (0, 0),
                Code::UnusedRule,
                unused(project, config, rule),
            )
        })
        .collect()
}

/// Why `rule` applies to no file.
fn unused(project: &Project, config: &Config, rule: &Rule) -> String {
    let glob = &rule.glob;
    let earlier = project
        .files
        .iter()
        .find(|(file, _)| rule.matches(file))
        .and_then(|(_, first)| config.rules.get((*first)?));
    earlier.map_or_else(
        || format!("files.{glob:?} matches no file"),
        |first| {
            format!(
                "files.{glob:?} never applies: files.{:?} matches the same files first",
                first.glob
            )
        },
    )
}
