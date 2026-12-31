//! Links in Markdown text.
use crate::Capture;
use std::ops::Range;

/// Each link in `source[range]`: a file reference to follow, or a URL to skip.
pub fn find(source: &str, range: Range<usize>) -> Vec<(Range<usize>, Capture)> {
    let text = source.get(range.clone()).unwrap_or_default();
    let mut links = Vec::new();
    let mut start = 0;
    let is_edge = |character: char| {
        character.is_whitespace() || matches!(character, '(' | ')' | '<' | '>' | '"' | '`')
    };
    for word in text.split(is_edge) {
        let before = text.get(..start).unwrap_or_default();
        let is_destination = before.ends_with("](") || before.ends_with("](<");
        let place = range.start + start..range.start + start + word.len();
        start += word.len()
            + text
                .get(start + word.len()..)
                .and_then(|rest| rest.chars().next())
                .map_or(0, char::len_utf8);
        if word.contains("://") {
            links.push((place, Capture::Skip));
        } else if is_destination && !word.starts_with(['#', '/']) && !word.contains(':') {
            links.push((place, Capture::Include));
        }
    }
    links
}
