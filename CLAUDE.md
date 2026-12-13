# Rust 1.100 CLI Architecture & Refactoring Guidelines

You are working on an existing Rust CLI application targeting **Rust 1.100+** (`edition = "2024"`). Your goal is to refactor, extend, and maintain this codebase so that it is idiomatic, modular, memory-efficient, and strictly compliant with modern Rust best practices.

---

## 1. Project & Folder Structure
Separate CLI argument parsing, terminal I/O, and core domain logic so the application is testable without spawning subprocesses for every test case.

```text
├── Cargo.toml
├── rust-toolchain.toml          # Pin channel = "1.100.1" (or "1.100")
├── src/
│   ├── main.rs                  # Thin entrypoint (< 60 lines): parse CLI, init logging, call lib::run(), map errors to ExitCode
│   ├── lib.rs                   # Top-level orchestration (`pub fn run(cli: Cli, io: &mut AppIo) -> anyhow::Result<()>`)
│   ├── cli.rs                   # `clap` derive structs, subcommands, value parsers, and shell completion hooks
│   ├── config.rs                # Layered configuration (defaults -> config file -> env vars -> CLI flags)
│   ├── error.rs                 # Domain error types (`thiserror`) and exit code mapping
│   ├── commands/                # One module per subcommand; thin handlers delegating to `core/`
│   │   ├── mod.rs
│   │   └── <subcommand>.rs
│   ├── core/                    # Pure business logic; zero direct `println!`, `std::process::exit`, or `clap` dependencies
│   │   ├── mod.rs
│   │   └── ...
│   └── io/                      # Abstractions for stdout/stderr, progress indicators, TTY detection, and filesystem ops
│       └── mod.rs
└── tests/
    ├── cli_integration.rs       # End-to-end binary tests using `assert_cmd` and `predicates`
    └── fixtures/                # Test input files and golden/snapshot outputs
```

### Structural Rules
- **Keep files focused (< 350 lines):** Split large modules by domain responsibility before they become monolithic.
- **Keep `main.rs` minimal:** `main.rs` must only parse arguments, wire up dependencies/I/O streams, invoke `lib::run()`, print user-facing errors to `stderr`, and return `std::process::ExitCode`.
- **Never call `std::process::exit()` inside library or command modules:** Propagate errors up to `main.rs` so `Drop` implementations and cleanup guards run cleanly.

---

## 2. Ownership, Borrowing & Pointer Usage
Design data flow around clear ownership before introducing smart pointers or lifetimes.

- **Borrow in function parameters; own in structs (by default):**
  - Accept `&str` instead of `&String`, `&[T]` instead of `&Vec<T>`, and `&Path` instead of `&PathBuf`.
  - Use `impl AsRef<Path>` or `impl Into<String>` at public API boundaries where ergonomic flexibility helps callers.
- **Avoid premature lifetimes and `Rc`/`Arc`:**
  - Do not add lifetime annotations (`<'a>`) to structs unless profiling proves cloning is a bottleneck and the borrow scope is strictly bounded.
  - Use `Cow<'a, str>` when conditionally modifying or normalizing strings (e.g., path or flag normalization) to avoid allocating on the fast path.
- **Smart Pointer & Interior Mutability Discipline:**
  - `Box<T>`: Use for recursive types, large stack-allocated structs (> 1 KB), or trait objects (`Box<dyn Trait>`).
  - `Rc<T>` / `RefCell<T>`: Avoid in CLI code unless building single-threaded graph/tree structures; prefer passing `&mut State` explicitly.
  - `Arc<T>` / `Mutex<T>` / `RwLock<T>`: Only use when sharing state across threads or async tasks (`tokio`/`rayon`). Keep lock critical sections tiny and **never hold a `std::sync::MutexGuard` across an `.await` point**.
- **Zero `unsafe` policy:**
  - Do not write `unsafe` code (`#![forbid(unsafe_code)]`). If low-level OS interaction is required, use vetted crates (`nix`, `windows-sys`, `rustix`).
  - Never use raw pointers (`*const T`, `*mut T`) or `std::mem::conjure_zst`.

---

## 3. Rust 1.100 & Edition 2024 Idioms
Leverage modern standard library APIs stabilized in Rust 1.100 instead of verbose workarounds:

- **Never Type (`!`):** Use `!` as the return type for functions guaranteed not to return (e.g., fatal event loops or divergent subcommand dispatchers) and as the error type (`Result<T, !>`) for infallible trait implementations (`FromStr`, `TryFrom`).
- **Scoped Cleanup (`std::mem::DropGuard`):** When managing temporary files, terminal raw modes, or transactional state that must roll back on early `?` returns, wrap cleanup logic in `std::mem::DropGuard` and call `.dismiss()` upon success.
- **Allocation Reuse (`Box::take`, `Box::map`, `Arc::map`):** When transforming heap-allocated values in place, prefer `Box::map` / `Box::take` to reuse existing heap allocations rather than reallocating.
- **Infallible Prefix/Suffix Trimming:** Prefer `str::trim_prefix`, `str::trim_suffix`, `[T]::trim_prefix`, and `Path::trim_prefix` over `strip_prefix(...).unwrap_or(s)` when chaining string/path cleanup.
- **Explicit Boolean Flipping:** Use `flag.toggle()` instead of `flag = !flag` for state switches.
- **Cargo Hygiene (1.100+):**
  - Enable `unused_dependencies` lints (`cargo check` / `Cargo.toml`) and remove dead crates.
  - Ensure CI/scripts never hardcode internal `target/` paths; use `cargo build --message-format=json-render-diagnostics` if artifact discovery is needed.

---

## 4. Error Handling & Exit Codes
- **Library vs. Binary Errors:**
  - Use `thiserror` for structured, matchable domain errors inside `src/core/` and `src/error.rs`.
  - Use `anyhow` (or `color-eyre`) at the application/command boundary (`src/commands/`, `src/lib.rs`) to attach actionable context with `.with_context(|| format!("failed to read config at {}", path.display()))`.
- **Zero Panics in Production Paths:**
  - **Forbidden outside tests:** `.unwrap()`, `.expect()`, `panic!()`, `todo!()`, `unimplemented!()`, and unchecked slice indexing (`slice[i]`).
  - Use `.get(i)`, pattern matching, `let-else` (`let Some(x) = opt else { return Err(...); };`), and `?` propagation everywhere.
- **Semantic Exit Codes:** Map distinct error categories to standard exit codes (e.g., `0` success, `1` runtime/domain error, `2` invalid CLI usage/configuration) via `std::process::ExitCode`.

---

## 5. CLI UX & I/O Best Practices
- **Stream Separation:**
  - Write primary data output (JSON, tables, file paths, generated text) strictly to `stdout`.
  - Write logs, warnings, spinners, progress bars, and error diagnostics strictly to `stderr` so piping (`mycli list --json | jq`) never breaks.
- **Machine-Readable Output:** Support `--json` (or `--format <human|json>`) on data-producing commands using `serde` and `serde_json`.
- **TTY & Environment Awareness:**
  - Respect `NO_COLOR`, `TERM=dumb`, and non-TTY stdout (`std::io::IsTerminal`) by automatically disabling ANSI colors and interactive prompts when piped.
  - Inject `impl std::io::Write` (or a lightweight `Output` struct holding `stdout` and `stderr` writers) into command handlers so tests can capture output in memory (`Vec<u8>`).

---

## 6. Type-Driven Design
- **Make invalid states unrepresentable:** Replace boolean flags and raw strings with `enum` state machines and validated newtypes (e.g., `struct ProjectName(String)` validated via `TryFrom<String>`).
- **Prefer iterators over manual index loops:** Chain `.iter()`, `.filter_map()`, `.collect()`, and `.try_fold()` instead of mutating intermediate `Vec`s with `for i in 0..len`.
- **Implement standard traits:** Derive or implement `Debug`, `Clone`, `PartialEq`, `Eq`, `Default`, `Display`, `From`, and `TryFrom` where semantically appropriate.

---

## 7. Testing Strategy
Every refactor or feature must maintain a fast, deterministic test suite across three layers:

1. **Unit Tests (`#[cfg(test)] mod tests` inside each module):**
   - Test pure domain logic, edge cases, parser error messages, and state transitions.
   - `.unwrap()` and `.expect()` are permitted **only** inside `#[cfg(test)]`.
2. **Command-Level Tests (in-process via `lib::run`):**
   - Pass `tempfile::TempDir` paths and `Vec<u8>` buffers for `stdout`/`stderr` into `lib::run()` to verify command behavior rapidly without process-spawning overhead.
3. **CLI Integration Tests (`tests/cli_integration.rs`):**
   - Use `assert_cmd` and `predicates` to verify compiled binary exit codes, `--help` output, `stderr` vs. `stdout` separation, and environment variable overrides.
   - Use `insta` snapshot tests only for complex, deterministic CLI output (such as `--help` formatting or structured reports).

---

## 8. Mandatory Verification Gate
Before concluding any task, you MUST run and pass all of the following commands with zero warnings or errors:

```bash
cargo fmt --all --check
cargo clippy --all-targets --all-features -- -D warnings \
  -W clippy::unwrap_used \
  -W clippy::expect_used \
  -W clippy::indexing_slicing \
  -W clippy::todo \
  -W clippy::dbg_macro \
  -W clippy::print_stdout
cargo test --all-targets --all-features
```
*(Note: Allow `clippy::print_stdout` strictly in `src/io/` or your designated output writer module so domain logic cannot accidentally pollute `stdout`.)*

## Refactoring Workflow for This Existing Codebase
1. **Audit first:** Inspect the existing `Cargo.toml` and module tree. Identify monolithic files, `.unwrap()` hotspots, direct `println!` calls inside business logic, and unused dependencies.
2. **Establish the safety net:** Add integration tests covering existing CLI behavior before moving code across modules.
3. **Incremental extraction:** Extract pure logic into `src/core/`, isolate `clap` definitions in `src/cli.rs`, unify errors in `src/error.rs`, and slim down `src/main.rs` step-by-step while keeping `cargo test` green after every change.
