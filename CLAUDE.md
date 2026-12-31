# lexmorph: Rust guidelines

lexmorph is a Rust CLI (Rust 1.100, `edition = "2024"`, pinned in `rust-toolchain.toml`) that
renames a word across a codebase with tree-sitter. These are the standing rules for all code in
this repository: new features, fixes and reviews alike.

Two references are **mandatory**:

1. **Microsoft Pragmatic Rust Guidelines** (<https://microsoft.github.io/rust-guidelines/>).
   Follow every `M-*` guideline that applies; §10 lists how each one applies here. Cite ids
   (`M-CANONICAL-DOCS`) in reviews.
2. **The `rust-skills` skill** (`.agents/skills/rust-skills/SKILL.md`): pick the categories for the
   task from its table, read the matching rules, cite rule ids (`own-slice-over-vec`) in reviews.

Where they disagree, this file decides; where this file is silent, Microsoft wins over rust-skills.

---

## 1. Layout

```text
Cargo.toml                 virtual workspace: shared package metadata, dependency versions,
                           the lint policy (§9) and build profiles
clippy.toml                lets tests unwrap/expect/index/panic; no single-letter names
rustfmt.toml               pins the 2024 style for editors and direct rustfmt runs
rust-toolchain.toml        pinned toolchain
.github/workflows/ci.yml   fmt, clippy, test, cargo audit on every push and PR
.github/workflows/release.yml   manual, given a tag: sets the version, commits it to main,
                                builds 6 targets, publishes the GitHub release
crates/                    one crate per responsibility; each lib root is named after its crate
  words/                   words.rs: word segmentation and case-preserving rendering (no parsing)
  config/                  config.rs: lexmorph.toml model and Kind, parsed and validated once
    src/layer.rs           one config file as written; reading and merging `extends`
    starter.toml           what `lexmorph init` writes
    default.toml           every default a config may override: excludes, languages, limits
    src/languages.rs       which language a file is in, from [languages.<name>]
  grammars/                grammars.rs + build.rs: vendored C grammars; the ONLY crate with unsafe
  scan/                    files → occurrences
    src/scan.rs            File, Project, Occurrence, Capture, Problem; scan::project
    src/language.rs        LANGS table (name, grammar, query); Language wraps &'static Spec
    src/walk.rs capture.rs walking the tree; query captures and embedded regions
    src/links.rs           links in Markdown text
    src/modules.rs         which imported names are Python or Rust modules
    queries/*.scm          one tree-sitter query per language (§8)
  plan/                    occurrences → changes
    src/plan.rs            Plan, Edit, plan::build; tests.rs beside it
    src/decide.rs          one occurrence → Decision (Rename / Leave / Warn)
    src/paths.rs           file and folder renames, relative imports; paths/tests.rs
    src/collisions.rs coverage.rs finding.rs apply.rs
    src/testkit.rs         #[cfg(test)] helpers: plan_with, plan_for, out, codes
    benches/pipeline.rs    criterion benchmark of scan + plan (M-HOTPATH)
  lexmorph/                the CLI
    src/main.rs            thin: parse Cli, build Output, call run, map ExitCode
    src/lexmorph.rs        pub fn run(cli, &mut Output) -> Result<Status, Error>
    src/cli.rs             clap derive types only (their `///` docs are the --help text)
    src/error.rs           Error (thiserror) + Status; exit codes 0 / 1 / 2
    src/commands.rs        one module per subcommand under commands/; thin, delegates to plan
    src/io.rs              Output, color detection; io/report.rs renders reports
    tests/                 public-API tests: CLI (assert_cmd), in-process, fixtures
plugin/                    Claude Code plugin with the config-writing skill
```

- **Crates are siblings under `crates/`** (M-CRATES-FLAT-FOLDER), every crate is a workspace
  member and inherits `version`, `edition`, `license`, ... and its dependency versions from the
  root (M-CARGO-WORKSPACE, M-CRATES-IN-WORKSPACE). Add a dependency to
  `[workspace.dependencies]`, then `name.workspace = true` in the crate.
- **Crates by responsibility, Zed style.** Plain names (`scan`, not `lexmorph-scan`); the lib
  root is named after the crate (`[lib] path = "src/scan.rs"`). Dependencies point one way:
  `words` ← `config` ← `scan` ← `plan` ← `lexmorph`. A new crate needs a real boundary, not a
  file that grew: prefer adding to an existing file over creating many small ones.
- **No `mod.rs`** (`mod_module_files`): a module with children is `foo.rs` + `foo/`. Tests that
  push a file over 350 lines move to `foo/tests.rs` (or `tests.rs` beside a crate root).
- **`main.rs` is the only place that produces an exit code.** Never call `std::process::exit()`.
- **Never edit the version by hand.** The release workflow's tag is its only source: it writes it
  into `Cargo.toml`, `Cargo.lock` and `plugin/.claude-plugin/plugin.json` and commits that to `main`.
- New subcommand: a `Command` variant in `cli.rs`, a module in `commands/`, logic in `plan`.
- **Defaults are data, not code.** A value a user could reasonably want different (an exclude, a
  file extension, a limit, a default for a config key) goes in `crates/config/default.toml`, which
  every `lexmorph.toml` builds on. A new config key is a `Layer` field (`layer.rs`), its line in
  `Layer::over`, and a resolved field in `Config`. Code keeps only facts about the code (capture priority, sigils).
- New language: a `LANGS` row in `crates/scan/src/language.rs` (bump the array length), its
  `[languages.<name>]` table in `crates/config/default.toml`, a query in
  `crates/scan/queries/`, and a fixture under `crates/lexmorph/tests/fixtures/` with a round-trip test.

---

## 2. Comments and documentation

**Rustdoc on every item**, public and private, including fields and enum variants (enforced by
`missing_docs` and `clippy::missing_docs_in_private_items`):

- The first sentence is a one-line summary of **15 words or fewer** (M-FIRST-DOC-SENTENCE,
  enforced by `too_long_first_doc_paragraph`). Say what the item *is* or *does*, not how.
- Add the canonical sections when they apply (M-CANONICAL-DOCS): `# Errors` on every function
  returning `Result` (list each failure, link the variants), `# Panics`, `# Safety`, `# Examples`.
  Explain parameters in prose; never write parameter tables.
- Every module starts with a `//!` line saying what it holds (M-MODULE-DOCS).
- Docs describe the code as it is, never its history or the design debate
  (M-NO-META-DESIGN-DOCUMENTATION).
- On clap types, `///` doubles as `--help` text: write it for the user.

**Inline comments (`//`) are the exception**, kept only when the code cannot say it:

- Only *why*: an invariant, a non-obvious consequence, an external constraint. Never restate
  what the next line does.
- **At most 2–3 lines.** Longer means the code needs a better name, a helper, or a doc comment.
- Magic values get a named constant with a doc comment saying why that value (M-DOCUMENTED-MAGIC).
- `// SAFETY:` on every `unsafe` block; `reason = "..."` on every lint override.
- A deliberate shortcut with a known ceiling is marked `// ponytail: <ceiling>, <upgrade path>`.
- Delete comments that stop being true or necessary when you change the code around them.

---

## 3. Ownership, borrowing, types

- Borrow in parameters, own in structs: `&str`, `&[T]`, `&Path`, never `&String`, `&Vec<T>`,
  `&PathBuf`. Use OS-facing types for OS things: `Path`/`PathBuf` for paths (M-STRONG-TYPES).
- No lifetime parameters on structs unless the borrow is tight and cloning matters
  (`Collector<'a>`, `Output<'a>`). Never elide them in paths (`Output<'_>`).
- `Cow<'_, str>` when a value is only sometimes rewritten. `Box` for recursion, large values, trait
  objects. No `Rc`/`RefCell`; `Arc`/`Mutex` only across threads, never held across `.await`.
- Fixed sets of values are enums, not strings or booleans; parse strings once at the boundary.
  Match our own enums exhaustively (`wildcard_enum_match_arm`).
- Every type implements `Debug` (M-PUBLIC-DEBUG); types users read implement `Display`
  (M-PUBLIC-DISPLAY): `Error`, `Code`, `Kind`, `Severity`.
- Names: at most two short words, never repeating the module (`language::Spec`, `scan::File`,
  not `LanguageSpec`, `FileScan`) (M-SHORT-NAMES); no `Manager`/`Service`/`Factory` (M-WEASEL-WORDS).
- **Full words for every name, Zed style**: `project`, `scan`, `occurrence`, `index`, never `p`,
  `s`, `o`, `i`, `cfg`, `msg`. `min_ident_chars` rejects single letters, `i` and `n` included; the
  rest is review. A serialized field keeps its JSON key with `#[serde(rename = "col")]`.
- Associated functions only construct (`Config::parse`, `Language::from_path`); other logic is a free
  function or a method (M-REGULAR-FN).
- Use modern std: `let ... else`, `matches!`, `is_some_and`, `map_or_else`, `str::trim_prefix`,
  `std::mem::DropGuard` for cleanup on early return, `!` for functions that never return.

---

## 4. Safety

- **No `unsafe` outside `crates/grammars`** (M-UNSAFE): its FFI declarations are the
  only reason. Every other crate root has `#![forbid(unsafe_code)]`; the workspace denies `unsafe_code`; the
  grammars crate opts out once with `#![expect(unsafe_code, reason)]`, uses `unsafe extern "C"`,
  and documents every block with `// SAFETY:`.
- No unsound abstractions (M-UNSOUND); `unsafe fn` only where misuse is undefined behavior
  (M-UNSAFE-IMPLIES-UB).

---

## 5. Errors and panics

- `thiserror` for the command-level `Error`; plain enums for outcomes that are not failures
  (`Problem`, `Code`). `anyhow` at the config boundary with context
  (`.with_context(|| format!("files.{glob:?}"))`) (M-APP-ERROR). Never flatten a source error
  into a string; keep the chain. Messages are lowercase, no trailing period.
- **No panics in production code** (M-PANIC-IS-STOP): no `unwrap`, `expect`, `panic!`,
  `unreachable!`, `todo!`, slice or string indexing. Use `.get()`, `let-else`, `?`. A detected
  lexmorph bug becomes `Code::Internal` with a "please report" message, never a crash. Tests may
  unwrap, expect and index.
- Never discard an error silently (`map_err_ignore`, `let_underscore_must_use`): propagate it, or
  match the expected kinds and comment why.
- Exit codes: `0` clean, `1` findings or runtime errors, `2` invalid config or usage.

---

## 6. Output

- Data (reports, diffs, JSON) goes to stdout; diagnostics and `verify` command output go to
  stderr, so `lexmorph lint --format json | jq` always works.
- Write through the injected `io::Output`; renderers take `&mut dyn Write` and return
  `io::Result` (M-IMPL-IO). Never `println!`/`eprintln!` (denied).
- Every data-producing command supports `--format json`. Color only on a terminal without
  `NO_COLOR` or `TERM=dumb`. Environment overrides: `LEXMORPH_CONFIG`, `LEXMORPH_FORMAT`.

---

## 7. Tests and benchmarks

Write the failing test first. Three layers stay green:

1. **Unit tests** in `#[cfg(test)] mod tests` next to the code, for private logic. Planning tests
   use `testkit::plan_with(files, rules)` and assert on `out(..)` and `codes(..)`.
2. **Public-API tests** in `tests/` (M-INTEGRATION-TESTS): `in_process.rs` calls `lexmorph::run`
   with `Vec<u8>` writers; `cli_integration.rs` runs the binary (`assert_cmd`): exit codes,
   stream separation, env vars, and `fixture_round_trip(name, warnings)`, which runs
   `run --write`, compares with `expected/`, reverses to `input/`, then lints.
3. **Benchmarks**: `cargo bench --bench pipeline` (scan + plan of 400 files). Run it before and
   after any change to the hot path; keep an optimization only if it measurably helps
   (M-HOTPATH).

Test behavior, never restate constants (M-TAUTOLOGICAL-TESTS). Every bug fix and new capture
pattern adds a test that failed first.

---

## 8. Tree-sitter queries

| Capture | Meaning |
|---|---|
| `@def.<kind>` | a definition of a name of that kind |
| `@name` | a use of a name, renamed when its definition is |
| `@name.value` | same, for `--flag=name` (only the part after `=`) |
| `@names` | an expression; every identifier inside is a `@name` |
| `@names.format` | a format string; every inline argument (`{name}`, `{name:?}`) is a `@name`, if the macro and position are known |
| `@classes` | class/id tokens; resolve only against `selector` definitions |
| `@text.<kind>` | comment or string text, renamed when that kind is enabled |
| `@import` | a module import: flagged, never renamed |
| `@import.crate` | a Rust `use`; an `@import` unless it reaches the project's own crates or modules |
| `@include` | a relative file reference: rewritten when the file is renamed |
| `@module` | a Rust module the file declares, so that a `use` of it is known to be one |
| `@include.link` | a Markdown link destination: an `@include` whose `#anchor` is text |
| `@include.links` | Markdown text; every link in it is an `@include.link`, addresses are `@skip`ped |
| `@skip` | suppresses every other capture of the same range (dependency names) |
| `@external` | a name bound by a library import; a `@name` reached through it (`np.x`) is left with a warning. TS, JS and Python so far |
| `@external.name` | a library's own name for an aliased import (`X` in `X as Y`): only this one is left |
| `@external.from` | the module an imported name comes from; one inside the project is not external |
| `@import.module` | an imported name that may be a module: an `@import` when the project has that file |
| `@import.bound` | same, and so are its uses in the file |
| `.trim` suffix | strips leading sigils (`@ivar`, `:symbol`) |
| `@inject.<lang>`, `@inject.content` + `@inject.lang` | parse the region as another language |
| `@_x` | predicate helper; ignored |

Overlaps: Skip > Def > Import/Include > Name/Class > Text; between equals the earlier pattern wins.
Text around a name inside it (`"bla {bla}"`) stays text, in pieces.

---

## 9. Lints and the verification gate

The lint policy lives in `[workspace.lints]` and is as strict as it goes (M-STATIC-VERIFICATION):
every clippy group (`pedantic`, `nursery`, `cargo` included), the Microsoft lint list, the
applicable `restriction` lints and strict rustc lints, **all at `deny`**. Plain `cargo build` and
`cargo clippy` fail on any violation.

- Override one item with `#[expect(lint, reason = "...")]` (M-LINT-OVERRIDE-EXPECT). `#[allow]`
  only where `expect` cannot work (a lint that fires in some test binaries and not others), and
  still with a reason.
- Never weaken the workspace policy to pass the gate. The only workspace-level `allow`s are lints
  that contradict another kept lint or a guideline, each with a comment.
- `cargo::unused_dependencies` is denied: remove a crate as soon as nothing uses it.
- **Keep functions small and flat.** `cognitive_complexity` (threshold 7) and `excessive_nesting`
  (4) are denied, thresholds in `clippy.toml`. Split a function that trips them into named
  helpers; turn a run of assertions into a table of cases. Never raise a threshold to pass.

Run before every commit; all must pass:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features
cargo test --all-targets --all-features
cargo audit                     # CI runs it; install with `cargo install --locked cargo-audit`
```

Never hardcode `target/` paths in scripts or CI; use
`cargo build --message-format=json-render-diagnostics` to find artifacts.

---

## 10. Microsoft guidelines: how each applies here

Followed as written: every universal, docs, correctness, project and AI guideline, plus
M-IMPL-IO, M-IMPL-ASREF, M-STRONG-TYPES, M-NO-GLOB-REEXPORTS, M-NO-PRELUDE, M-AVOID-STATICS
(the `LANGS` table and its query cache are constant data), M-INTEGRATION-TESTS, M-HOTPATH,
M-INITIAL-CAPACITY, M-OOBE (only `cargo` and a C compiler are needed).

Decided for this project, with the reason:

| Guideline | Ruling |
|---|---|
| M-ERRORS-CANONICAL-STRUCTS | The library exists only for the binary and its tests (`publish = false`), so M-APP-ERROR applies: one `Error` enum, `anyhow` inside the config boundary. |
| M-MIMALLOC-APPS | Measured: 3000-file run, median 2266 ms (system) vs 2283 ms (mimalloc). No gain, and it adds a C build to the static musl targets. Re-measure if allocation shows up in a profile. |
| M-FAST-HASHER | Measured with `benches/pipeline.rs`: no difference beyond noise; the maps are small. Std `HashMap` stays. |
| M-UNSAFE (Miri) | The only `unsafe` is FFI into C grammars, which Miri cannot execute; it is limited to one crate and documented. |
| M-SMALLER-CRATES | Followed: six crates split along the pipeline (`words`, `config`, `grammars`, `scan`, `plan`, `lexmorph`), so a lower crate cannot reach into a higher one and they compile in parallel. |
| M-MOCKABLE-SYSCALLS, M-TEST-UTIL | No library consumers to mock for; tests use real temp directories. |
| M-STATIC-VERIFICATION: `tests_outside_test_module` | Not enabled: contradicts M-INTEGRATION-TESTS. |
| M-STATIC-VERIFICATION: `redundant_pub_crate` | Allowed: contradicts rustc's `unreachable_pub`, which is kept. |
| cargo-hack, cargo-udeps | No feature flags to combine; `cargo::unused_dependencies` replaces udeps. |
| Async, macro, FFI-crate, service guidelines | Not applicable: no async, no exported macros, no services. |
