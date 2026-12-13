//! What to do with one occurrence that contains a dictionary word.
use crate::config::{Config, Kind, Rule};
use crate::core::finding::Code;
use crate::core::scan::Cap;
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
fn space(cap: Cap, ks: &BTreeSet<Kind>) -> BTreeSet<Kind> {
    let selector = matches!(cap, Cap::Class | Cap::Def(Kind::Selector));
    ks.iter()
        .copied()
        .filter(|&k| (k == Kind::Selector) == selector)
        .collect()
}

/// Kinds as a comma-separated list.
fn kinds_str<'a>(ks: impl IntoIterator<Item = &'a Kind>) -> String {
    ks.into_iter()
        .map(|k| k.as_str())
        .collect::<Vec<_>>()
        .join(", ")
}

/// Decides `t` (an occurrence's text, captured as `cap`, containing `word`) under `rule`.
#[must_use]
pub fn decide(
    cap: Cap,
    t: &str,
    word: &str,
    table: &Table<'_>,
    rule: &Rule,
    cfg: &Config,
) -> Decision {
    let renamed_somewhere = |ks: &BTreeSet<Kind>| cfg.rules.iter().any(|r| ks.is_subset(&r.kinds));
    let not_enabled = |what: &str| {
        let msg = format!("\"{t}\" is renamed where {what} is enabled, but not here; not renamed");
        Decision::Warn(Code::NotEnabled, msg)
    };
    match cap {
        Cap::Text(k) if rule.kinds.contains(&k) => Decision::Rename(k),
        // a string or key that is exactly a renamed name probably refers to it
        Cap::Text(k) => match table.get(t) {
            Some(ks) if !ks.is_empty() && renamed_somewhere(ks) => {
                let msg = format!(
                    "\"{t}\" equals a renamed {}, but {} is not enabled here; not renamed",
                    kinds_str(ks),
                    k.as_str()
                );
                Decision::Warn(Code::NotEnabled, msg)
            }
            Some(_) | None => Decision::Leave,
        },
        Cap::Include | Cap::Skip => Decision::Leave,
        Cap::Import => {
            let msg = format!("import \"{t}\" contains \"{word}\"; imports are not renamed");
            Decision::Warn(Code::Import, msg)
        }
        Cap::Def(_) | Cap::Name | Cap::Class => {
            // ponytail: name-level decision, no scopes; same name = same decision project-wide
            let ks = table.get(t).map_or_default(|ks| space(cap, ks));
            if ks.is_empty() {
                let what = if cap == Cap::Class {
                    "in any stylesheet"
                } else {
                    "in the project"
                };
                return Decision::Warn(
                    Code::External,
                    format!("\"{t}\" is not defined {what}; not renamed"),
                );
            }
            if ks.is_subset(&rule.kinds) {
                return ks.first().map_or(Decision::Leave, |&k| Decision::Rename(k));
            }
            if !ks.is_disjoint(&rule.kinds) {
                let on = kinds_str(ks.intersection(&rule.kinds));
                let msg = format!(
                    "\"{t}\" is defined as {}; only {on} enabled; not renamed",
                    kinds_str(&ks)
                );
                return Decision::Warn(Code::Ambiguous, msg);
            }
            if renamed_somewhere(&ks) {
                not_enabled(&kinds_str(&ks))
            } else {
                Decision::Leave
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::core::testkit::*;

    const ALL: &str = "[files.\"**/*\"]\nkinds = [\"selector\", \"variable\", \"function\"]\n";

    #[test]
    fn class_tokens_resolve_only_against_selectors() {
        let files = [
            ("a.css", ".blaBtn { color: red; }\n"),
            ("b.ts", "import { blaBtn } from \"lib\";\nblaBtn();\n"),
            ("c.html", "<div class=\"blaFlag\"></div>\n"),
            ("d.ts", "export const blaFlag = 1;\n"),
        ];
        let (_d, p, pl) = plan_with(&files, ALL);
        assert_eq!(out(&p, &pl, "a.css"), ".helloBtn { color: red; }\n");
        assert_eq!(out(&p, &pl, "b.ts"), files[1].1);
        assert_eq!(out(&p, &pl, "c.html"), files[2].1);
        assert_eq!(out(&p, &pl, "d.ts"), "export const helloFlag = 1;\n");
        let external = codes(&pl).into_iter().filter(|c| c.2 == "external").count();
        assert_eq!(external, 3, "{:?}", codes(&pl)); // b.ts twice, c.html once
    }

    #[test]
    fn name_left_behind_by_a_disabled_kind_warns() {
        let files = [
            ("a.ts", "export const blaCount = 1;\n"),
            ("b.vue", "<script>\nuse(blaCount);\n</script>\n"),
        ];
        let rules = "[files.\"**/*.ts\"]\nkinds = [\"variable\"]\n[files.\"**/*.vue\"]\nkinds = [\"text\"]\n";
        let (_d, p, pl) = plan_with(&files, rules);
        assert_eq!(out(&p, &pl, "b.vue"), files[1].1);
        assert_eq!(codes(&pl), vec![(2, 5, "not-enabled")]);
    }

    #[test]
    fn string_equal_to_a_renamed_name_warns() {
        let files = [
            ("a.css", "#bla-name { color: red; }\n"),
            ("b.ts", "byId(\"bla-name\");\n"),
        ];
        let (_d, _p, pl) = plan_with(&files, ALL);
        assert_eq!(codes(&pl), vec![(1, 7, "not-enabled")]);
    }

    #[test]
    fn import_warning_names_the_word() {
        let files = [("a.ts", "import { x } from \"bla-lib\";\n")];
        let (_d, _p, pl) = plan_with(&files, ALL);
        let msgs: Vec<_> = pl.findings.iter().map(|f| f.message.as_str()).collect();
        assert_eq!(
            msgs,
            ["import \"bla-lib\" contains \"bla\"; imports are not renamed"]
        );
    }
}
