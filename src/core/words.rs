//! Case-preserving word matching inside identifiers (`blaName`, `BLA_NAME`, `bla-name`).

use serde::{Deserialize, Serialize};
use std::ops::Range;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    #[default]
    Segment,
    Substring,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pair {
    pub from: Vec<String>,
    pub to: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum HitKind {
    Rename(String),
    Possible,
    MixedCase,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hit {
    pub range: Range<usize>,
    pub kind: HitKind,
}

impl Pair {
    pub fn new(from: &str, to: &str) -> Pair {
        let split = |s: &str| {
            s.split_whitespace()
                .map(|w| w.to_ascii_lowercase())
                .collect()
        };
        Pair {
            from: split(from),
            to: split(to),
        }
    }
    pub fn reversed(&self) -> Pair {
        Pair {
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Case {
    Lower,
    Title,
    Upper,
}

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

fn render(text: &str, range: Range<usize>, case: Case, to: &[String]) -> String {
    let tok = &text[token(text, range)];
    let sep = if tok.contains('_') {
        "_"
    } else if tok.contains('-') {
        "-"
    } else if case == Case::Upper {
        "_"
    } else {
        ""
    };
    let title = |w: &str| {
        let mut c = w.chars();
        c.next()
            .map(|f| f.to_ascii_uppercase().to_string() + c.as_str())
            .unwrap_or_default()
    };
    to.iter()
        .enumerate()
        .map(|(i, w)| match case {
            Case::Upper => w.to_ascii_uppercase(),
            Case::Title => title(w),
            Case::Lower if i == 0 || !sep.is_empty() => w.clone(),
            Case::Lower => title(w),
        })
        .collect::<Vec<_>>()
        .join(sep)
}

fn kind_for(text: &str, range: Range<usize>, case_src: &str, to: &[String]) -> HitKind {
    match case_of(case_src) {
        Some(c) => HitKind::Rename(render(text, range, c, to)),
        None => HitKind::MixedCase,
    }
}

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
                Mode::Substring => kind_for(text, range.clone(), &text[range.clone()], &p.to),
            };
            hits.push(Hit { range, kind });
        }
    }
    hits.sort_by_key(|h| h.range.start);
    hits
}

/// Applies only `Rename` hits.
pub fn apply(text: &str, hits: &[Hit]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut last = 0;
    for h in hits {
        if let HitKind::Rename(new) = &h.kind {
            out.push_str(&text[last..h.range.start]);
            out.push_str(new);
            last = h.range.end;
        }
    }
    out.push_str(&text[last..]);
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
