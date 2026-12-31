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

impl std::fmt::Display for Mode {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.pad(match self {
            Self::Segment => "segment",
            Self::Substring => "substring",
        })
    }
}

/// One dictionary entry, as lowercase words (`user id` → `["user", "id"]`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Pair {
    /// The words to replace.
    #[serde(serialize_with = "spaced")]
    pub from: Vec<String>,
    /// Their replacement.
    #[serde(serialize_with = "spaced")]
    pub to: Vec<String>,
}

/// Serializes `words` as the config writes them: `user id`.
fn spaced<S: serde::Serializer>(words: &[String], serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(&words.join(" "))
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
    let matched = text.get(range.clone()).unwrap_or_default();
    let identifier = text.get(token(text, range)).unwrap_or_default();
    // keep the match's own separator; SCREAMING words without one get `_`
    let separator = if matched.contains(' ') {
        " "
    } else if identifier.contains('-') && !identifier.contains('_') {
        "-"
    } else if identifier.contains('_') || case == Case::Upper {
        "_"
    } else {
        ""
    };
    // prose starts a sentence (`User id`) or a heading (`User Id`)
    let sentence = matched
        .rsplit_once(' ')
        .is_some_and(|(_, last)| last.starts_with(|first: char| first.is_ascii_lowercase()));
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
            Case::Title if index > 0 && sentence => word.clone(),
            Case::Title | Case::Lower => title(word),
        })
        .collect::<Vec<_>>()
        .join(separator)
}

/// Whether `identifier` has several letters, all uppercase (`S3_MAX`).
fn is_screaming(identifier: &str) -> bool {
    let mut letters = identifier.bytes().filter(u8::is_ascii_alphabetic);
    letters.clone().count() > 1 && letters.all(|letter| letter.is_ascii_uppercase())
}

/// A rename cased like `case_source`, or a mixed-case report.
fn kind_for(text: &str, range: Range<usize>, case_source: &str, to: &[String]) -> HitKind {
    let one_letter = case_source.bytes().filter(u8::is_ascii_alphabetic).count() == 1;
    let case = match case_of(case_source) {
        // the `S` of `S3_MAX` says nothing on its own; the rest of the identifier does
        Some(Case::Title)
            if one_letter
                && is_screaming(text.get(token(text, range.clone())).unwrap_or_default()) =>
        {
            Some(Case::Upper)
        }
        // `get2fa` is camelCase: a digit cannot show it, but the word replacing it has to
        Some(Case::Lower)
            if case_source.starts_with(|first: char| first.is_ascii_digit())
                && text
                    .get(..range.start)
                    .is_some_and(|before| before.ends_with(char::is_alphabetic)) =>
        {
            Some(Case::Title)
        }
        case => case,
    };
    case.map_or(HitKind::MixedCase, |case| {
        HitKind::Rename(render(text, range, case, to))
    })
}

/// Every match of `pairs` in `text`, case-preserving, honoring `mode`; the longest pair wins.
#[must_use]
pub fn find(text: &str, pairs: &[Pair], mode: Mode) -> Vec<Hit> {
    let lower = text.to_ascii_lowercase();
    let mut hits = segment_hits(text, &lower, pairs, mode);
    let mut longest_first: Vec<(String, &Pair)> = pairs
        .iter()
        .map(|pair| (pair.from.concat(), pair))
        .collect();
    longest_first.sort_by_key(|(needle, _)| std::cmp::Reverse(needle.len()));
    for (needle, pair) in longest_first {
        substring_hits(text, &lower, &needle, pair, mode, &mut hits);
    }
    hits.sort_by_key(|hit| hit.range.start);
    hits
}

/// Matches made of whole segments (`bla` in `getBlaCount`), left to right, longest pair first.
fn segment_hits(text: &str, lower: &str, pairs: &[Pair], mode: Mode) -> Vec<Hit> {
    let segments = segments(text);
    let mut hits = Vec::new();
    let mut index = 0;
    while index < segments.len() {
        let found = pairs
            .iter()
            .filter_map(|pair| Some((window_at(&segments, lower, index, pair)?, pair)))
            .max_by_key(|(window, _)| window.range.len());
        let Some((window, pair)) = found else {
            index += 1;
            continue;
        };
        let range = window.range;
        let lead = text.get(window.lead).unwrap_or_default();
        let kind = if mode == Mode::Segment && inside_word(text, &range) {
            HitKind::Possible
        } else {
            kind_for(text, range.clone(), lead, &pair.to)
        };
        hits.push(Hit { range, kind });
        index += window.segments;
    }
    hits
}

/// Whether an accented letter continues the word on either side (`cole` in `école`).
///
/// [`segments`] sees ASCII only. Scripts without case (`修改bla`) do not join words.
fn inside_word(text: &str, range: &Range<usize>) -> bool {
    let matched = text.get(range.clone()).unwrap_or_default();
    let before = text.get(..range.start).and_then(|head| head.chars().last());
    let after = text.get(range.end..).and_then(|tail| tail.chars().next());
    let starts_lower = matched.starts_with(|first: char| first.is_ascii_lowercase());
    let joins_before = before.is_some_and(|letter| {
        !letter.is_ascii() && (letter.is_uppercase() || letter.is_lowercase() && starts_lower)
    });
    joins_before || after.is_some_and(|letter| !letter.is_ascii() && letter.is_lowercase())
}

/// A dictionary term found at some segment.
struct Window {
    /// The text it covers.
    range: Range<usize>,
    /// Its first word, whose casing the replacement takes.
    lead: Range<usize>,
    /// How many segments it covers.
    segments: usize,
}

/// `pair.from` if the segments at `index` spell it, its words apart by nothing, `_`, `-` or a space.
fn window_at(segments: &[Range<usize>], lower: &str, index: usize, pair: &Pair) -> Option<Window> {
    let mut lead: Option<Range<usize>> = None;
    let mut end = 0;
    let mut count = 0;
    for word in &pair.from {
        let start = segments.get(index + count)?.start;
        count += letter_digit_runs(word);
        let range = start..segments.get(index + count - 1)?.end;
        let gap = lead.as_ref().map_or(Some(""), |_| lower.get(end..start));
        if lower.get(range.clone()) != Some(word) || !matches!(gap, Some("" | "_" | "-" | " ")) {
            return None;
        }
        end = range.end;
        lead.get_or_insert(range);
    }
    let lead = lead?;
    Some(Window {
        range: lead.start..end,
        lead,
        segments: count,
    })
}

/// How many segments a dictionary word spans: `s3` is a letter run and a digit run.
fn letter_digit_runs(word: &str) -> usize {
    let bytes = word.as_bytes();
    let changes = bytes.windows(2).filter(
        |pair| matches!(pair, [left, right] if left.is_ascii_digit() != right.is_ascii_digit()),
    );
    1 + changes.count()
}

/// Adds matches of `needle` inside a segment (`bla` in `blah`) that no earlier hit covers.
fn substring_hits(
    text: &str,
    lower: &str,
    needle: &str,
    pair: &Pair,
    mode: Mode,
    hits: &mut Vec<Hit>,
) {
    if needle.is_empty() {
        return;
    }
    for (at, _) in lower.match_indices(needle) {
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
    fn a_term_never_matches_across_punctuation() {
        let kept = [
            "SELECT user, id FROM t",
            "Each user. Id cards",
            "user (id)",
            "user\n * id",
            "user$id",
        ];
        for text in kept {
            assert_eq!(rename(text, "user id", "account key", Segment), text);
        }
    }
    #[test]
    fn a_term_in_prose_keeps_its_space() {
        let cases = [
            ("the user id is", "the account key is"),
            ("User id", "Account key"),
            ("User Id", "Account Key"),
            ("USER ID", "ACCOUNT KEY"),
        ];
        for (text, expected) in cases {
            assert_eq!(rename(text, "user id", "account key", Segment), expected);
            assert_eq!(rename(expected, "account key", "user id", Segment), text);
        }
    }
    #[test]
    fn the_longest_pair_wins_in_any_order() {
        let mut pairs = [
            Pair::new("user", "member"),
            Pair::new("user id", "account key"),
        ];
        for mode in [Segment, Substring] {
            for _ in 0..2 {
                assert_eq!(apply("userId", &find("userId", &pairs, mode)), "accountKey");
                assert_eq!(
                    apply("xuserid", &find("xuserid", &pairs, Substring)),
                    "xaccountKey"
                );
                pairs.reverse();
            }
        }
    }
    #[test]
    fn a_word_that_starts_with_a_digit_keeps_camel_case() {
        for (old, new) in [("get2faCode", "getMfaCode"), ("get_2fa", "get_mfa")] {
            assert_eq!(rename(old, "2fa", "mfa", Segment), new);
            assert_eq!(rename(new, "mfa", "2fa", Segment), old);
        }
    }
    #[test]
    fn words_with_digits_match_and_reverse() {
        let cases = [
            ("blaClient", "s3Client"),
            ("BLA_MAX", "S3_MAX"),
            ("getBla", "getS3"),
            ("bla", "s3"),
        ];
        for (old, new) in cases {
            assert_eq!(rename(old, "bla", "s3", Segment), new);
            assert_eq!(rename(new, "s3", "bla", Segment), old);
        }
        assert_eq!(rename("blaBla", "blabla", "x", Segment), "blaBla");
    }
    #[test]
    fn accented_letters_are_part_of_the_word() {
        assert_eq!(rename("école", "cole", "x", Segment), "école");
        assert_eq!(rename("blaé", "bla", "x", Segment), "blaé");
        assert_eq!(rename("修改bla的", "bla", "hello", Segment), "修改hello的");
        assert_eq!(rename("éBla", "bla", "hello", Segment), "éHello");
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
