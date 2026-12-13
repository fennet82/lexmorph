//! Case-preserving word matching inside identifiers (`blaName`, `BLA_NAME`, `bla-name`).

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use std::ops::Range;

/// How a word must sit inside an identifier to match.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Whole segments only: `blaName` matches, `tabla` does not.
    #[default]
    Segment,
    /// Anywhere, including inside other words.
    Substring,
}

/// One dictionary entry, as lowercase words (`user id` → `["user", "id"]`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pair {
    /// The words to replace.
    pub from: Vec<String>,
    /// Their replacement.
    pub to: Vec<String>,
}

/// What to do with a match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HitKind {
    /// Replace it with this text (case already applied).
    Rename(String),
    /// The word is inside another word; report it only.
    Possible,
    /// The match has mixed case; report it only.
    MixedCase,
}

/// A dictionary match in a piece of text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hit {
    /// Byte range of the match.
    pub range: Range<usize>,
    /// What to do with it.
    pub kind: HitKind,
}

impl Pair {
    /// Builds a pair from config words, lowercased and split on whitespace.
    #[must_use]
    pub fn new(from: &str, to: &str) -> Self {
        let split = |text: &str| {
            text.split_whitespace()
                .map(str::to_ascii_lowercase)
                .collect()
        };
        Self {
            from: split(from),
            to: split(to),
        }
    }
    /// The pair the other way round.
    #[must_use]
    pub fn reversed(&self) -> Self {
        Self {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

/// The casing of a matched word, applied to its replacement.
#[derive(Clone, Copy, PartialEq)]
enum Case {
    /// `bla`, `blaName`.
    Lower,
    /// `Bla`, `BlaName`.
    Title,
    /// `BLA`, `BLA_NAME`.
    Upper,
}

/// The casing of `word`; `None` for mixed case (`bLa`).
fn case_of(word: &str) -> Option<Case> {
    let mut letters = word.bytes().filter(u8::is_ascii_alphabetic);
    let first = letters.next()?;
    let rest: Vec<u8> = letters.collect();
    if first.is_ascii_lowercase() && rest.iter().all(u8::is_ascii_lowercase) {
        Some(Case::Lower)
    } else if rest.iter().all(u8::is_ascii_uppercase) {
        // single uppercase letter ("B") reads as Title, not Upper
        Some(if rest.is_empty() {
            Case::Title
        } else {
            Case::Upper
        })
    } else if rest.iter().all(u8::is_ascii_lowercase) {
        Some(Case::Title)
    } else {
        None
    }
}

/// Byte ranges of identifier-ish segments: split at non-alphanumerics,
/// lower→Upper, `XMLBla` acronym boundaries and letter↔digit.
fn segments(text: &str) -> Vec<Range<usize>> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut last_byte: Option<u8> = None;
    for (index, &byte) in bytes.iter().enumerate() {
        let previous = last_byte.replace(byte);
        if !byte.is_ascii_alphanumeric() {
            if let Some(segment_start) = start.take() {
                out.push(segment_start..index);
            }
            continue;
        }
        match (start, previous) {
            (Some(segment_start), Some(previous)) => {
                let next_lower = bytes.get(index + 1).is_some_and(u8::is_ascii_lowercase);
                let split = (previous.is_ascii_lowercase() && byte.is_ascii_uppercase())
                    || (previous.is_ascii_uppercase() && byte.is_ascii_uppercase() && next_lower)
                    || (previous.is_ascii_alphabetic() != byte.is_ascii_alphabetic());
                if split {
                    out.push(segment_start..index);
                    start = Some(index);
                }
            }
            _ => start = Some(index),
        }
    }
    if let Some(segment_start) = start {
        out.push(segment_start..bytes.len());
    }
    out
}

/// The maximal run of `[A-Za-z0-9_-]` around `range`.
#[must_use]
pub fn token(text: &str, range: Range<usize>) -> Range<usize> {
    let bytes = text.as_bytes();
    let ok = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_' || byte == b'-';
    let mut start = range.start;
    while start
        .checked_sub(1)
        .and_then(|index| bytes.get(index))
        .is_some_and(|&byte| ok(byte))
    {
        start -= 1;
    }
    let mut end = range.end;
    while bytes.get(end).is_some_and(|&byte| ok(byte)) {
        end += 1;
    }
    start..end
}

/// The replacement words `to`, cased and joined like the token around `range`.
fn render(text: &str, range: Range<usize>, case: Case, to: &[String]) -> String {
    let identifier = text.get(token(text, range)).unwrap_or_default();
    // keep the token's separator; SCREAMING words without one get `_`
    let separator = if identifier.contains('-') && !identifier.contains('_') {
        "-"
    } else if identifier.contains('_') || case == Case::Upper {
        "_"
    } else {
        ""
    };
    let title = |word: &str| {
        let mut chars = word.chars();
        chars
            .next()
            .map_or_default(|first| first.to_ascii_uppercase().to_string() + chars.as_str())
    };
    to.iter()
        .enumerate()
        .map(|(index, word)| match case {
            Case::Upper => word.to_ascii_uppercase(),
            // camelCase: the first word stays lower, later ones are capitalized
            Case::Lower if index == 0 || !separator.is_empty() => word.clone(),
            Case::Title | Case::Lower => title(word),
        })
        .collect::<Vec<_>>()
        .join(separator)
}

/// A rename cased like `case_source`, or a mixed-case report.
fn kind_for(text: &str, range: Range<usize>, case_source: &str, to: &[String]) -> HitKind {
    case_of(case_source).map_or(HitKind::MixedCase, |case| {
        HitKind::Rename(render(text, range, case, to))
    })
}

/// Every match of `pairs` in `text`, case-preserving, honoring `mode`.
#[must_use]
pub fn find(text: &str, pairs: &[Pair], mode: Mode) -> Vec<Hit> {
    let lower = text.to_ascii_lowercase();
    let mut hits = segment_hits(text, &lower, pairs);
    for pair in pairs {
        substring_hits(text, &lower, pair, mode, &mut hits);
    }
    hits.sort_by_key(|hit| hit.range.start);
    hits
}

/// Matches made of whole segments (`bla` in `getBlaCount`), left to right, longest pair first.
fn segment_hits(text: &str, lower: &str, pairs: &[Pair]) -> Vec<Hit> {
    let segments = segments(text);
    let mut hits = Vec::new();
    let mut index = 0;
    while index < segments.len() {
        let found = pairs.iter().find_map(|pair| {
            window_at(&segments, lower, index, pair).map(|(range, count)| (range, count, pair))
        });
        let Some((range, count, pair)) = found else {
            index += 1;
            continue;
        };
        let lead = text
            .get(segments.get(index).cloned().unwrap_or_default())
            .unwrap_or_default();
        let kind = kind_for(text, range.clone(), lead, &pair.to);
        hits.push(Hit { range, kind });
        index += count;
    }
    hits
}

/// The text range and segment count of `pair.from` if the segments at `index` spell it.
fn window_at(
    segments: &[Range<usize>],
    lower: &str,
    index: usize,
    pair: &Pair,
) -> Option<(Range<usize>, usize)> {
    let window = segments.get(index..index + pair.from.len())?;
    let same =
        |(range, word): (&Range<usize>, &String)| lower.get(range.clone()) == Some(word.as_str());
    let (first, last) = (window.first()?, window.last()?);
    window
        .iter()
        .zip(&pair.from)
        .all(same)
        .then_some((first.start..last.end, window.len()))
}

/// Adds matches of `pair` inside a segment (`bla` in `blah`) that no earlier hit covers.
fn substring_hits(text: &str, lower: &str, pair: &Pair, mode: Mode, hits: &mut Vec<Hit>) {
    let needle = pair.from.concat();
    if needle.is_empty() {
        return;
    }
    for (at, _) in lower.match_indices(&needle) {
        let range = at..at + needle.len();
        let covered = hits
            .iter()
            .any(|hit| hit.range.start < range.end && range.start < hit.range.end);
        if covered {
            continue;
        }
        let kind = match mode {
            Mode::Segment => HitKind::Possible,
            Mode::Substring => {
                let source = text.get(range.clone()).unwrap_or_default();
                kind_for(text, range.clone(), source, &pair.to)
            }
        };
        hits.push(Hit { range, kind });
    }
}

/// Applies only `Rename` hits.
#[must_use]
pub fn apply(text: &str, hits: &[Hit]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for hit in hits {
        if let HitKind::Rename(new) = &hit.kind {
            out.push_str(text.get(last..hit.range.start).unwrap_or_default());
            out.push_str(new);
            last = hit.range.end;
        }
    }
    out.push_str(text.get(last..).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rename(text: &str, from: &str, to: &str, mode: Mode) -> String {
        apply(text, &find(text, &[Pair::new(from, to)], mode))
    }
    use Mode::*;

    #[test]
    fn segment_cases() {
        let cases = [
            ("getBlaById", "getHelloById"),
            ("BLA_MAX", "HELLO_MAX"),
            ("bla", "hello"),
            ("Bla", "Hello"),
            ("XMLBlaParser", "XMLHelloParser"),
            ("bla2go", "hello2go"),
            ("// the bla handler", "// the hello handler"),
            ("acme/bla:1.0", "acme/hello:1.0"),
        ];
        for (text, expected) in cases {
            assert_eq!(rename(text, "bla", "hello", Segment), expected, "{text}");
        }
    }
    #[test]
    fn possible_and_substring() {
        let pairs = [Pair::new("bla", "hello")];
        assert_eq!(
            find("tabla", &pairs, Segment),
            vec![Hit {
                range: 2..5,
                kind: HitKind::Possible
            }]
        );
        assert_eq!(
            find("Blazor", &pairs, Segment),
            vec![Hit {
                range: 0..3,
                kind: HitKind::Possible
            }]
        );
        assert_eq!(rename("tabla", "bla", "hello", Substring), "tahello");
        assert_eq!(
            find("xbLa", &pairs, Substring),
            vec![Hit {
                range: 1..4,
                kind: HitKind::MixedCase
            }]
        );
    }
    #[test]
    fn multiword_target() {
        assert_eq!(
            rename("getBlaById", "bla", "hello world", Segment),
            "getHelloWorldById"
        );
        assert_eq!(
            rename("bla_id", "bla", "hello world", Segment),
            "hello_world_id"
        );
        assert_eq!(rename("BLA", "bla", "hello world", Segment), "HELLO_WORLD");
        assert_eq!(
            rename("bla-x", "bla", "hello world", Segment),
            "hello-world-x"
        );
        assert_eq!(rename("bla", "bla", "hello world", Segment), "helloWorld");
    }
    #[test]
    fn multiword_source() {
        assert_eq!(
            rename("userProfileId", "user profile", "account", Segment),
            "accountId"
        );
        assert_eq!(
            rename("USER_PROFILE", "user profile", "account", Segment),
            "ACCOUNT"
        );
        assert_eq!(
            rename("user_profile", "user profile", "account", Segment),
            "account"
        );
    }
    #[test]
    fn unicode_offsets() {
        assert_eq!(rename("café bla", "bla", "hello", Segment), "café hello");
    }
    #[test]
    fn reversed_pair() {
        assert_eq!(
            Pair::new("bla", "hello world").reversed(),
            Pair::new("hello world", "bla")
        );
    }
}
