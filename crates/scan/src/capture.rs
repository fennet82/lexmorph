//! Turning query captures into occurrences, including embedded (injected) regions.
use crate::language::Language;
use crate::{Capture, Problem};
use config::Kind;
use std::collections::HashMap;
use std::ops::Range;
use streaming_iterator::StreamingIterator;

/// What a query capture name means, if it marks an occurrence.
///
/// `None` for `@_helper` predicates, `@inject.*`, and unknown names. A `.trim` suffix
/// (stripping sigils such as `@ivar`, `:symbol`) does not change the meaning.
#[must_use]
pub fn capture_of(name: &str) -> Option<Capture> {
    let name = name.strip_suffix(".trim").unwrap_or(name);
    match name.split_once('.') {
        Some(("def", kind)) => Kind::parse(kind).map(Capture::Def),
        Some(("text", kind)) => Kind::parse(kind).map(Capture::Text),
        _ => match name {
            "name" | "name.value" | "names" => Some(Capture::Name),
            "classes" => Some(Capture::Class),
            "import" => Some(Capture::Import),
            "include" => Some(Capture::Include),
            "skip" => Some(Capture::Skip),
            _ => None,
        },
    }
}

/// Leading characters `.trim` captures drop.
const SIGILS: &[char] = &['@', ':', '$', '&', '*'];

/// Capture names a query may use without producing an occurrence.
#[must_use]
pub fn is_directive(name: &str) -> bool {
    name.starts_with('_') || name.starts_with("inject.")
}

/// Which capture wins when two cover the same text: higher wins.
#[must_use]
pub const fn priority(capture: Capture) -> u8 {
    match capture {
        Capture::Skip => 4,
        Capture::Def(_) => 3,
        Capture::Import | Capture::Include => 2,
        Capture::Name | Capture::Class => 1,
        Capture::Text(_) => 0,
    }
}

/// Occurrence candidates: range -> (capture, pattern index).
pub type Best = HashMap<Range<usize>, (Capture, usize)>;

/// Collects one file's occurrences, recursing into embedded regions.
pub struct Collector<'a> {
    /// The parser, reused across files.
    pub parser: &'a mut tree_sitter::Parser,
    /// The file's text.
    pub source: &'a str,
    /// ASCII-lowercased dictionary words; text without one of them is skipped.
    pub words: &'a [String],
    /// The winning capture for each range so far.
    pub best: Best,
    /// Embedded regions skipped for syntax errors: (offset, language name).
    pub skipped: Vec<(usize, &'static str)>,
}

impl std::fmt::Debug for Collector<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collector")
            .field("best", &self.best.len())
            .finish_non_exhaustive()
    }
}

/// Injection depth limit (md → html → script).
const MAX_DEPTH: usize = 3;

impl Collector<'_> {
    /// Whether `source[range]` contains a dictionary word, ignoring ASCII case.
    fn has_word(&self, range: Range<usize>) -> bool {
        let Some(bytes) = self.source.as_bytes().get(range) else {
            return false;
        };
        self.words.iter().any(|word| {
            bytes
                .windows(word.len())
                .any(|window| window.eq_ignore_ascii_case(word.as_bytes()))
        })
    }

    /// Records `capture` for `range` unless a higher-priority (or earlier-pattern) capture holds it.
    fn insert(&mut self, range: Range<usize>, capture: Capture, pattern: usize) {
        let better = match self.best.get(&range) {
            None => true,
            Some(&(old, old_pattern)) => {
                priority(capture) > priority(old)
                    || (priority(capture) == priority(old) && pattern < old_pattern)
            }
        };
        if better {
            self.best.insert(range, (capture, pattern));
        }
    }

    /// Runs `language`'s query over the source (only `region` for embedded code), then its injections.
    ///
    /// # Errors
    ///
    /// [`Problem::ParseError`] when this region has syntax errors (errors in injected regions
    /// are recorded in `skipped` instead); [`Problem::Grammar`] when the language fails to load.
    pub fn collect(
        &mut self,
        language: Language,
        region: Option<tree_sitter::Range>,
        depth: usize,
    ) -> Result<(), Problem> {
        let grammar = |error: &dyn std::fmt::Display| Problem::Grammar(error.to_string());
        let query = language.query().map_err(|error| grammar(&error))?;
        self.parser
            .set_language(&language.grammar())
            .map_err(|error| grammar(&error))?;
        self.parser
            .set_included_ranges(region.as_slice())
            .map_err(|error| grammar(&error))?;
        let tree = self
            .parser
            .parse(self.source, None)
            .filter(|parsed| !parsed.root_node().has_error())
            .ok_or(Problem::ParseError)?;
        let names = query.capture_names();
        let name_of = |index: u32| names.get(index as usize).copied().unwrap_or("");
        // child content range -> (pattern index, region, child_language); lowest pattern wins
        let mut inject: HashMap<Range<usize>, (usize, tree_sitter::Range, Language)> =
            HashMap::default();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut matches = cursor.matches(query, tree.root_node(), self.source.as_bytes());
        while let Some(matched) = matches.next() {
            for node_capture in matched.captures() {
                let name = name_of(node_capture.index);
                let mut range = node_capture.node.byte_range();
                if let Some(child) = name.strip_prefix("inject.") {
                    let child = match child {
                        "content" => matched
                            .captures()
                            .iter()
                            .find(|node_capture| name_of(node_capture.index) == "inject.lang")
                            .and_then(|node_capture| {
                                self.source.get(node_capture.node.byte_range())
                            })
                            .and_then(Language::by_token),
                        other => Language::by_name(other),
                    };
                    if let Some(child_language) =
                        child.filter(|_| depth < MAX_DEPTH && self.has_word(range.clone()))
                    {
                        let entry = inject.entry(range).or_insert_with(|| {
                            (
                                matched.pattern_index,
                                node_capture.node.range(),
                                child_language,
                            )
                        });
                        if matched.pattern_index < entry.0 {
                            *entry = (
                                matched.pattern_index,
                                node_capture.node.range(),
                                child_language,
                            );
                        }
                    }
                    continue;
                }
                let Some(capture) = capture_of(name) else {
                    continue;
                };
                let split = match name {
                    // `class="a b"`, `class:a`, `href="#a"`: whitespace-separated selector names
                    "classes" => Some(class_tokens(self.source, range.clone())),
                    // `{count + 1}`, `@click="add"`: the identifiers inside an expression
                    "names" => Some(identifier_tokens(self.source, range.clone())),
                    _ => None,
                };
                if let Some(tokens) = split {
                    for token in tokens {
                        if self.has_word(token.clone()) {
                            self.insert(token, capture, matched.pattern_index);
                        }
                    }
                    continue;
                }
                let text = self.source.get(range.clone()).unwrap_or_default();
                if name == "name.value" {
                    // `--from=stage`: only the part after `=` is the name
                    range.start += text.find('=').map_or(0, |index| index + 1);
                } else if name.strip_suffix(".trim").is_some() {
                    range.start += text.len() - text.trim_start_matches(SIGILS).len();
                } else if matches!(capture, Capture::Import | Capture::Include) {
                    range = unquote(text).map_or_else(
                        || range.clone(),
                        |quoted| range.start + 1..range.start + 1 + quoted.len(),
                    );
                }
                if self.has_word(range.clone()) {
                    self.insert(range, capture, matched.pattern_index);
                }
            }
        }
        for (_, region, child_language) in inject.into_values() {
            if self
                .collect(child_language, Some(region), depth + 1)
                .is_err()
            {
                self.skipped
                    .push((region.start_byte, child_language.spec().name));
            }
        }
        Ok(())
    }
}

/// The text between matching quotes, if `text` is quoted.
fn unquote(text: &str) -> Option<&str> {
    ['"', '\'']
        .iter()
        .find_map(|&quote| text.strip_prefix(quote)?.strip_suffix(quote))
}

/// Byte ranges of the runs of `source[range]` whose characters satisfy `keep`.
fn runs(source: &str, range: Range<usize>, keep: impl Fn(char) -> bool) -> Vec<Range<usize>> {
    let Some(text) = source.get(range.clone()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut start = None;
    for (index, character) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, keep(character) && index < text.len()) {
            (None, true) => start = Some(index),
            (Some(run_start), false) => {
                out.push(range.start + run_start..range.start + index);
                start = None;
            }
            (None, false) | (Some(_), true) => {}
        }
    }
    out
}

/// Selector names in a class/id attribute: whitespace-separated, without a `class:` or `#` prefix.
fn class_tokens(source: &str, range: Range<usize>) -> Vec<Range<usize>> {
    runs(source, range, |character| !character.is_whitespace())
        .into_iter()
        .filter_map(|run| {
            let text = source.get(run.clone())?;
            let name = text.rsplit(':').next()?.trim_start_matches(['#', '.']);
            Some(run.end - name.len()..run.end).filter(|name_range| !name_range.is_empty())
        })
        .collect()
}

/// Identifier tokens (`[A-Za-z0-9_$]` runs) in an expression.
fn identifier_tokens(source: &str, range: Range<usize>) -> Vec<Range<usize>> {
    runs(source, range, |character| {
        character.is_ascii_alphanumeric() || character == '_' || character == '$'
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_absolute() {
        let source = "x class=\"bla-a  #b class:c\"";
        let tokens: Vec<&str> = class_tokens(source, 9..26)
            .into_iter()
            .map(|range| source.get(range).unwrap())
            .collect();
        assert_eq!(tokens, ["bla-a", "b", "c"]);
        let source = "{() => blaCount++ + $x}";
        let tokens: Vec<&str> = identifier_tokens(source, 0..source.len())
            .into_iter()
            .map(|range| source.get(range).unwrap())
            .collect();
        assert_eq!(tokens, ["blaCount", "$x"]);
        assert_eq!(unquote("\"./a.css\""), Some("./a.css"));
    }
}
