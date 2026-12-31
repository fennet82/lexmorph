//! What to do with one occurrence that contains a dictionary word.
use crate::finding::Code;
use config::{Config, Kind, Rule};
use scan::Capture;
use std::collections::{BTreeSet, HashMap};

/// Every defined name and the kinds it is defined as, project-wide.
pub type Table<'a> = HashMap<&'a str, BTreeSet<Kind>>;

/// The outcome for one occurrence.
#[derive(Debug, PartialEq, Eq)]
pub enum Decision {
    /// Rename it as this kind.
    Rename(Kind),
    /// Not renamed, and nothing worth reporting.
    Leave,
    /// Not renamed; tell the user why.
    Warn(Code, String),
}

/// Selector names (`.bla-card`, `class="bla-card"`) and code names live in separate spaces:
/// a CSS class never renames a variable of the same name, and the other way round.
fn space(capture: Capture, kinds: &BTreeSet<Kind>) -> BTreeSet<Kind> {
    let selector = matches!(capture, Capture::Class | Capture::Def(Kind::Selector));
    kinds
        .iter()
        .copied()
        .filter(|&kind| (kind == Kind::Selector) == selector)
        .collect()
}

/// Kinds as a comma-separated list.
fn kinds_list<'a>(kinds: impl IntoIterator<Item = &'a Kind>) -> String {
    kinds
        .into_iter()
        .map(|kind| kind.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Decides `name` (an occurrence's text, captured as `capture`, containing `word`) under `rule`.
#[must_use]
pub fn decide(
    capture: Capture,
    name: &str,
    word: &str,
    table: &Table<'_>,
    rule: &Rule,
    config: &Config,
) -> Decision {
    match capture {
        Capture::Text(kind) if rule.kinds.contains(&kind) => Decision::Rename(kind),
        Capture::Text(kind) => decide_text(name, kind, table, config),
        Capture::Include | Capture::Skip => Decision::Leave,
        Capture::Import => {
            let message = format!("import \"{name}\" contains \"{word}\"; imports are not renamed");
            Decision::Warn(Code::Import, message)
        }
        Capture::Module => {
            let message = format!("this file imports a module named \"{name}\"; not renamed");
            Decision::Warn(Code::Import, message)
        }
        Capture::Def(_) | Capture::Name | Capture::Class => {
            // ponytail: name-level decision, no scopes; same name = same decision project-wide
            let kinds = table
                .get(name)
                .map_or_default(|kinds| space(capture, kinds));
            decide_name(capture, name, &kinds, rule, config)
        }
    }
}

/// Whether some rule renames every kind in `kinds`.
fn renamed_somewhere(config: &Config, kinds: &BTreeSet<Kind>) -> bool {
    config
        .rules
        .iter()
        .any(|other_rule| kinds.is_subset(&other_rule.kinds))
}

/// A string or key whose kind is off here: one that is exactly a renamed name probably refers to it.
fn decide_text(name: &str, kind: Kind, table: &Table<'_>, config: &Config) -> Decision {
    match table.get(name) {
        Some(kinds) if !kinds.is_empty() && renamed_somewhere(config, kinds) => {
            let message = format!(
                "\"{name}\" equals a renamed {}, but {} is not enabled here; not renamed",
                kinds_list(kinds),
                kind.as_str()
            );
            Decision::Warn(Code::NotEnabled, message)
        }
        Some(_) | None => Decision::Leave,
    }
}

/// A defined or used name, defined as `kinds` in the project.
fn decide_name(
    capture: Capture,
    name: &str,
    kinds: &BTreeSet<Kind>,
    rule: &Rule,
    config: &Config,
) -> Decision {
    if kinds.is_empty() {
        let what = if capture == Capture::Class {
            "in any stylesheet"
        } else {
            "in the project"
        };
        return Decision::Warn(
            Code::External,
            format!("\"{name}\" is not defined {what}; not renamed"),
        );
    }
    if kinds.is_subset(&rule.kinds) {
        return kinds
            .first()
            .map_or(Decision::Leave, |&kind| Decision::Rename(kind));
    }
    if !kinds.is_disjoint(&rule.kinds) {
        let on = kinds_list(kinds.intersection(&rule.kinds));
        let message = format!(
            "\"{name}\" is defined as {}; only {on} enabled; not renamed",
            kinds_list(kinds)
        );
        return Decision::Warn(Code::Ambiguous, message);
    }
    if renamed_somewhere(config, kinds) {
        let message = format!(
            "\"{name}\" is renamed where {} is enabled, but not here; not renamed",
            kinds_list(kinds)
        );
        Decision::Warn(Code::NotEnabled, message)
    } else {
        Decision::Leave
    }
}

#[cfg(test)]
mod tests {
    use crate::testkit::*;

    const ALL: &str = "[files.\"**/*\"]\nkinds = [\"selector\", \"variable\", \"function\"]\n";

    #[test]
    fn class_tokens_resolve_only_against_selectors() {
        let files = [
            ("a.css", ".blaBtn { color: red; }\n"),
            ("b.ts", "import { blaBtn } from \"lib\";\nblaBtn();\n"),
            ("c.html", "<div class=\"blaFlag\"></div>\n"),
            ("d.ts", "export const blaFlag = 1;\n"),
        ];
        let (_dir, project, plan) = plan_with(&files, ALL);
        assert_eq!(out(&project, &plan, "a.css"), ".helloBtn { color: red; }\n");
        assert_eq!(out(&project, &plan, "b.ts"), files[1].1);
        assert_eq!(out(&project, &plan, "c.html"), files[2].1);
        assert_eq!(
            out(&project, &plan, "d.ts"),
            "export const helloFlag = 1;\n"
        );
        let external = codes(&plan)
            .into_iter()
            .filter(|finding| finding.2 == "external")
            .count();
        assert_eq!(external, 3, "{:?}", codes(&plan)); // b.ts twice, finding.html once
    }

    #[test]
    fn name_left_behind_by_a_disabled_kind_warns() {
        let files = [
            ("a.ts", "export const blaCount = 1;\n"),
            ("b.vue", "<script>\nuse(blaCount);\n</script>\n"),
        ];
        let rules = "[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n[files.\"**/*.vue\"]\nkinds = [\"text\"]\n";
        let (_dir, project, plan) = plan_with(&files, rules);
        assert_eq!(out(&project, &plan, "b.vue"), files[1].1);
        assert_eq!(codes(&plan), vec![(2, 5, "not-enabled")]);
    }

    #[test]
    fn string_equal_to_a_renamed_name_warns() {
        let files = [
            ("a.css", "#bla-name { color: red; }\n"),
            ("b.ts", "byId(\"bla-name\");\n"),
        ];
        let (_dir, _project, plan) = plan_with(&files, ALL);
        assert_eq!(codes(&plan), vec![(1, 7, "not-enabled")]);
    }

    #[test]
    fn import_warning_names_the_word() {
        let files = [("a.ts", "import { x } from \"bla-lib\";\n")];
        let (_dir, _project, plan) = plan_with(&files, ALL);
        let messages: Vec<_> = plan
            .findings
            .iter()
            .map(|finding| finding.message.as_str())
            .collect();
        assert_eq!(
            messages,
            ["import \"bla-lib\" contains \"bla\"; imports are not renamed"]
        );
    }
}
