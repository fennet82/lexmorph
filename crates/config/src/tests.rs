//! Config tests: parsing, validation, and merging extended files.

use super::*;

const EXAMPLE: &str = r#"
keep = ["helloWorld"]
[[words]]
from = "bla"
to = "hello"
[files."**/*.{ts,js}"]
kinds = ["function", "type", "file"]
verify = "npx tsc --noEmit"
[files."helm/**/*.yml"]
kinds = ["field", "string"]
match = "substring"
[files."**/*"]
kinds = ["comment"]
"#;

#[test]
fn parses_in_order_first_match_wins() {
    let config = Config::parse(EXAMPLE).unwrap();
    assert_eq!(config.rule_for(Path::new("src/a.ts")), Some(0));
    assert_eq!(config.rule_for(Path::new("helm/x.yml")), Some(1));
    assert_eq!(config.rule_for(Path::new("README.md")), Some(2));
    assert_eq!(config.rules[0].mode, Mode::Segment);
    assert_eq!(config.rules[1].mode, Mode::Substring);
    assert!(config.keep.contains("helloWorld"));
}
#[test]
fn parses_exclude() {
    let error = format!(
        "{:#}",
        Config::parse("exclude = [\"a/[\"]\n[[words]]\nfrom = \"a\"\nto = \"b\"").unwrap_err()
    );
    assert!(error.contains("a/["), "{error}");
}
#[test]
fn globs_may_be_written_as_paths() {
    for written in ["src/bla", "src/bla/", "/src/bla", "./src/bla/"] {
        let config = Config::parse(&format!(
                "exclude = [\"{written}\"]\n[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"./src/*.ts\"]\nkinds = []"
            ))
            .unwrap();
        assert!(config.exclude.is_match("src/bla"), "{written}");
        assert_eq!(config.rule_for(Path::new("src/a.ts")), Some(0));
    }
}
#[test]
fn a_bad_rule_glob_is_named() {
    let text = "[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"a/[\"]\nkinds = []";
    let error = format!("{:#}", Config::parse(text).unwrap_err());
    assert!(error.contains("files.\"a/[\""), "{error}");
}
#[test]
fn reversed_swaps_pairs() {
    let config = Config::parse(EXAMPLE).unwrap().reversed();
    assert_eq!(config.pairs, vec![Pair::new("hello", "bla")]);
}
#[test]
fn rejects_bad_configs() {
    let bad = |text: &str| format!("{:#}", Config::parse(text).unwrap_err());
    assert!(bad("[[words]]\nfrom = \"bla!\"\nto = \"x\"").contains("alphanumeric"));
    assert!(
        bad("[[words]]\nfrom = \"a\"\nto = \"b\"\n[files.\"*\"]\nkinds = [\"klass\"]")
            .contains("klass")
    );
    assert!(bad("").contains("words"));
}
#[test]
fn fan_out_and_merge_are_errors_whatever_the_setting() {
    for allow in [false, true] {
        let fan_out = graph(&[("bla", "hello"), ("Bla", "cat")], allow).unwrap_err();
        assert!(fan_out.contains("\"bla\" is renamed twice"), "{fan_out}");
        let merge = graph(&[("bla", "cat"), ("hello", "cat")], allow).unwrap_err();
        let expected = "\"bla\" and \"hello\" both rename to \"cat\"";
        assert!(merge.contains(expected), "{merge}");
    }
}

#[test]
fn chains_need_allow_chains() {
    let chain = [("bla", "hello"), ("hello", "cat")];
    let refused = graph(&chain, false).unwrap_err();
    assert!(refused.contains("bla → hello → cat"), "{refused}");
    assert!(refused.contains("allow_chains"), "{refused}");
    assert_eq!(graph(&chain, true).unwrap().chains, ["bla → hello → cat"]);
    assert_eq!(
        graph(&[("bla", "hello")], false).unwrap().chains,
        Vec::<String>::new()
    );
}

#[test]
fn a_swap_is_a_chain_both_ways() {
    let swap = graph(&[("bla", "hello"), ("hello", "bla")], true).unwrap();
    assert_eq!(swap.chains, ["bla → hello → bla", "hello → bla → hello"]);
    assert_eq!(swap.reversed().chains, swap.chains);
}

/// Parses a dictionary of `words` with `allow_chains = allow`; errors as their full chain.
fn graph(words: &[(&str, &str)], allow: bool) -> Result<Config, String> {
    let entries: String = words
        .iter()
        .flat_map(|(from, to)| ["[[words]]\nfrom = \"", from, "\"\nto = \"", to, "\"\n"])
        .collect();
    Config::parse(&format!("allow_chains = {allow}\n{entries}"))
        .map_err(|error| format!("{error:#}"))
}

/// Writes `files` (`lexmorph.toml` among them) to a folder and loads the config there.
fn load(files: &[(&str, &str)]) -> (tempfile::TempDir, Result<Config, String>) {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        let path = dir.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    let config = Config::load(&dir.path().join("lexmorph.toml"));
    (dir, config.map_err(|error| format!("{error:#}")))
}

/// Each rule as its glob, kinds and `verify`.
fn rules_of(config: &Config) -> Vec<(&str, String, Option<&str>)> {
    config
        .rules
        .iter()
        .map(|rule| {
            let kinds: Vec<&str> = rule.kinds.iter().map(|kind| kind.as_str()).collect();
            (rule.glob.as_str(), kinds.join(" "), rule.verify.as_deref())
        })
        .collect()
}

const WORDS: &str = "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n";

#[test]
fn a_dictionary_and_rules_can_live_in_separate_files() {
    let (_dir, config) = load(&[
        (
            "lexmorph.toml",
            "extends = [\"shared/words.toml\", \"shared/rules.toml\"]\nkeep = [\"own\"]\n",
        ),
        ("shared/words.toml", &format!("keep = [\"base\"]\n{WORDS}")),
        (
            "shared/rules.toml",
            "[files.\"*.ts\"]\nkinds = [\"type\"]\n",
        ),
    ]);
    let config = config.unwrap();
    assert_eq!(config.pairs, [Pair::new("bla", "hello")]);
    assert_eq!(rules_of(&config), [("*.ts", "type".to_owned(), None)]);
    assert!(config.keep.contains("own") && config.keep.contains("base"));
    assert_eq!(config.sources.len(), 3);
}

#[test]
fn a_nearer_file_wins_and_its_new_globs_come_first() {
    let (_dir, config) = load(&[
        (
            "lexmorph.toml",
            "extends = [\"a.toml\", \"b.toml\"]\nmatch = \"substring\"\n[[words]]\nfrom = \"Bla\"\nto = \"mine\"\n[files.\"own.ts\"]\nkinds = []\n[files.\"*.ts\"]\nverify = \"tsc\"\n",
        ),
        (
            "a.toml",
            &format!(
                "max_injection_depth = 1\n{WORDS}[files.\"test.ts\"]\nkinds = [\"type\"]\n[files.\"*.ts\"]\nkinds = [\"field\"]\n"
            ),
        ),
        (
            "b.toml",
            "max_injection_depth = 2\n[files.\"b.ts\"]\nkinds = [\"label\"]\n",
        ),
    ]);
    let config = config.unwrap();
    assert_eq!(config.pairs, [Pair::new("bla", "mine")]);
    assert_eq!(config.max_injection_depth, 2);
    let expected = [
        ("own.ts", String::new(), None),
        ("b.ts", "label".to_owned(), None),
        ("test.ts", "type".to_owned(), None),
        ("*.ts", "field".to_owned(), Some("tsc")),
    ];
    assert_eq!(rules_of(&config), expected);
    assert!(config.rules.iter().all(|rule| rule.mode == Mode::Substring));
    assert_eq!(config.rules[3].sources.len(), 2);
}

#[test]
fn a_new_glob_stays_where_it_is_written() {
    let (_dir, config) = load(&[
        (
            "lexmorph.toml",
            "extends = [\"a.toml\"]\n[files.\"first\"]\nkinds = []\n[files.\"src/a/**\"]\nkinds = []\n[files.\"src/**\"]\nkinds = [\"type\"]\n",
        ),
        (
            "a.toml",
            &format!(
                "{WORDS}[files.\"test\"]\nkinds = []\n[files.\"src/a/**\"]\nkinds = [\"type\"]\n[files.\"**\"]\nkinds = []\n"
            ),
        ),
    ]);
    let config = config.unwrap();
    let globs: Vec<&str> = config.rules.iter().map(|rule| rule.glob.as_str()).collect();
    assert_eq!(globs, ["first", "test", "src/a/**", "src/**", "**"]);
}

#[test]
fn a_file_extended_twice_counts_once() {
    let base = format!("{WORDS}[files.\"*.ts\"]\nkinds = [\"type\"]\n");
    let (_dir, config) = load(&[
        ("lexmorph.toml", "extends = [\"b.toml\", \"c.toml\"]\n"),
        (
            "b.toml",
            "extends = [\"base.toml\"]\n[files.\"*.ts\"]\nkinds = [\"field\"]\n",
        ),
        ("c.toml", "extends = [\"./base.toml\"]\n"),
        ("base.toml", &base),
    ]);
    // c must not bring back what b overrode
    assert_eq!(
        rules_of(&config.unwrap()),
        [("*.ts", "field".to_owned(), None)]
    );
}

#[test]
fn extends_errors_name_the_files() {
    let cases = [
        ("missing.toml", "", "missing.toml"),
        ("https://example.com/a.toml", "", "only local files"),
        ("folder", "", "is a folder"),
        ("a.toml", "extends = [\"lexmorph.toml\"]", "extends cycle"),
        ("a.toml", "kinds = 1", "a.toml"),
        ("a.toml", "keep = []", "lexmorph.toml: `words`"),
        (
            "a.toml",
            "[[words]]\nfrom = \"x\"\nto = \"X\"",
            "\"x\" is renamed to itself",
        ),
        (
            "a.toml",
            "[[words]]\nfrom = \"x\"\nto = \"y\"\n[files.\"*.ts\"]\n",
            "a.toml: files.\"*.ts\": missing `kinds`",
        ),
        ("a.toml", "[files.\"*.ts\"]\nkinds = [\"klass\"]", "line 2"),
        (
            "a.toml",
            "[[words]]\nfrom = \"x\"\nto = \"y\"\n[[words]]\nfrom = \"z\"\nto = \"y\"",
            "both rename to \"y\"",
        ),
    ];
    for (target, text, expected) in cases {
        let main = format!("extends = [\"{target}\"]\n");
        let files = [
            ("lexmorph.toml", main.as_str()),
            ("a.toml", text),
            ("folder/x.toml", ""),
        ];
        let error = load(&files).1.unwrap_err();
        assert!(error.contains(expected), "{expected}: {error}");
    }
}

#[test]
fn a_rule_must_say_what_it_renames() {
    let error = Config::parse(&format!("{WORDS}[files.\"*.ts\"]\n")).unwrap_err();
    let error = format!("{error:#}");
    assert!(error.contains("files.\"*.ts\": missing `kinds`"), "{error}");
    Config::parse(&format!("{WORDS}[files.\"*.ts\"]\nkinds = []\n")).unwrap();
}
