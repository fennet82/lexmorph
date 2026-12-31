//! Turning query captures into occurrences, including embedded (injected) regions.
use crate::language::Language;
use crate::{Capture, Problem};
use config::Kind;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;
use streaming_iterator::StreamingIterator;

/// What a query capture name tells the collector to do; parsed once per query.
#[derive(Clone, Copy, Debug)]
#[expect(
    variant_size_differences,
    reason = "the largest variant is one pointer, and roles live in one small Vec per query"
)]
pub enum Role {
    /// Record the captured range, cut as the [`Cut`] says, as this capture.
    Record(Capture, Cut),
    /// `@inject.<language>`: parse the region as that language.
    Inject(Language),
    /// `@inject.content`: parse the region as the language `@inject.lang` names.
    InjectContent,
    /// `@inject.lang`: names the language of `@inject.content`.
    InjectLanguage,
    /// `@external`: a name bound by a library import; members reached through it are left.
    External,
    /// `@external.name`, `@import.module`, `@import.bound`: see [`Origin`].
    Imported(Origin),
    /// `@module`: a module this file declares.
    Module,
    /// `@external.from`: the module such a name is imported from.
    ExternalFrom,
    /// `@_helper`: used only by predicates.
    Helper,
}

/// When an imported name must be left alone, as its definition is not renamed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Origin {
    /// `@external.name`: a library's own name for an aliased import, if it is from a library.
    Library,
    /// `@import.module`: a name that may be a module of the project.
    Module,
    /// `@import.bound`: the same, and the rest of the file uses it by this name.
    Bound,
}

/// A name in an import that holds a dictionary word; whether to leave it takes the whole project.
#[derive(Clone, Debug)]
pub struct Imported {
    /// Byte range of the name.
    pub range: Range<usize>,
    /// The module it is imported from.
    pub module: String,
    /// The inline Rust modules around the import.
    pub inside: PathBuf,
    /// When to leave it alone.
    pub origin: Origin,
}

/// Which part of a captured range is the occurrence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cut {
    /// All of it; imports and includes lose their quotes.
    Whole,
    /// `@name.value`: the part after `=` (`--from=stage`).
    Value,
    /// A `.trim` suffix: without leading sigils (`@ivar`, `:symbol`).
    Trim,
    /// `@classes`: each whitespace-separated selector name (`class="a b"`, `href="#a"`).
    Classes,
    /// `@names`: each identifier in an expression (`{count + 1}`, `@click="add"`).
    Names,
    /// `@import.crate`: a Rust `use`, unless it reaches this project's own code.
    Crate,
    /// `@names.format`: each inline argument of a format string (`{count}`, `{count:?}`).
    Format,
    /// `@include.link`: where a Markdown link goes; its `#anchor` is text.
    Link,
    /// `@include.links`: each link in Markdown text; URLs and addresses are skipped.
    Links,
}

/// Parses a query capture name; `None` for a name lexmorph does not know (a query bug).
#[must_use]
pub fn role(name: &str) -> Option<Role> {
    if name.starts_with('_') {
        return Some(Role::Helper);
    }
    if let Some(child) = name.strip_prefix("inject.") {
        return match child {
            "content" => Some(Role::InjectContent),
            "lang" => Some(Role::InjectLanguage),
            language => Language::by_name(language).map(Role::Inject),
        };
    }
    let (base, cut) = name
        .strip_suffix(".trim")
        .map_or((name, Cut::Whole), |base| (base, Cut::Trim));
    let (capture, cut) = match base.split_once('.') {
        Some(("def", kind)) => (Capture::Def(Kind::parse(kind)?), cut),
        Some(("text", kind)) => (Capture::Text(Kind::parse(kind)?), cut),
        _ => match base {
            "name" => (Capture::Name, cut),
            "name.value" => (Capture::Name, Cut::Value),
            "names" => (Capture::Name, Cut::Names),
            "names.format" => (Capture::Name, Cut::Format),
            "classes" => (Capture::Class, Cut::Classes),
            "import.crate" => (Capture::Import, Cut::Crate),
            "import" => (Capture::Import, cut),
            "include" => (Capture::Include, cut),
            "include.link" => (Capture::Include, Cut::Link),
            "include.links" => (Capture::Include, Cut::Links),
            "skip" => (Capture::Skip, cut),
            "external.name" => return Some(Role::Imported(Origin::Library)),
            "module" => return Some(Role::Module),
            "import.module" => return Some(Role::Imported(Origin::Module)),
            "import.bound" => return Some(Role::Imported(Origin::Bound)),
            "external" => return Some(Role::External),
            "external.from" => return Some(Role::ExternalFrom),
            _ => return None,
        },
    };
    Some(Role::Record(capture, cut))
}

/// Leading characters `.trim` captures drop.
const SIGILS: &[char] = &['@', ':', '$', '&', '*'];

/// Which capture wins when two cover the same text: higher wins.
#[must_use]
pub const fn priority(capture: Capture) -> u8 {
    match capture {
        Capture::Skip => 4,
        Capture::Def(_) => 3,
        Capture::Import | Capture::Module | Capture::Include => 2,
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
    /// The config: which language an embedded region names, and how deep regions nest.
    pub config: &'a config::Config,
    /// The project's own Rust crates, as code names them.
    pub crates: &'a crate::modules::Crates,
    /// The winning capture for each range so far.
    pub best: Best,
    /// Embedded regions skipped for syntax errors: (offset, language name).
    pub skipped: Vec<(usize, &'static str)>,
    /// Names bound by non-relative imports, recorded whether or not they hold a word: name → module.
    pub externals: std::collections::BTreeMap<String, String>,
    /// Names in imports that may have to be left alone.
    pub imported: Vec<Imported>,
    /// Rust modules `mod` items declare, as paths from the file.
    pub modules: Vec<PathBuf>,
}

impl std::fmt::Debug for Collector<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collector")
            .field("best", &self.best.len())
            .finish_non_exhaustive()
    }
}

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

    /// Whether the Rust path at `range` starts at a crate of the project or a module of this file.
    fn is_own_crate(&self, range: Range<usize>) -> bool {
        let path = self.source.get(range).unwrap_or_default();
        let path = path.trim_prefix("::");
        let root = path.split([':', ' ']).next().unwrap_or_default();
        // ponytail: modules are found by text; `use` paths rooted in a glob import stay imports
        matches!(root, "crate" | "self" | "super")
            || self.crates.contains_key(root)
            || self.source.split("mod ").skip(1).any(|rest| {
                rest.strip_prefix(root)
                    .is_some_and(|rest| rest.starts_with([';', ' ', '{']))
            })
    }

    /// Records the part of `range` that `cut` selects as `capture`, if it holds a word.
    fn record(&mut self, range: Range<usize>, capture: Capture, cut: Cut, pattern: usize) {
        if !self.has_word(range.clone()) || cut == Cut::Crate && self.is_own_crate(range.clone()) {
            return;
        }
        let tokens = match cut {
            Cut::Classes => class_tokens(self.source, range),
            Cut::Names => identifier_tokens(self.source, range),
            Cut::Format => format_arguments(self.source, range),
            Cut::Link | Cut::Links => {
                let links = if cut == Cut::Link {
                    crate::links::destination(self.source, range)
                } else {
                    crate::links::find(self.source, range)
                };
                for (link, link_capture) in links {
                    self.record_token(link, link_capture, pattern);
                }
                return;
            }
            Cut::Whole | Cut::Value | Cut::Trim | Cut::Crate => {
                let token = cut_range(self.source, range, capture, cut);
                return self.record_token(token, capture, pattern);
            }
        };
        for token in tokens {
            self.record_token(token, capture, pattern);
        }
    }

    /// Records `token` as `capture` if it holds a dictionary word.
    fn record_token(&mut self, token: Range<usize>, capture: Capture, pattern: usize) {
        if self.has_word(token.clone()) {
            self.insert(token, capture, pattern);
        }
    }

    /// Handles one capture of a match; returns the language to parse its range as, if any.
    fn visit(
        &mut self,
        matched: &tree_sitter::QueryMatch<'_, '_>,
        roles: &[Option<Role>],
        node_capture: &tree_sitter::QueryCapture<'_>,
    ) -> Option<Language> {
        let range = node_capture.node.byte_range();
        match roles.get(node_capture.index as usize).copied().flatten()? {
            Role::Helper | Role::InjectLanguage | Role::ExternalFrom => None,
            Role::Record(_, Cut::Format) if !is_format_string(self.source, node_capture.node) => {
                None
            }
            Role::Record(capture, cut) => {
                self.record(range, capture, cut, matched.pattern_index);
                None
            }
            Role::External => {
                let name = self.source.get(range)?;
                self.externals.insert(
                    name.to_owned(),
                    import_source(self.source, matched, roles).unwrap_or_default(),
                );
                None
            }
            Role::Imported(origin) => {
                if self.has_word(range.clone()) {
                    let node = node_capture.node;
                    self.imported.push(Imported {
                        range,
                        // a Rust `use` has its path around the name instead
                        module: import_source(self.source, matched, roles)
                            .unwrap_or_else(|| use_path(self.source, node)),
                        inside: inline_modules(self.source, node),
                        origin,
                    });
                }
                None
            }
            Role::Module => {
                if self.has_word(range) {
                    self.modules
                        .push(inline_modules(self.source, node_capture.node));
                }
                None
            }
            Role::Inject(child_language) => Some(child_language),
            Role::InjectContent => sibling(self.source, matched, roles, |role| {
                matches!(role, Role::InjectLanguage)
            })
            .and_then(|token| Language::by_token(&self.config.languages, token)),
        }
    }

    /// Queues the captured region for parsing as `child`, if there is one and it holds a word.
    fn propose(
        &self,
        inject: &mut Injections,
        child: Option<Language>,
        pattern: usize,
        node_capture: &tree_sitter::QueryCapture<'_>,
    ) {
        let range = node_capture.node.byte_range();
        let Some(child_language) = child.filter(|_| self.has_word(range.clone())) else {
            return;
        };
        let candidate = (pattern, node_capture.node.range(), child_language);
        let entry = inject.entry(range).or_insert(candidate);
        if candidate.0 < entry.0 {
            *entry = candidate;
        }
    }

    /// Parses `region` of the source (all of it for `None`) as `language`.
    fn parse(
        &mut self,
        language: Language,
        region: Option<tree_sitter::Range>,
    ) -> Result<tree_sitter::Tree, Problem> {
        let grammar = |error: &dyn std::fmt::Display| Problem::Grammar(error.to_string());
        self.parser
            .set_language(&language.grammar())
            .map_err(|error| grammar(&error))?;
        self.parser
            .set_included_ranges(region.as_slice())
            .map_err(|error| grammar(&error))?;
        self.parser
            .parse(self.source, None)
            .filter(|parsed| !parsed.root_node().has_error())
            .ok_or(Problem::ParseError)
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
        let query = language
            .query()
            .map_err(|error| Problem::Grammar(error.to_owned()))?;
        let tree = self.parse(language, region)?;
        let roles: Vec<Option<Role>> = query
            .capture_names()
            .iter()
            .map(|name| role(name))
            .collect();
        let mut inject = Injections::default();
        let mut cursor = tree_sitter::QueryCursor::new();
        let mut matches = cursor.matches(query, tree.root_node(), self.source.as_bytes());
        while let Some(matched) = matches.next() {
            for node_capture in matched.captures() {
                let child = self
                    .visit(matched, &roles, node_capture)
                    .filter(|_| depth < self.config.max_injection_depth);
                self.propose(&mut inject, child, matched.pattern_index, node_capture);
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

/// How many arguments come before the format string of the Rust macro `name`, if it takes one.
fn format_position(name: &str) -> Option<usize> {
    match name {
        "print" | "println" | "eprint" | "eprintln" | "format" | "format_args" | "panic"
        | "todo" | "unimplemented" | "unreachable" | "trace" | "debug" | "info" | "warn"
        | "error" | "anyhow" | "bail" => Some(0),
        "write" | "writeln" | "assert" | "debug_assert" | "ensure" => Some(1),
        "assert_eq" | "assert_ne" | "debug_assert_eq" | "debug_assert_ne" => Some(2),
        _ => None,
    }
}

/// Whether the Rust string `content` is where its macro takes the format string.
fn is_format_string(source: &str, content: tree_sitter::Node<'_>) -> bool {
    let place = || {
        let literal = content.parent()?;
        let arguments = literal.parent()?;
        let name = arguments.parent()?.child_by_field_name("macro")?;
        let position = format_position(source.get(name.byte_range())?.rsplit("::").next()?)?;
        // `info!(target: "x", "{bla}")`
        let inside = source.get(arguments.start_byte() + 1..)?;
        let target = usize::from(inside.starts_with("target:"));
        let commas = arguments
            .children(&mut arguments.walk())
            .take_while(|child| child.start_byte() < literal.start_byte())
            .filter(|child| child.kind() == ",")
            .count();
        Some(commas == position + target)
    };
    place().unwrap_or_default()
}

/// The names inline format arguments use: `bla` in `{bla}`, `{bla:?}` and `{x:bla$}`.
fn format_arguments(source: &str, range: Range<usize>) -> Vec<Range<usize>> {
    identifier_tokens(source, range.clone())
        .into_iter()
        .map(|name| {
            let is_width = source
                .get(name.clone())
                .is_some_and(|text| text.ends_with('$'));
            name.start..name.end - usize::from(is_width)
        })
        .filter(|name| {
            let before = source.get(range.start..name.start).unwrap_or_default();
            let after = source.get(name.end..range.end).unwrap_or_default();
            // `{{` is an escaped brace, so an odd run of them opens an argument
            let braces = before.len() - before.trim_end_matches('{').len();
            let in_spec = before
                .rsplit(['{', '}'])
                .next()
                .is_some_and(|spec| spec.contains(':'));
            braces % 2 == 1 && after.starts_with(['}', ':']) || in_spec && after.starts_with('$')
        })
        .collect()
}

/// Embedded regions to parse: content range → (pattern index, region, language).
type Injections = HashMap<Range<usize>, (usize, tree_sitter::Range, Language)>;

/// The part of a captured `range` that `cut` keeps as the occurrence.
fn cut_range(source: &str, range: Range<usize>, capture: Capture, cut: Cut) -> Range<usize> {
    let text = source.get(range.clone()).unwrap_or_default();
    match cut {
        Cut::Value => range.start + text.find('=').map_or(0, |index| index + 1)..range.end,
        Cut::Trim => range.start + text.len() - text.trim_start_matches(SIGILS).len()..range.end,
        Cut::Whole if matches!(capture, Capture::Import | Capture::Include) => unquote(text)
            .map_or_else(
                || range.clone(),
                |quoted| range.start + 1..range.start + 1 + quoted.len(),
            ),
        Cut::Whole
        | Cut::Classes
        | Cut::Names
        | Cut::Format
        | Cut::Crate
        | Cut::Link
        | Cut::Links => range,
    }
}

/// The nodes around `node`, innermost first.
fn ancestors(node: tree_sitter::Node<'_>) -> impl Iterator<Item = tree_sitter::Node<'_>> {
    std::iter::successors(node.parent(), tree_sitter::Node::parent)
}

/// The path before `name` in its Rust `use`: `a::b` for `x` in `use a::{b::x}`.
fn use_path(source: &str, name: tree_sitter::Node<'_>) -> String {
    let mut segments: Vec<&str> = ancestors(name)
        .take_while(|node| node.kind() != "use_declaration")
        .filter(|node| matches!(node.kind(), "scoped_identifier" | "scoped_use_list"))
        .filter_map(|node| source.get(node.child_by_field_name("path")?.byte_range()))
        .collect();
    segments.reverse();
    segments.join("::")
}

/// The inline Rust modules around `node` as a path; one that is a `mod` item's name included.
fn inline_modules(source: &str, node: tree_sitter::Node<'_>) -> PathBuf {
    let mut names: Vec<&str> = ancestors(node)
        .filter(|ancestor| ancestor.kind() == "mod_item")
        .filter_map(|module| source.get(module.child_by_field_name("name")?.byte_range()))
        .collect();
    names.reverse();
    names.into_iter().collect()
}

/// The module `matched`, an import, names in `@external.from`.
fn import_source(
    source: &str,
    matched: &tree_sitter::QueryMatch<'_, '_>,
    roles: &[Option<Role>],
) -> Option<String> {
    sibling(source, matched, roles, |role| {
        matches!(role, Role::ExternalFrom)
    })
    .map(str::to_owned)
}

/// The text of the capture in `matched` whose role is `wanted`, if there is one.
fn sibling<'a>(
    source: &'a str,
    matched: &tree_sitter::QueryMatch<'_, '_>,
    roles: &[Option<Role>],
    wanted: fn(Role) -> bool,
) -> Option<&'a str> {
    matched
        .captures()
        .iter()
        .find(|other| {
            roles
                .get(other.index as usize)
                .copied()
                .flatten()
                .is_some_and(wanted)
        })
        .and_then(|other| source.get(other.node.byte_range()))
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
