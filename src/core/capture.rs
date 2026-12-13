//! Turning query captures into occurrences, including embedded (injected) regions.
use crate::config::Kind;
use crate::core::scan::Cap;
use std::ops::Range;

fn kind_of(name: &str) -> Kind {
    Kind::parse(name).unwrap_or_else(|| panic!("query capture uses unknown kind {name:?}"))
}

fn cap_of(name: &str) -> Cap {
    match name.split_once('.') {
        Some(("def", k)) => Cap::Def(kind_of(k)),
        Some(("text", k)) => Cap::Text(kind_of(k)),
        _ if name == "name" || name == "name.value" => Cap::Name,
        _ if name == "import" => Cap::Import,
        _ if name == "include" => Cap::Include,
        _ => panic!("unknown query capture @{name}"),
    }
}

pub fn priority(c: Cap) -> u8 {
    match c {
        Cap::Def(_) => 3,
        Cap::Import | Cap::Include => 2,
        Cap::Name => 1,
        Cap::Text(_) => 0,
    }
}

/// range -> (cap, pattern index)
pub type Best = std::collections::HashMap<Range<usize>, (Cap, usize)>;

fn insert(best: &mut Best, r: Range<usize>, cap: Cap, pattern: usize) {
    let better = match best.get(&r) {
        None => true,
        Some(&(old, idx)) => {
            priority(cap) > priority(old) || (priority(cap) == priority(old) && pattern < idx)
        }
    };
    if better {
        best.insert(r, (cap, pattern));
    }
}

/// Runs `lang`'s query over `src` (only `region` of it for embedded code), then the regions it injects.
/// Err when `lang`'s own parse has syntax errors.
#[allow(clippy::too_many_arguments)]
pub fn collect(
    parser: &mut tree_sitter::Parser,
    lang: crate::core::lang::Lang,
    src: &str,
    region: Option<tree_sitter::Range>,
    words: &[String],
    best: &mut Best,
    skipped: &mut Vec<(usize, &'static str)>,
    depth: usize,
) -> Result<(), ()> {
    use streaming_iterator::StreamingIterator;
    parser
        .set_language(&lang.language())
        .expect("grammar version");
    parser
        .set_included_ranges(region.as_slice())
        .expect("ranges are ordered");
    let tree = parser
        .parse(src, None)
        .filter(|t| !t.root_node().has_error())
        .ok_or(())?;
    let has = |t: &str| {
        let t = t.as_bytes();
        words.iter().any(|w| {
            t.windows(w.len())
                .any(|x| x.eq_ignore_ascii_case(w.as_bytes()))
        })
    };
    let q = lang.query();
    let names = q.capture_names();
    // child content range -> (pattern index, region, language); lowest pattern wins
    let mut inject: std::collections::HashMap<
        Range<usize>,
        (usize, tree_sitter::Range, crate::core::lang::Lang),
    > = Default::default();
    let mut cursor = tree_sitter::QueryCursor::new();
    let mut it = cursor.matches(q, tree.root_node(), src.as_bytes());
    while let Some(m) = it.next() {
        for c in m.captures() {
            let name = names[c.index as usize];
            let mut r = c.node.byte_range();
            if let Some(child) = name.strip_prefix("inject.") {
                let child = match child {
                    "lang" => continue,
                    "content" => m
                        .captures()
                        .iter()
                        .find(|c| names[c.index as usize] == "inject.lang")
                        .and_then(|c| crate::core::lang::Lang::by_token(&src[c.node.byte_range()])),
                    n => Some(crate::core::lang::Lang::by_name(n)),
                };
                if let Some(l) = child.filter(|_| depth < 3 && has(&src[r.clone()])) {
                    let e = inject
                        .entry(r)
                        .or_insert((m.pattern_index, c.node.range(), l));
                    if m.pattern_index < e.0 {
                        *e = (m.pattern_index, c.node.range(), l);
                    }
                }
                continue;
            }
            if name.starts_with('_') {
                continue; // predicate helper, e.g. @_m in (#eq? @_m "require")
            }
            if name == "classes" {
                // `class="a b"`: each token is a name, looked up like an identifier
                let text = &src[r.clone()];
                for tok in text.split_ascii_whitespace().filter(|t| has(t)) {
                    let start = r.start + (tok.as_ptr() as usize - text.as_ptr() as usize);
                    insert(best, start..start + tok.len(), Cap::Name, m.pattern_index);
                }
                continue;
            }
            if name == "name.value" {
                // `--from=stage`: only the part after `=` is the name
                r.start += src[r.clone()].find('=').map_or(0, |i| i + 1);
            }
            if has(&src[r.clone()]) {
                insert(best, r, cap_of(name), m.pattern_index);
            }
        }
    }
    for (_, region, l) in inject.into_values() {
        if collect(
            parser,
            l,
            src,
            Some(region),
            words,
            best,
            skipped,
            depth + 1,
        )
        .is_err()
        {
            skipped.push((region.start_byte, l.spec().name));
        }
    }
    Ok(())
}
