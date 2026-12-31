//! Links in Markdown text.
use crate::Capture;
use config::Kind;
use std::ops::Range;

/// A piece of a link and what it is.
type Piece = (Range<usize>, Capture);

/// The pieces of the links and addresses in the Markdown text `source[range]`.
#[must_use]
pub fn find(source: &str, range: Range<usize>) -> Vec<Piece> {
    let text = source.get(range.clone()).unwrap_or_default();
    let mut pieces = Vec::new();
    for (index, opening) in text.match_indices("](") {
        let start = index + opening.len();
        let rest = text.get(start..).unwrap_or_default();
        // `<…>` may hold spaces
        let length = if rest.starts_with('<') {
            rest.find('>').map(|end| end + 1)
        } else {
            rest.find(|end: char| end == ')' || end.is_whitespace())
        };
        if let Some(length) = length {
            let start = range.start + start;
            pieces.extend(destination(source, start..start + length));
        }
    }
    let mut start = range.start;
    for word in text.split_inclusive(|character: char| {
        character.is_whitespace() || matches!(character, '(' | ')' | '<' | '>' | '"' | '`')
    }) {
        if is_address(word) {
            pieces.push((start..start + word.len(), Capture::Skip));
        }
        start += word.len();
    }
    pieces
}

/// The pieces of the link destination at `range`: a file and an `#anchor`, or an address.
#[must_use]
pub fn destination(source: &str, range: Range<usize>) -> Vec<Piece> {
    let text = source.get(range.clone()).unwrap_or_default();
    let inner = text.trim_prefix('<').trim_suffix('>');
    let start = range.start + usize::from(text.starts_with('<'));
    let end = start + inner.len();
    let file = inner.split('#').next().unwrap_or_default();
    if file.contains(':') || file.starts_with("//") {
        return vec![(start..end, Capture::Skip)];
    }
    let anchor = start + file.len();
    vec![
        (start..anchor, Capture::Include),
        // headings are text, so what points at them is too
        (anchor..end, Capture::Text(Kind::Text)),
    ]
}

/// Whether `word` is a URL or an e-mail address.
fn is_address(word: &str) -> bool {
    let word = word.trim_end_matches(|end: char| !end.is_ascii_alphanumeric() && end != '/');
    let is_mail = word.split_once('@').is_some_and(|(user, host)| {
        let domain = host.rsplit_once('.').map_or("", |(_, domain)| domain);
        !user.is_empty() && !domain.is_empty() && domain.chars().all(char::is_alphabetic)
    });
    is_mail || word.contains("://") || word.starts_with("www.")
}
