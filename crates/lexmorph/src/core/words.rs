//! Case-preserving word matching inside identifiers (`blaName`, `BLA_NAME`, `bla-name`).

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
        let split = |s: &str| s.split_whitespace().map(str::to_ascii_lowercase).collect();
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

/// The casing of `s`; `None` for mixed case (`bLa`).
fn case_of(s: &str) -> Option<Case> {
    let mut letters = s.bytes().filter(u8::is_ascii_alphabetic);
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
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    let mut prev: Option<u8> = None;
    for (i, &c) in b.iter().enumerate() {
        let p = prev.replace(c);
        if !c.is_ascii_alphanumeric() {
            if let Some(s) = start.take() {
                out.push(s..i);
            }
            continue;
        }
        match (start, p) {
            (Some(s), Some(p)) => {
                let next_lower = b.get(i + 1).is_some_and(u8::is_ascii_lowercase);
                let split = (p.is_ascii_lowercase() && c.is_ascii_uppercase())
                    || (p.is_ascii_uppercase() && c.is_ascii_uppercase() && next_lower)
                    || (p.is_ascii_alphabetic() != c.is_ascii_alphabetic());
                if split {
                    out.push(s..i);
                    start = Some(i);
                }
            }
            _ => start = Some(i),
        }
    }
    if let Some(s) = start {
        out.push(s..b.len());
    }
    out
}

/// The maximal run of `[A-Za-z0-9_-]` around `r`.
#[must_use]
pub fn token(text: &str, r: Range<usize>) -> Range<usize> {
    let b = text.as_bytes();
    let ok = |c: u8| c.is_ascii_alphanumeric() || c == b'_' || c == b'-';
    let mut s = r.start;
    while s
        .checked_sub(1)
        .and_then(|i| b.get(i))
        .is_some_and(|&c| ok(c))
    {
        s -= 1;
    }
    let mut e = r.end;
    while b.get(e).is_some_and(|&c| ok(c)) {
        e += 1;
    }
    s..e
}

/// The replacement words `to`, cased and joined like the token around `range`.
fn render(text: &str, range: Range<usize>, case: Case, to: &[String]) -> String {
    let tok = text.get(token(text, range)).unwrap_or_default();
    // keep the token's separator; SCREAMING words without one get `_`
    let sep = if tok.contains('-') && !tok.contains('_') {
        "-"
    } else if tok.contains('_') || case == Case::Upper {
        "_"
    } else {
        ""
    };
    let title = |w: &str| {
        let mut c = w.chars();
        c.next()
            .map_or_default(|f| f.to_ascii_uppercase().to_string() + c.as_str())
    };
    to.iter()
        .enumerate()
        .map(|(i, w)| match case {
            Case::Upper => w.to_ascii_uppercase(),
            // camelCase: the first word stays lower, later ones are capitalized
            Case::Lower if i == 0 || !sep.is_empty() => w.clone(),
            Case::Title | Case::Lower => title(w),
        })
        .collect::<Vec<_>>()
        .join(sep)
}

/// A rename cased like `case_src`, or a mixed-case report.
fn kind_for(text: &str, range: Range<usize>, case_src: &str, to: &[String]) -> HitKind {
    case_of(case_src).map_or(HitKind::MixedCase, |c| {
        HitKind::Rename(render(text, range, c, to))
    })
}

/// Every match of `pairs` in `text`, case-preserving, honoring `mode`.
#[must_use]
pub fn find(text: &str, pairs: &[Pair], mode: Mode) -> Vec<Hit> {
    let lower = text.to_ascii_lowercase();
    let segs = segments(text);
    let mut hits = Vec::new();
    let mut i = 0;
    'outer: while i < segs.len() {
        for p in pairs {
            let Some(win) = segs.get(i..i + p.from.len()) else {
                continue;
            };
            let same = |(r, w): (&Range<usize>, &String)| lower.get(r.clone()) == Some(w.as_str());
            if let (Some(first), Some(last)) = (win.first(), win.last())
                && win.iter().zip(&p.from).all(same)
            {
                let n = win.len();
                let range = first.start..last.end;
                let lead = text.get(first.clone()).unwrap_or_default();
                let kind = kind_for(text, range.clone(), lead, &p.to);
                hits.push(Hit { range, kind });
                i += n;
                continue 'outer;
            }
        }
        i += 1;
    }
    for p in pairs {
        let needle = p.from.concat();
        if needle.is_empty() {
            continue;
        }
        for (at, _) in lower.match_indices(&needle) {
            let range = at..at + needle.len();
            if hits
                .iter()
                .any(|h| h.range.start < range.end && range.start < h.range.end)
            {
                continue;
            }
            let kind = match mode {
                Mode::Segment => HitKind::Possible,
                Mode::Substring => {
                    let src = text.get(range.clone()).unwrap_or_default();
                    kind_for(text, range.clone(), src, &p.to)
                }
            };
            hits.push(Hit { range, kind });
        }
    }
    hits.sort_by_key(|h| h.range.start);
    hits
}

/// Applies only `Rename` hits.
#[must_use]
pub fn apply(text: &str, hits: &[Hit]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for h in hits {
        if let HitKind::Rename(new) = &h.kind {
            out.push_str(text.get(last..h.range.start).unwrap_or_default());
            out.push_str(new);
            last = h.range.end;
        }
    }
    out.push_str(text.get(last..).unwrap_or_default());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(text: &str, from: &str, to: &str, mode: Mode) -> String {
        apply(text, &find(text, &[Pair::new(from, to)], mode))
    }
    use Mode::*;

    #[test]
    fn segment_cases() {
        assert_eq!(r("getBlaById", "bla", "hello", Segment), "getHelloById");
        assert_eq!(r("BLA_MAX", "bla", "hello", Segment), "HELLO_MAX");
        assert_eq!(r("bla", "bla", "hello", Segment), "hello");
        assert_eq!(r("Bla", "bla", "hello", Segment), "Hello");
        assert_eq!(r("XMLBlaParser", "bla", "hello", Segment), "XMLHelloParser");
        assert_eq!(r("bla2go", "bla", "hello", Segment), "hello2go");
        assert_eq!(
            r("// the bla handler", "bla", "hello", Segment),
            "// the hello handler"
        );
        assert_eq!(r("acme/bla:1.0", "bla", "hello", Segment), "acme/hello:1.0");
    }
    #[test]
    fn possible_and_substring() {
        let p = [Pair::new("bla", "hello")];
        assert_eq!(
            find("tabla", &p, Segment),
            vec![Hit {
                range: 2..5,
                kind: HitKind::Possible
            }]
        );
        assert_eq!(
            find("Blazor", &p, Segment),
            vec![Hit {
                range: 0..3,
                kind: HitKind::Possible
            }]
        );
        assert_eq!(r("tabla", "bla", "hello", Substring), "tahello");
        assert_eq!(
            find("xbLa", &p, Substring),
            vec![Hit {
                range: 1..4,
                kind: HitKind::MixedCase
            }]
        );
    }
    #[test]
    fn multiword_target() {
        assert_eq!(
            r("getBlaById", "bla", "hello world", Segment),
            "getHelloWorldById"
        );
        assert_eq!(r("bla_id", "bla", "hello world", Segment), "hello_world_id");
        assert_eq!(r("BLA", "bla", "hello world", Segment), "HELLO_WORLD");
        assert_eq!(r("bla-x", "bla", "hello world", Segment), "hello-world-x");
        assert_eq!(r("bla", "bla", "hello world", Segment), "helloWorld");
    }
    #[test]
    fn multiword_source() {
        assert_eq!(
            r("userProfileId", "user profile", "account", Segment),
            "accountId"
        );
        assert_eq!(
            r("USER_PROFILE", "user profile", "account", Segment),
            "ACCOUNT"
        );
        assert_eq!(
            r("user_profile", "user profile", "account", Segment),
            "account"
        );
    }
    #[test]
    fn unicode_offsets() {
        assert_eq!(r("café bla", "bla", "hello", Segment), "café hello");
    }
    #[test]
    fn reversed_pair() {
        assert_eq!(
            Pair::new("bla", "hello world").reversed(),
            Pair::new("hello world", "bla")
        );
    }
}
