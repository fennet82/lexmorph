//! Turning query captures into occurrences, including embedded (injected) regions.
use crate::config::Kind;
use crate::core::lang::Lang;
use crate::core::scan::{Cap, Problem};
use std::collections::HashMap;
use std::ops::Range;
use streaming_iterator::StreamingIterator;

/// What a query capture name means, if it marks an occurrence.
///
/// `None` for `@_helper` predicates, `@inject.*`, and unknown names. A `.trim` suffix
/// (stripping sigils such as `@ivar`, `:symbol`) does not change the meaning.
#[must_use]
pub fn cap_of(name: &str) -> Option<Cap> {
    let name = name.strip_suffix(".trim").unwrap_or(name);
    match name.split_once('.') {
        Some(("def", k)) => Kind::parse(k).map(Cap::Def),
        Some(("text", k)) => Kind::parse(k).map(Cap::Text),
        _ => match name {
            "name" | "name.value" | "names" => Some(Cap::Name),
            "classes" => Some(Cap::Class),
            "import" => Some(Cap::Import),
            "include" => Some(Cap::Include),
            "skip" => Some(Cap::Skip),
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
pub const fn priority(c: Cap) -> u8 {
    match c {
        Cap::Skip => 4,
        Cap::Def(_) => 3,
        Cap::Import | Cap::Include => 2,
        Cap::Name | Cap::Class => 1,
        Cap::Text(_) => 0,
    }
}

/// Occurrence candidates: range -> (cap, pattern index).
pub type Best = HashMap<Range<usize>, (Cap, usize)>;

/// Collects one file's occurrences, recursing into embedded regions.
pub struct Collector<'a> {
    /// The parser, reused across files.
    pub parser: &'a mut tree_sitter::Parser,
    /// The file's text.
    pub src: &'a str,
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
    /// Whether `src[r]` contains a dictionary word, ignoring ASCII case.
    fn has_word(&self, r: Range<usize>) -> bool {
        let Some(t) = self.src.as_bytes().get(r) else {
            return false;
        };
        self.words.iter().any(|w| {
            t.windows(w.len())
                .any(|x| x.eq_ignore_ascii_case(w.as_bytes()))
        })
    }

    /// Records `cap` for `r` unless a higher-priority (or earlier-pattern) capture holds it.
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

    /// Runs `lang`'s query over the source (only `region` for embedded code), then its injections.
    ///
    /// # Errors
    ///
    /// [`Problem::ParseError`] when this region has syntax errors (errors in injected regions
    /// are recorded in `skipped` instead); [`Problem::Grammar`] when the language fails to load.
    pub fn collect(
        &mut self,
        lang: Lang,
        region: Option<tree_sitter::Range>,
        depth: usize,
    ) -> Result<(), Problem> {
        let grammar = |e: &dyn std::fmt::Display| Problem::Grammar(e.to_string());
        let q = lang.query().map_err(|e| grammar(&e))?;
        self.parser
            .set_language(&lang.language())
            .map_err(|e| grammar(&e))?;
        self.parser
            .set_included_ranges(region.as_slice())
            .map_err(|e| grammar(&e))?;
        let tree = self
            .parser
            .parse(self.src, None)
            .filter(|t| !t.root_node().has_error())
            .ok_or(Problem::ParseError)?;
        let names = q.capture_names();
        let name_of = |i: u32| names.get(i as usize).copied().unwrap_or("");
        // child content range -> (pattern index, region, language); lowest pattern wins
        let mut inject: HashMap<Range<usize>, (usize, tree_sitter::Range, Lang)> =
            HashMap::default();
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
                            .or_insert_with(|| (m.pattern_index, c.node.range(), l));
                        if m.pattern_index < e.0 {
                            *e = (m.pattern_index, c.node.range(), l);
                        }
                    }
                    continue;
                }
                let Some(cap) = cap_of(name) else { continue };
                let split = match name {
                    // `class="a b"`, `class:a`, `href="#a"`: whitespace-separated selector names
                    "classes" => Some(class_tokens(self.src, r.clone())),
                    // `{count + 1}`, `@click="add"`: the identifiers inside an expression
                    "names" => Some(ident_tokens(self.src, r.clone())),
                    _ => None,
                };
                if let Some(toks) = split {
                    for tok in toks {
                        if self.has_word(tok.clone()) {
                            self.insert(tok, cap, m.pattern_index);
                        }
                    }
                    continue;
                }
                let text = self.src.get(r.clone()).unwrap_or_default();
                if name == "name.value" {
                    // `--from=stage`: only the part after `=` is the name
                    r.start += text.find('=').map_or(0, |i| i + 1);
                } else if name.strip_suffix(".trim").is_some() {
                    r.start += text.len() - text.trim_start_matches(SIGILS).len();
                } else if matches!(cap, Cap::Import | Cap::Include) {
                    r = unquote(text)
                        .map_or_else(|| r.clone(), |t| r.start + 1..r.start + 1 + t.len());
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

/// The text between matching quotes, if `text` is quoted.
fn unquote(text: &str) -> Option<&str> {
    ['"', '\'']
        .iter()
        .find_map(|&q| text.strip_prefix(q)?.strip_suffix(q))
}

/// Byte ranges of the runs of `src[r]` whose characters satisfy `keep`.
fn runs(src: &str, r: Range<usize>, keep: impl Fn(char) -> bool) -> Vec<Range<usize>> {
    let Some(text) = src.get(r.clone()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut start = None;
    for (i, ch) in text
        .char_indices()
        .chain(std::iter::once((text.len(), ' ')))
    {
        match (start, keep(ch) && i < text.len()) {
            (None, true) => start = Some(i),
            (Some(s), false) => {
                out.push(r.start + s..r.start + i);
                start = None;
            }
            (None, false) | (Some(_), true) => {}
        }
    }
    out
}

/// Selector names in a class/id attribute: whitespace-separated, without a `class:` or `#` prefix.
fn class_tokens(src: &str, r: Range<usize>) -> Vec<Range<usize>> {
    runs(src, r, |c| !c.is_whitespace())
        .into_iter()
        .filter_map(|t| {
            let text = src.get(t.clone())?;
            let name = text.rsplit(':').next()?.trim_start_matches(['#', '.']);
            Some(t.end - name.len()..t.end).filter(|n| !n.is_empty())
        })
        .collect()
}

/// Identifier tokens (`[A-Za-z0-9_$]` runs) in an expression.
fn ident_tokens(src: &str, r: Range<usize>) -> Vec<Range<usize>> {
    runs(src, r, |c| {
        c.is_ascii_alphanumeric() || c == '_' || c == '$'
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_absolute() {
        let src = "x class=\"bla-a  #b class:c\"";
        let t: Vec<&str> = class_tokens(src, 9..26)
            .into_iter()
            .map(|r| src.get(r).unwrap())
            .collect();
        assert_eq!(t, ["bla-a", "b", "c"]);
        let src = "{() => blaCount++ + $x}";
        let t: Vec<&str> = ident_tokens(src, 0..src.len())
            .into_iter()
            .map(|r| src.get(r).unwrap())
            .collect();
        assert_eq!(t, ["blaCount", "$x"]);
        assert_eq!(unquote("\"./a.css\""), Some("./a.css"));
    }
}
