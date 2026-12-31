# lexmorph

**Rename a word everywhere in a codebase, and only where you mean it.**

![lexmorph renaming bla to hello in a small TypeScript project](demo/demo.gif)

Tell lexmorph that `bla` is now called `hello`, and it changes `getBlaById` to `getHelloById`,
`BLA_LIMIT` to `HELLO_LIMIT`, the folder `src/bla/` to `src/hello/`, and every
`import "./bla/bla"` that points at it. It shows you the whole change first, and writes nothing
until you say so.

- [Why lexmorph](#why-lexmorph)
- [Install](#install): [with internet](#with-internet-access), [air-gapped](#air-gapped-machines), [from source](#from-source)
- [Your first rename](#your-first-rename)
- [Commands](#commands)
- [Configuration](#configuration)
- [Reading the report](#reading-the-report)
- [Languages](#languages)
- [Keep the old word out in CI](#keep-the-old-word-out-in-ci)
- [Let Claude Code write the config](#let-claude-code-write-the-config)
- [Development](#development)

## Why lexmorph

Renaming a concept across a real project is tedious and risky. A product gets renamed, a
domain term turns out to be wrong, or a team agrees `customer` should have been `account`.
Now that one word is hiding in hundreds of files:

- in every casing: `account`, `Account`, `ACCOUNT`, `accountId`, `account_id`, `account-card`
- in file and folder names, and in the imports that point at them
- in names that only *look* related: `accountsLib.accountCount` belongs to a library you don't
  control, and `tabla` merely contains `bla`

Find-and-replace can't tell these apart. An IDE rename handles one symbol in one language at a
time. lexmorph sits in between. It parses every file with [tree-sitter](https://tree-sitter.github.io/),
so it knows whether `bla` is a function, a type, a field, a string or a comment, and you decide
which of those get renamed.

What you get:

- **Case is kept.** `bla`, `Bla` and `BLA` become `hello`, `Hello` and `HELLO`. `bla_count`
  becomes `hello_count`, and multi-word terms work too: `user id` → `account key` turns `userId`
  into `accountKey`.
- **Files, folders and imports move together.** `src/bla/bla.ts` → `src/hello/hello.ts`, and
  `import "./bla/bla"` follows.
- **Libraries are left alone.** A name your project never defines, or a member of a library
  import, is reported instead of renamed.
- **Nothing is overwritten by surprise.** If `hello` already exists, or a new file path is
  taken, lexmorph refuses and tells you where.
- **A dry run comes first.** `lexmorph run` shows a diff. `lexmorph run --write` applies it.
- **It can prove nothing broke.** Give a rule a `verify` command, such as `cargo check` or
  `npx tsc --noEmit`, and it runs after the write.
- **It can be undone.** `--reverse` uses the dictionary backwards. Every week, CI renames real
  open-source projects, builds and tests them, renames them back, and checks they match the
  original byte for byte.

It covers 38 languages and formats, from TypeScript, Rust and Python to Vue, SQL, YAML,
Dockerfiles and Markdown.

## Install

lexmorph is one self-contained binary. It needs no runtime and makes no network calls.

### With internet access

Download the archive for your platform from the
[Releases](https://github.com/fennet82/lexmorph/releases) page:

| Platform | Archive |
|---|---|
| Linux x86_64 / arm64 (static, any distribution) | `lexmorph-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz` / `…-aarch64-unknown-linux-musl.tar.gz` |
| macOS Intel / Apple silicon | `…-x86_64-apple-darwin.tar.gz` / `…-aarch64-apple-darwin.tar.gz` |
| Windows x86_64 / arm64 | `…-x86_64-pc-windows-msvc.tar.gz` / `…-aarch64-pc-windows-msvc.tar.gz` |

Unpack it and put the binary on your `PATH`:

```sh
tar -xzf lexmorph-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz
sudo mv lexmorph /usr/local/bin/
lexmorph --version
```

With the GitHub CLI: `gh release download --repo fennet82/lexmorph --pattern '*x86_64-unknown-linux-musl*'`.

Or build it with Cargo (Rust 1.100+ and a C compiler):

```sh
cargo install --git https://github.com/fennet82/lexmorph lexmorph
```

### Air-gapped machines

Nothing extra is needed on the offline side. The Linux builds are statically linked, so they run
on any distribution, and lexmorph never reaches the network.

1. On a connected machine, download the archive for the *target* machine's platform (see the
   table above) and `SHA256SUMS` from the same release (from v3.0.0 on), and check it:

   ```sh
   sha256sum -c --ignore-missing SHA256SUMS
   ```

2. Move both files across with whatever your site allows: removable media, a transfer
   gateway, an internal artifact store.

3. On the air-gapped machine, check the archive again, then install it:

   ```sh
   sha256sum -c --ignore-missing SHA256SUMS
   tar -xzf lexmorph-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz
   sudo mv lexmorph /usr/local/bin/      # or ~/.local/bin, no root needed
   ```

If your site requires building from source, vendor the dependencies on the connected side.
The offline machine then needs only a C compiler and the Rust toolchain from
`rust-toolchain.toml`, with its `rustfmt` and `clippy` components: without them rustup tries to
download them. To build without the two, set `RUSTUP_TOOLCHAIN` to the installed toolchain's name.

```sh
# connected machine
git clone https://github.com/fennet82/lexmorph && cd lexmorph
mkdir -p .cargo && cargo vendor --locked > .cargo/config.toml
cd .. && tar -czf lexmorph-src.tar.gz lexmorph

# air-gapped machine
tar -xzf lexmorph-src.tar.gz && cd lexmorph
cargo build --release --offline --locked -p lexmorph
# the binary is at target/release/lexmorph
```

### From source

```sh
git clone https://github.com/fennet82/lexmorph && cd lexmorph
cargo build --release -p lexmorph
```

The tree-sitter grammars are C code compiled at build time, so a C compiler (`cc`, `clang` or
MSVC) must be installed. Nothing else is required.

## Your first rename

The demo above uses the project in [`demo/project`](demo/project). Here it is step by step.

**1. The code.** The word `bla` appears as a folder, a file, an interface, a field, a function,
a constant and a comment. It also appears in a library import that isn't ours:

```ts
// src/bla/bla.ts
import { blaHelper } from "bla-lib";

// bla: looks up one record
export interface BlaOptions {
  blaCount: number;
}

export function getBlaById(id: number): BlaOptions {
  return { blaCount: blaHelper(id) };
}
```

```ts
// src/main.ts
import { getBlaById } from "./bla/bla";

const BLA_LIMIT = 10;
console.log(getBlaById(BLA_LIMIT).blaCount);
```

**2. The config.** `lexmorph init --from bla --to hello` writes a starter `lexmorph.toml` with
rules for the kinds of files the project has. Or write one yourself, at the project root. It sets the word, which files
to look at, and what may change in them:

```toml
[[words]]
from = "bla"
to = "hello"

[files."src/**/*.ts"]
kinds = ["function", "type", "variable", "field", "comment", "file", "folder"]
```

**3. Preview.** `lexmorph run` changes nothing. It prints the diff, the file moves, and
everything it decided *not* to touch:

```diff
$ lexmorph run
--- a/src/bla/bla.ts
+++ b/src/hello/hello.ts
@@ -1,10 +1,10 @@
 import { blaHelper } from "bla-lib";

-// bla: looks up one record
-export interface BlaOptions {
-  blaCount: number;
+// hello: looks up one record
+export interface HelloOptions {
+  helloCount: number;
 }

-export function getBlaById(id: number): BlaOptions {
-  return { blaCount: blaHelper(id) };
+export function getHelloById(id: number): HelloOptions {
+  return { helloCount: blaHelper(id) };
 }
--- a/src/main.ts
+++ b/src/main.ts
@@ -1,4 +1,4 @@
-import { getBlaById } from "./bla/bla";
+import { getHelloById } from "./hello/hello";

-const BLA_LIMIT = 10;
-console.log(getBlaById(BLA_LIMIT).blaCount);
+const HELLO_LIMIT = 10;
+console.log(getHelloById(HELLO_LIMIT).helloCount);
```

```text
src/bla/bla.ts
  1:10  warning  "blaHelper" comes from a library import; not renamed    external
  1:28  warning  import "bla-lib" contains "bla"; imports are not renamed  import
  9:22  warning  "blaHelper" comes from a library import; not renamed    external

renames:
  src/bla → src/hello
  src/bla/bla.ts → src/hello/hello.ts

⚠ 3 problems (0 errors, 3 warnings), 2 files checked
dry run: 12 edits in 2 files, 2 renames; apply with --write
```

The warnings show judgement, not failure. `blaHelper` and `bla-lib` belong to a library, so
renaming them would break the build.

**4. Apply.** `lexmorph run --write` writes the change, all of it or nothing: if a file can't be
written or moved, or you saved one while lexmorph was running, every step already done is undone
and the error names the file. Afterwards the tree is:

```text
src/main.ts
src/hello/hello.ts
```

**5. Undo**, if you change your mind: `lexmorph run --write --reverse`.

## Commands

| Command | What it does | Exit code |
|---|---|---|
| `lexmorph init --from bla --to hello` | Writes a starter `lexmorph.toml`. Never replaces one. | `2` if there is one already |
| `lexmorph run [PATH]` | Plans the rename and prints the diff, file moves and findings. Writes nothing. | `1` if there are errors |
| `lexmorph run --write` | Applies the plan, then runs each rule's `verify` command. Refuses to write while there are errors. | `1` on errors or a failed `verify` |
| `lexmorph lint [PATH]` | Lists every place that still uses the old word, each as an error. Run it in CI after a rename. | `1` if any are found |
| `lexmorph lint --fix` | Renames what `lint` found. Refuses if a new name is already defined or used in the same file. | `1` on errors |
| `lexmorph config` | Prints the config with the defaults and every extended file merged in, and where each rule comes from. | `0` |
| `lexmorph config <FILE>` | Says what applies to one file: its language, the rule that wins, the rules it hides, and why it is skipped if it is. | `0` |
| `lexmorph languages` | Lists the supported languages, the files they match, the kinds they produce and the languages they embed. | `0` |

`PATH` defaults to the current directory.

- `run` and `lint` read `PATH/lexmorph.toml`. Use `-c/--config <file>` to point elsewhere.
- `--reverse` uses the dictionary backwards (`to` → `from`).
- `--format json` prints JSON instead of the text report (also for `config` and `languages`).
- The environment variables `LEXMORPH_CONFIG` and `LEXMORPH_FORMAT` set the same options.
- Exit code `2` means the config or the command line is invalid, or `PATH` is not a folder; the reason goes to stderr.
- Reports go to stdout and `verify` output to stderr, so `lexmorph run --format json | jq`
  always gets clean JSON.

The JSON report (`checks` are the commands `--write` runs, `verify` how they went):

```json
{
  "findings": [{ "path": "src/a.ts", "line": 1, "col": 14, "severity": "error", "code": "collision", "message": "…" }],
  "written": true,
  "checks": [{ "cmd": "npx tsc --noEmit", "sources": ["lexmorph.toml"] }],
  "verify": [{ "cmd": "npx tsc --noEmit", "ok": true }],
  "edits": { "src/a.ts": [{ "range": { "start": 6, "end": 9 }, "old": "bla", "new": "hello", "kind": "function" }] },
  "files": { "src/bla/bla.ts": "src/hello/hello.ts" },
  "folders": { "src/bla": "src/hello" }
}
```

## Configuration

A fuller `lexmorph.toml`. Top-level keys come before the first `[[words]]` or `[files…]`
table, as TOML requires:

```toml
# Tokens that contain the word but must never change.
keep = ["BlaLegacyClient", "Retry-After"]

# More paths to skip, as globs from the project root.
exclude = ["**/migrations/**", "**/generated/**"]

# The dictionary. As many pairs as you like.
[[words]]
from = "bla"
to = "hello"

[[words]]
from = "user id"          # two words: matches userId, user_id, USER_ID, user-id
to = "account key"

# Rules: which files, and what may change in them. The FIRST matching glob wins,
# so put the specific ones first. Files no rule matches are never read.
[files."helm/**/*.{yaml,yml}"]
kinds = ["field"]

[files."**/*.{ts,tsx,js,jsx}"]
kinds = ["function", "type", "variable", "parameter", "field", "comment", "file", "folder"]
verify = "npx tsc --noEmit"     # runs after --write; failing it fails the command

[files."**/*.{css,scss,less}"]
kinds = ["selector", "variable", "file"]
```

| Key | Meaning |
|---|---|
| `extends` | Config files to build on, see [Sharing and splitting configs](#sharing-and-splitting-configs). |
| `words` | Required, here or in a file it extends. `from` and `to` are ASCII letters and digits; a space separates the words of a multi-word term. When two terms match the same place, the longer one wins, whatever their order. Each `from` may appear once, and no two `from` words may share a `to`: `--reverse` could not undo either. |
| `keep` | Exact tokens that are never renamed. This is also how you accept a collision on purpose. |
| `exclude` | Extra globs to skip, from the project root: `migrations/` skips only the top-level folder, `**/migrations` skips every one. `.gitignore` is respected too, even outside git. |
| `allow_chains` | Lets a word be both renamed and a rename target: a chain (`bla` → `hello`, `hello` → `cat`) or a swap (`bla` ↔ `hello`). Each word is renamed once, in one pass, and each chain is reported as a warning. Off by default, which rejects the config. |
| `match` | `segment` (the default) renames whole parts of an identifier: `getBlaById` yes, `tabla` no (reported as `possible`). `substring` renames inside words too. Set it at the top for every rule, or inside one rule. |
| `files."<glob>"` | A rule. `kinds`, required, says what may be renamed in these files (see below); `kinds = []` leaves them alone. |
| `verify` | A shell command run from the project root after `--write`. It runs with your permissions, so read it before running `--write` on a config someone else wrote: the dry run lists every command and the config file it comes from. |
| `max_injection_depth` | How deep code inside code is parsed, as in a `<script>` in HTML in Markdown. |
| `[languages.<name>]` | Adds file patterns to a language: `[languages.typescript]` with `extensions = ["tsm"]`. |

**Defaults are a file you can read.** Everything not set in your config comes from
[`crates/config/default.toml`](crates/config/default.toml), and `lexmorph config` prints them too: the excludes (`.git/`, lockfiles,
`node_modules/`, `vendor/`, minified bundles), each language's extensions and file names, and
the default value of every key above. Your `exclude` and `[languages.…]` entries add to these
defaults. Every other key replaces its default.

### Sharing and splitting configs

A config can build on others with `extends`. Every file has the same format, and may hold any
part of it, so you can keep the dictionary and the rules apart, or share either between projects:

```toml
# lexmorph.toml
extends = ["./dictionary.toml", "../shared/ts-rules.toml"]

[files."**/*.ts"]             # also in ts-rules.toml: keeps its kinds, adds a check
verify = "npx tsc --noEmit"
```

The files are merged as if you had written one:

| Key | How it merges |
|---|---|
| `words` | Added up. For the same `from`, the nearer file's `to` wins. |
| `files."<glob>"` | The same glob, spelled the same, changes only the keys you set and keeps its place in the extended file. A new glob goes right after the rule you wrote before it; if there is none, it is tried first. |
| `keep`, `exclude`, `[languages.…]` | Added up. An extended file's entries can't be removed. |
| `match`, `allow_chains`, `max_injection_depth` | The nearer file wins. `match` then applies to every rule without its own, extended ones included. |

Your own file is the nearest, then the last entry of `extends`, then the ones before it.
Extended files may extend others.

- Paths are relative to the file that lists them, and only local files work: nothing is ever
  downloaded.
- Globs and `verify` always refer to the project root, wherever the file is.
- lexmorph never renames anything in a config file it read.
- A shared rule that matches nothing in this project is not reported; your own are
  (`unused-rule`).

`lexmorph config` prints the merged result, and `lexmorph config src/a.ts` the rule one file gets.

### Kinds

| Kind | What it covers |
|---|---|
| `function` | functions, methods, mixins, RPCs |
| `type` | classes, interfaces, structs, enums, type aliases, messages, tables |
| `variable` | variables, constants, CSS custom properties, `$scss` / `@less` variables, Terraform names |
| `parameter` | function parameters |
| `field` | properties, struct fields, object keys, JSON / YAML / TOML / INI / XML keys, env var names |
| `label` | statement labels, Dockerfile stage names |
| `selector` | CSS classes and ids, and the matching `class` / `id` / `className` values in markup |
| `string` | the inside of string literals: off unless you ask, since strings often go over the wire |
| `comment` | comments |
| `text` | prose in Markdown and HTML. In Markdown, links to files in the project follow the files, other links that contain the word are left with a warning, and URLs and e-mail addresses are left alone |
| `file` | file names, and the relative imports that point at them |
| `folder` | folder names |

A name is renamed only if **every** kind it is defined as is enabled. Definitions and uses are
matched by name across the whole project, so the function `bla` and every call to it change
together.

## Reading the report

**Errors** stop `--write`:

| Code | Meaning | What to do |
|---|---|---|
| `collision` | The new name already exists (`hello` is defined somewhere), or two names in one file would become the same name (`user_id` and `userId` → `account`). | Rename the existing one by hand first, or add it to `keep`. |
| `target-exists` | A file or folder rename would overwrite an existing path. | Move it out of the way first. |
| `no-files` | No rule matches any file, so nothing was checked. | Fix the globs: `lexmorph config <FILE>` shows what a file matches. |
| `rename` | `lint` only: the old word is still used here. | Rename it, or run `lint --fix`. |

**Warnings** are places lexmorph deliberately left alone. Read them: each is a judgement call
you may want to make differently.

| Code | Meaning |
|---|---|
| `external` | The name isn't defined anywhere in the project, so it comes from a library. Also used for a member reached through a library import (`chart.options.blaCount` after `import { chart } from "chart-lib"`), and for a `class="…"` token no stylesheet defines. |
| `import` | A package import contains the word. Only relative imports (`./bla`, also in `require()`, `import()` and `jest.mock()`) are rewritten, and only when their target moves. |
| `not-enabled` | The name is renamed elsewhere, but its kind is off in this file; or a string exactly equals a renamed name (`getElementById("bla-card")`). Leaving it usually breaks something: enable the kind or fix it by hand. |
| `ambiguous` | The name is defined as several kinds and only some are enabled. |
| `possible` | The word sits inside another word (`tabla`). Set `match = "substring"` to rename those. |
| `mixed-case` | Casing like `bLa` that has no safe rendering. Rename it by hand. |
| `contract` | A rename in SQL, GraphQL, Protobuf or Terraform reaches outside the repository: a database schema, an API, a wire format, infrastructure state. Plan a migration. |
| `folder-scope` | A folder's name matches, but it holds files no rule covers, so it can't move. |
| `parse-error` | A file, or an embedded `<script>` or code fence, has syntax errors and was skipped. |
| `not-utf8`, `unreadable` | The file isn't readable UTF-8 text and was skipped. |
| `unused-rule` | A rule in your `lexmorph.toml` applies to no file: its glob matches nothing, or an earlier rule matches the same files first. |
| `internal` | A bug in lexmorph. Please report it. |
| `chain` | `allow_chains` is on and a word is both renamed and a target. `lint` will report the new names as leftovers. |

## Languages

`lexmorph languages` prints the live list. Today:

| Group | Languages |
|---|---|
| Code | TypeScript, TSX, JavaScript / JSX, Go, Rust, Java, C#, Python, C, C++, Kotlin, Swift, PHP, Ruby, Bash, Scala, Dart, Lua, Elixir |
| Markup | HTML, Vue, Svelte, Astro: `<script>`, `<style>` and frontmatter are parsed in their own language, honoring `lang="ts"` or `lang="scss"` |
| Style | CSS, SCSS, Less |
| Data | JSON / JSONC, YAML, TOML, INI, XML (`.csproj`, `.svg`, …), `.env` |
| Docs | Markdown: fenced code (` ```ts `) is parsed in its language |
| Contracts | SQL, GraphQL, Protobuf, Terraform / HCL: renames here raise `contract` warnings |
| Infrastructure | Dockerfile |

Embedded code follows the rule of the file it sits in: the `.vue` rule's kinds apply to its
`<script>`. To have an unusual extension recognized, add it under `[languages.<name>]` in your
config.

## Keep the old word out in CI

Once the rename has landed, stop new code from bringing the old word back:

```yaml
- run: lexmorph lint
```

`lint` exits `1` and lists every new occurrence. `lexmorph lint --fix` renames them.

## Let Claude Code write the config

This repository is also a Claude Code plugin. Its `lexmorph-config` skill looks at your
repository and builds the config with you. It:

- lists your languages
- excludes migrations and generated code
- picks `verify` commands from your toolchains
- starts every rule from safe kinds
- works through each collision with you until the dry run is clean

It never applies the rename itself.

```text
/plugin marketplace add fennet82/lexmorph
/plugin install lexmorph@lexmorph
```

Then ask: *"set up lexmorph to rename bla to hello"*.

## Development

You need the Rust toolchain pinned in `rust-toolchain.toml` (rustup installs it on first use)
and a C compiler. The rules for all code here, including the mandatory
[Microsoft Pragmatic Rust Guidelines](https://microsoft.github.io/rust-guidelines/), are in
[`CLAUDE.md`](CLAUDE.md).

**The checks.** CI runs these, plus `cargo audit`, on every push. All must pass before a
commit:

```sh
cargo fmt --all --check
cargo clippy --all-targets --all-features   # every lint is denied, complexity included
cargo test --all-targets --all-features     # unit, property, in-process and fixture round trips
```

`cargo bench --bench pipeline` times scan and plan over 400 files. Run it before and after any
change to the hot path, and keep an optimization only if it measurably helps.

**How the code is laid out.** One crate per step of the pipeline, under `crates/`. Each crate
depends only on the ones before it:

| Crate | Responsibility |
|---|---|
| `words` | Splitting identifiers into words and rendering a rename in the right case. No parsing. |
| `config` | `lexmorph.toml`, validated once; `default.toml` and the language patterns. |
| `grammars` | Vendored C grammars that have no up-to-date crate. The only crate with `unsafe` (the FFI declarations). Each folder's `SOURCE` file names its upstream commit. |
| `scan` | Files → occurrences: walking the project, running each language's tree-sitter query (`queries/*.scm`), parsing embedded code. |
| `plan` | Occurrences → changes: what each occurrence becomes, collisions, file and folder moves, writing and `verify`. |
| `lexmorph` | The command line: argument parsing, the commands, and the text and JSON reports. |

**Adding a language.**

1. Add its grammar crate to `[workspace.dependencies]` and to `crates/scan/Cargo.toml`, or
   vendor it in `crates/grammars`.
2. Add a row to `LANGS` in `crates/scan/src/language.rs` (and bump the array length), and add
   its `[languages.<name>]` patterns to `crates/config/default.toml`.
3. Write `crates/scan/queries/<name>.scm`. The capture names (`@def.<kind>`, `@name`,
   `@import`, `@external`, …) are listed in [`CLAUDE.md`](CLAUDE.md#8-tree-sitter-queries).
4. Add a fixture under `crates/lexmorph/tests/fixtures/<name>/{input,expected}` with a
   `fixture_round_trip` test.

**Testing on real projects.** The [real repos](.github/workflows/real-repos.yml) workflow runs
weekly and on demand. It renames a word across pinned open-source projects
(`rust-lang/log`, `sindresorhus/ky`), runs each project's own build and tests, renames the word
back, and requires the result to match the original exactly. Each project's config is in
`.github/real-repos/`.

**Re-recording the demo.** Install [VHS](https://github.com/charmbracelet/vhs), which needs
`ttyd` and `ffmpeg`, then run `vhs demo/demo.tape` from the repository root. The tape builds
lexmorph, works on a temporary copy of `demo/project`, and writes `demo/demo.gif`.

**Releasing.** Never edit the version by hand: the tag is the only source of truth. Run the
release workflow (Actions → release → Run workflow, or
`gh workflow run release.yml -f tag=vX.Y.Z`). It:

1. writes the version into every crate, `Cargo.lock` and the plugin manifest, runs the tests,
   and commits `release: vX.Y.Z` to `main`
2. builds the six Linux, macOS and Windows binaries from that commit
3. publishes them, with their `SHA256SUMS`, as a GitHub release tagged at that commit
