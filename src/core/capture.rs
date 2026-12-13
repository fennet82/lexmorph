//! Turning query captures into occurrences, including embedded (injected) regions.
use crate::config::Kind;
use crate::core::lang::Lang;
use crate::core::scan::{Cap, Problem};
use std::collections::HashMap;
use std::ops::Range;
use streaming_iterator::StreamingIterator;

/// What a query capture name means; `None` for names that are not occurrences
/// (`@_helper` predicates, `@inject.*`, or a name no query should use).
pub fn cap_of(name: &str) -> Option<Cap> {
    match name.split_once('.') {
        Some(("def", k)) => Kind::parse(k).map(Cap::Def),
        Some(("text", k)) => Kind::parse(k).map(Cap::Text),
        _ => match name {
            "name" | "name.value" | "classes" => Some(Cap::Name),
            "import" => Some(Cap::Import),
            "include" => Some(Cap::Include),
            _ => None,
        },
    }
}

/// Capture names a query may use without producing an occurrence.
pub fn is_directive(name: &str) -> bool {
    name.starts_with('_') || name.starts_with("inject.")
}

pub fn priority(c: Cap) -> u8 {
    match c {
        Cap::Def(_) => 3,
        Cap::Import | Cap::Include => 2,
        Cap::Name => 1,
        Cap::Text(_) => 0,
    }
}

/// Occurrence candidates: range -> (cap, pattern index).
pub type Best = HashMap<Range<usize>, (Cap, usize)>;

/// Collects one file's occurrences, recursing into embedded regions.
pub struct Collector<'a> {
    pub parser: &'a mut tree_sitter::Parser,
    pub src: &'a str,
    /// ASCII-lowercased dictionary words; text without one of them is skipped
    pub words: &'a [String],
    pub best: Best,
    /// Embedded regions skipped for syntax errors: (offset, language name)
    pub skipped: Vec<(usize, &'static str)>,
}

/// Injection depth limit (md → html → script).
const MAX_DEPTH: usize = 3;

impl Collector<'_> {
    fn has_word(&self, r: Range<usize>) -> bool {
        let Some(t) = self.src.as_bytes().get(r) else {
            return false;
        };
        self.words.iter().any(|w| {
            t.windows(w.len())
                .any(|x| x.eq_ignore_ascii_case(w.as_bytes()))
        })
    }

    fn insert(&mut self, r: Range<usize>, cap: Cap, pattern: usize) {
        let better = match self.best.get(&r) {
            None => true,
            Some(&(old, idx)) => {
                priority(cap) > priority(old) || (priority(cap) == priority(old) && pattern < idx)
            }
        };
        if better {
            self.best.insert(r, (cap, pattern));
        }
    }

    /// Runs `lang`'s query over the source (only `region` of it for embedded code), then the
    /// regions it injects. A syntax error in `lang`'s own parse is `Problem::ParseError`.
    pub fn collect(
        &mut self,
        lang: Lang,
        region: Option<tree_sitter::Range>,
        depth: usize,
    ) -> Result<(), Problem> {
        let q = lang.query().map_err(|_| Problem::Grammar)?;
        self.parser
            .set_language(&lang.language())
            .map_err(|_| Problem::Grammar)?;
        self.parser
            .set_included_ranges(region.as_slice())
            .map_err(|_| Problem::Grammar)?;
        let tree = self
            .parser
            .parse(self.src, None)
            .filter(|t| !t.root_node().has_error())
            .ok_or(Problem::ParseError)?;
        let names = q.capture_names();
        let name_of = |i: u32| names.get(i as usize).copied().unwrap_or("");
        // child content range -> (pattern index, region, language); lowest pattern wins
        let mut inject: HashMap<Range<usize>, (usize, tree_sitter::Range, Lang)> = HashMap::new();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut it = cursor.matches(q, tree.root_node(), self.src.as_bytes());
        while let Some(m) = it.next() {
            for c in m.captures() {
                let name = name_of(c.index);
                let mut r = c.node.byte_range();
                if let Some(child) = name.strip_prefix("inject.") {
                    let child = match child {
                        "content" => m
                            .captures()
                            .iter()
                            .find(|c| name_of(c.index) == "inject.lang")
                            .and_then(|c| self.src.get(c.node.byte_range()))
                            .and_then(Lang::by_token),
                        n => Lang::by_name(n),
                    };
                    if let Some(l) = child.filter(|_| depth < MAX_DEPTH && self.has_word(r.clone()))
                    {
                        let e = inject
                            .entry(r)
                            .or_insert((m.pattern_index, c.node.range(), l));
                        if m.pattern_index < e.0 {
                            *e = (m.pattern_index, c.node.range(), l);
                        }
                    }
                    continue;
                }
                let Some(cap) = cap_of(name) else { continue };
                if name == "classes" {
                    // `class="a b"`: each token is a name, looked up like an identifier
                    for tok in tokens(self.src, r) {
                        if self.has_word(tok.clone()) {
                            self.insert(tok, cap, m.pattern_index);
                        }
                    }
                    continue;
                }
                if name == "name.value" {
                    // `--from=stage`: only the part after `=` is the name
                    let eq = self.src.get(r.clone()).and_then(|t| t.find('='));
                    r.start += eq.map_or(0, |i| i + 1);
                }
                if self.has_word(r.clone()) {
                    self.insert(r, cap, m.pattern_index);
                }
            }
        }
        for (_, region, l) in inject.into_values() {
            if self.collect(l, Some(region), depth + 1).is_err() {
                self.skipped.push((region.start_byte, l.spec().name));
            }
        }
        Ok(())
    }
}

/// Byte ranges of the whitespace-separated tokens inside `r`.
fn tokens(src: &str, r: Range<usize>) -> Vec<Range<usize>> {
    let Some(text) = src.get(r.clone()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, ch.is_whitespace()) {
            (None, false) => start = Some(i),
            (Some(s), true) => {
                out.push(r.start + s..r.start + i);
                start = None;
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_absolute() {
        let src = "x class=\"bla-a  b\"";
        let t: Vec<&str> = tokens(src, 9..17).into_iter().map(|r| &src[r]).collect();
        assert_eq!(t, ["bla-a", "b"]);
    }
}
