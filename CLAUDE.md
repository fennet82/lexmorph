# lexmorph: Rust guidelines

lexmorph is a Rust CLI (Rust 1.100, `edition = "2024"`, pinned in `rust-toolchain.toml`) that
renames a word across a codebase with tree-sitter. These are the standing rules for all code in
this repository: new features, fixes and reviews alike. For anything not covered here, follow
the `rust-skills` skill (`.agents/skills/rust-skills/SKILL.md`): pick the categories for the task
from its table, read the matching rules, and cite rule ids (e.g. `own-slice-over-vec`) in reviews.

---

## 1. Layout

```text
Cargo.toml            workspace: lexmorph + grammars; lint policy and release profile live here
clippy.toml           lets tests unwrap/expect/index/panic
rust-toolchain.toml   pinned toolchain
grammars/             lexmorph-grammars: vendored C grammars + build.rs; the ONLY crate with unsafe
queries/*.scm         one tree-sitter query per language (capture conventions in §8)
src/
  main.rs             thin: parse Cli, build Output from locked stdout/stderr, call run, map ExitCode
  lib.rs              pub fn run(cli, &mut Output) -> Result<Status, Error>
  cli.rs              clap derive types only
  config.rs           lexmorph.toml model, parsed and validated once (anyhow, with context)
  error.rs            Error (thiserror) + Status; exit codes: 0 clean, 1 problems/IO, 2 config
  commands/           one module per subcommand; thin, delegates to core/
  core/               pure logic: no clap, no printing, no process::exit
    lang.rs           LANGS table; Lang wraps &'static LangSpec
    walk.rs scan.rs capture.rs   files → parsed occurrences (Cap, Occ, Problem)
    decide.rs         one occurrence → Decision (Rename / Leave / Warn)
    plan.rs           scans → Plan (edits, renames, findings)
    finding.rs        Finding, Severity, Code
    collisions.rs paths.rs apply.rs words.rs
    testkit.rs        #[cfg(test)] helpers: plan_with, plan_for, out, codes
  io/                 Output, color detection, report rendering (the only place output is formatted)
tests/
  common/mod.rs       fixture helpers shared by integration tests
  cli_integration.rs  assert_cmd: exit codes, stream separation, env vars, fixture round trips
  edge_cases.rs       the edge fixture
  fixtures/<name>/{input,expected}/   each with its own lexmorph.toml
```

- **Files stay under 350 lines.** Split by responsibility before a file gets there.
- **`main.rs` stays minimal** and is the only place an exit code is produced. Never call
  `std::process::exit()` elsewhere: errors propagate so `Drop` runs.
- New subcommand: a `Cmd` variant in `cli.rs`, a module in `commands/`, logic in `core/`.
- New language: a `LANGS` row in `core/lang.rs` (bump the array length), a query in `queries/`,
  and a fixture under `tests/fixtures/` with a round-trip test.

---

## 2. Ownership and borrowing

- Borrow in parameters, own in structs: `&str`, `&[T]`, `&Path`, never `&String`, `&Vec<T>`,
  `&PathBuf`. Use `impl AsRef<Path>` / `impl Into<String>` only where callers benefit.
- No lifetime parameters on structs unless profiling shows cloning matters and the borrow scope is
  tight (`Collector<'a>`, which borrows the source being parsed, is that case).
- `Cow<'_, str>` when a value is only sometimes rewritten.
- `Box` for recursion, large values or trait objects. No `Rc`/`RefCell`: pass `&mut` state.
  `Arc`/`Mutex` only across threads (scanning uses rayon); keep critical sections tiny and never
  hold a `std::sync::MutexGuard` across `.await`.
- **No `unsafe` outside `grammars/`.** `src/lib.rs` has `#![forbid(unsafe_code)]`; the workspace
  denies `unsafe_code`. The grammars crate opts out with one `#![expect(unsafe_code, reason)]`,
  uses `unsafe extern "C"`, and puts a `// SAFETY:` comment on every `unsafe` block. No raw
  pointers anywhere else.

---

## 3. Modern Rust idioms

Use what the standard library already gives:

- `!` for functions that never return, and as the error type of infallible conversions.
- `std::mem::DropGuard` for cleanup that must run on early `?` returns (temp files, terminal
  state); `.dismiss()` it on success.
- `Box::map` / `Box::take` / `Arc::map` to transform heap values in place.
- `str::trim_prefix` / `trim_suffix` (and the slice/`Path` versions) instead of
  `strip_prefix(..).unwrap_or(s)`.
- `flag.toggle()` over `flag = !flag`.
- Iterators over index loops: `.iter()`, `.filter_map()`, `.windows()`, `.try_fold()`, collected
  once at the end.
- `let ... else` for early returns; `matches!` for boolean pattern tests; match our own enums
  exhaustively (no `_` arm that would hide a new variant).

---

## 4. Errors

- `thiserror` for typed errors (`Error` in `error.rs`); plain enums for domain outcomes that are
  not failures (`Problem` for files that could not be scanned, `Code` for findings).
- `anyhow` at the config and command boundary, always with context:
  `.with_context(|| format!("files.{glob:?}"))`. Never flatten a source error into a string
  (`anyhow!("{e}")`); keep the chain.
- Messages are lowercase with no trailing period.
- **No panics in production code:** no `unwrap`, `expect`, `panic!`, `todo!`, `unimplemented!`,
  or `slice[i]`. Use `.get()`, `let-else`, `?` and checked arithmetic. Tests may use all of them
  (`clippy.toml`).
- Never drop an error silently. Propagate it, or match the expected kinds and comment why
  (`ErrorKind::DirectoryNotEmpty` when removing folders).
- Exit codes: `0` clean, `1` findings or runtime errors, `2` invalid config or usage.
- Every public fallible function documents its failures in an `# Errors` section.

---

## 5. Output

- Data (reports, diffs, JSON) goes to stdout. Diagnostics go to stderr, and so does the output of
  `verify` commands, so `lexmorph lint --format json | jq` always works.
- Write through the injected `io::Output` (`&mut dyn Write`), never `println!`. Renderers take a
  writer and return `io::Result`; they do not build strings to print later.
- Every data-producing command supports `--format json` via serde.
- Color only when stdout is a terminal and neither `NO_COLOR` nor `TERM=dumb` is set
  (`io::color_enabled`).
- Environment overrides: `LEXMORPH_CONFIG`, `LEXMORPH_FORMAT`.

---

## 6. Types

- Fixed sets of values are enums (`Kind`, `Cap`, `Code`, `Problem`, `Severity`, `Decision`), not
  strings or booleans. Parse strings once, at the boundary.
- Validate on construction (`Config::parse` rejects bad words, kinds and globs) so later code
  can trust its inputs.
- Derive `Debug`, `Clone`, `PartialEq`, `Eq` and `Default` where they make sense; implement
  `Display` for anything shown to users.

---

## 7. Tests

Write the failing test first. Every change keeps three layers green:

1. **Unit tests** in `#[cfg(test)] mod tests` next to the code. Planning tests build a project in
   a temp dir with `testkit::plan_with(files, rules)` and assert on `out(..)` and `codes(..)`.
2. **In-process command tests** through `lib::run` with `Vec<u8>` writers (see `src/lib.rs`).
3. **Integration tests** with `assert_cmd` and `predicates`: exit codes, stdout/stderr
   separation, env vars, and fixture round trips. `fixture_round_trip(name, warnings)` runs
   `run --write`, compares against `expected/`, reverses back to `input/`, then lints.

Every bug fix and every new capture pattern adds a fixture line or a unit test that failed
first.

---

## 8. Tree-sitter queries

Capture names say what the text is:

| Capture | Meaning |
|---|---|
| `@def.<kind>` | a definition of a name of that kind |
| `@name` | a use of a name, renamed when its definition is |
| `@name.value` | same, for `--flag=name` (only the part after `=`) |
| `@names` | an expression; every identifier inside is a `@name` |
| `@classes` | class/id tokens; resolve only against `selector` definitions |
| `@text.<kind>` | comment or string text, renamed when that kind is enabled |
| `@import` | a module import: flagged, never renamed |
| `@include` | a relative file reference: rewritten when the file is renamed |
| `@skip` | suppresses every other capture of the same range (dependency names) |
| `.trim` suffix | strips leading sigils (`@ivar`, `:symbol`) |
| `@inject.<lang>`, `@inject.content` + `@inject.lang` | parse the region as another language |
| `@_x` | predicate helper; ignored |

When captures overlap, the higher priority wins: Skip > Def > Import/Include > Name/Class > Text.
Between equals, the earlier pattern wins.

---

## 9. Verification gate

Run before every commit. All three must pass with zero warnings:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings \
  -W clippy::unwrap_used -W clippy::expect_used -W clippy::indexing_slicing \
  -W clippy::todo -W clippy::dbg_macro -W clippy::print_stdout
cargo test --all-targets --all-features
```

The same lints are set in `[workspace.lints]`, so plain `cargo clippy` and editors enforce them
too. `cargo::unused_dependencies` is denied: remove a crate as soon as nothing uses it. Never
hardcode `target/` paths in scripts or CI; use `cargo build --message-format=json-render-diagnostics`
for artifact discovery.
