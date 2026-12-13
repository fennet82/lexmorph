//! Property tests: renaming inside generated identifiers round-trips in every casing style.

use proptest::prelude::*;
use words::{Mode, Pair, apply, find};

/// Words that never contain a dictionary word, so only the planted ones match.
const VOCABULARY: &[&str] = &[
    "get", "user", "id", "by", "list", "to", "item", "x", "max", "map",
];

/// The casing styles identifiers are written in.
#[derive(Clone, Copy, Debug)]
enum Style {
    /// `getBlaById`
    Camel,
    /// `GetBlaById`
    Pascal,
    /// `get_bla_by_id`
    Snake,
    /// `GET_BLA_BY_ID`
    Screaming,
    /// `get-bla-by-id`
    Kebab,
}

/// Joins lowercase `words` in `style`.
fn render(words: &[&str], style: Style) -> String {
    let title = |word: &str| {
        let mut chars = word.chars();
        chars.next().map_or_else(String::new, |first| {
            first.to_ascii_uppercase().to_string() + chars.as_str()
        })
    };
    match style {
        Style::Camel => words
            .iter()
            .enumerate()
            .map(|(index, word)| {
                if index == 0 {
                    (*word).to_owned()
                } else {
                    title(word)
                }
            })
            .collect(),
        Style::Pascal => words.iter().map(|word| title(word)).collect(),
        Style::Snake => words.join("_"),
        Style::Screaming => words.join("_").to_ascii_uppercase(),
        Style::Kebab => words.join("-"),
    }
}

/// `text` with every `from` → `to` rename applied, in segment mode.
fn rename(text: &str, from: &str, to: &str) -> String {
    apply(text, &find(text, &[Pair::new(from, to)], Mode::Segment))
}

/// An identifier of one to five words, about a third of them the dictionary word `bla`.
fn identifier() -> impl Strategy<Value = (Vec<&'static str>, Style)> {
    let word = prop_oneof![1 => Just("bla"), 2 => proptest::sample::select(VOCABULARY)];
    let style = prop_oneof![
        Just(Style::Camel),
        Just(Style::Pascal),
        Just(Style::Snake),
        Just(Style::Screaming),
        Just(Style::Kebab),
    ];
    (proptest::collection::vec(word, 1..=5), style)
}

proptest! {
    /// Forward then reverse gives back the original, for one-word and two-word targets.
    #[test]
    fn rename_round_trips((words, style) in identifier(), target in prop_oneof![Just("hello"), Just("hello world")]) {
        let original = render(&words, style);
        let renamed = rename(&original, "bla", target);
        prop_assert_eq!(rename(&renamed, target, "bla"), original);
    }

    /// The result is the identifier rebuilt with `hello` in place of `bla`, in the same style.
    #[test]
    fn rename_keeps_the_style((words, style) in identifier()) {
        let replaced: Vec<&str> = words.iter().map(|&word| if word == "bla" { "hello" } else { word }).collect();
        prop_assert_eq!(rename(&render(&words, style), "bla", "hello"), render(&replaced, style));
    }
}
