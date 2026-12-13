# lexmorph

Rename a word across a whole codebase, and only where you mean it.

```
$ lexmorph run          # preview: diff + warnings, changes nothing
$ lexmorph run --write  # apply
```

`bla` → `hello` becomes `getBlaById` → `getHelloById`, `BLA_MAX` → `HELLO_MAX`, `bla-card` →
`hello-card`, `src/bla/bla.ts` → `src/hello/hello.ts`, and `import "./bla/bla"` →
`import "./hello/hello"`. Third-party names that only happen to contain the word (`blaHelper` from
`bla-lib`) are left alone and reported.

lexmorph is not search-and-replace. It parses every file with [tree-sitter](https://tree-sitter.github.io/),
so it knows whether `bla` is a function, a type, a field, a string or a comment. It renames only the
kinds you enable, refuses to run when a rename would collide with an existing name, and can run your
compiler afterwards to prove nothing broke.

- [Install](#install)
- [Quick start](#quick-start)
- [Configuration](#configuration)
- [Kinds](#kinds)
- [Commands](#commands)
- [What gets renamed, what gets reported](#what-gets-renamed-what-gets-reported)
- [Languages](#languages)
- [CI: keep the old word out](#ci-keep-the-old-word-out)
- [Claude Code plugin](#claude-code-plugin-generate-the-config)
- [Development](#development)

## Install

**Prebuilt binary.** Download from the
[Releases](https://github.com/fennet82/lexmorph/releases) page for Linux (static, x86_64/arm64),
macOS (x86_64/arm64) or Windows (x86_64/arm64). Then unpack it and put it on your `PATH`:

```sh
tar -xzf lexmorph-v0.1.0-x86_64-unknown-linux-musl.tar.gz
sudo mv lexmorph /usr/local/bin/
```

**From source** (Rust 1.100+ and a C compiler):

```sh
cargo install --git https://github.com/fennet82/lexmorph lexmorph
```

## Quick start

Put a `lexmorph.toml` at the root of the project:

```toml
[[words]]
from = "bla"
to = "hello"

[files."**/*.ts"]
kinds = ["function", "type", "variable", "parameter", "field", "label", "comment", "file", "folder"]
```

Preview:

```
$ lexmorph run
--- a/src/bla/bla.ts
+++ b/src/hello/hello.ts
@@ -1,6 +1,6 @@
 import { blaHelper } from "bla-lib";
-export interface BlaOptions { blaCount: number }
-export const bla = (BLA: string) => { Bla: BLA };
-export function getBlaById(id: number): BlaOptions { return { blaCount: id }; }
-// bla is the main entry
+export interface HelloOptions { helloCount: number }
+export const hello = (HELLO: string) => { Hello: HELLO };
+export function getHelloById(id: number): HelloOptions { return { helloCount: id }; }
+// hello is the main entry
 const tabla = "bla";
--- a/src/main.ts
+++ b/src/main.ts
@@ -1,3 +1,3 @@
-import { bla, getBlaById } from "./bla/bla";
-bla("x");
-getBlaById(1);
+import { hello, getHelloById } from "./hello/hello";
+hello("x");
+getHelloById(1);

src/bla/bla.ts
  1:10  warning  "blaHelper" is not defined in the project; not renamed                  external
  1:28  warning  import "bla-lib" contains "bla"; imports are not renamed                import
  6:9   warning  possible match "bla" inside "tabla"; set match = "substring" to rename  possible

renames:
  src/bla → src/hello
  src/bla/bla.ts → src/hello/hello.ts

✖ 3 problems (0 errors, 3 warnings)
```

Read the warnings, then apply with `lexmorph run --write`. To undo, run `lexmorph run --write --reverse`.

> Don't want to write the config by hand? The [Claude Code plugin](#claude-code-plugin-generate-the-config)
> analyzes the repository and writes it for you.

## Configuration

`lexmorph.toml` (or pass `-c path/to/config.toml`). Top-level keys must come before the first
`[[words]]` or `[files.…]` table: that's a TOML rule.

```toml
# Exact tokens that contain the word but must never change.
keep = ["BlaLegacyClient"]

# More paths to skip entirely, as globs relative to the project root.
exclude = ["**/migrations/**", "**/generated/**"]

# The dictionary. Several pairs are fine.
[[words]]
from = "bla"
to = "hello"

[[words]]
from = "user id"        # multi-word: matches userId, user_id, USER_ID, get_user_id, user-id
to = "account key"

# Rules: glob → what to rename. The FIRST matching glob wins, so put specific globs first.
[files."helm/**/*.{yaml,yml}"]
kinds = ["field"]

[files."**/*.{ts,tsx,js,jsx}"]
kinds = ["function", "type", "variable", "parameter", "field", "label", "comment", "file", "folder"]
match = "segment"                 # default; or "substring"
verify = "npx tsc --noEmit"       # runs after --write; failure → exit 1

[files."**/*.{css,scss,less}"]
kinds = ["selector", "variable", "function", "file"]
```

| Key | Meaning |
|---|---|
| `words` | Required. `from`/`to` are ASCII letters and digits; spaces separate the words of a multi-word term. A word may not appear on both sides (so the rename can be reversed). |
| `keep` | Exact tokens never renamed. This is how you accept a collision you meant. |
| `exclude` | Extra globs to skip. These are always skipped: lockfiles, `*.min.js`, `*.min.css`, `*.map`, `node_modules/`, `vendor/`. `.gitignore` is respected too, even outside git. |
| `files."<glob>"` | A rule. Files that match no rule are never read or renamed. |
| `kinds` | What this rule may rename. See [Kinds](#kinds). |
| `match` | `segment` (default) renames whole identifier segments: `getBlaById` yes; `tabla` is reported as `possible`. `substring` renames inside words too. |
| `verify` | A shell command run from the project root after `--write`. Its output goes to stderr. |

**Case is preserved.** `bla`/`Bla`/`BLA` become `hello`/`Hello`/`HELLO`. Separators follow the
identifier: `user_id` → `account_key`, `userId` → `accountKey`, `USER_ID` → `ACCOUNT_KEY`. Mixed
case such as `bLa` is reported (`mixed-case`) and not renamed.

## Kinds

| Kind | What it covers |
|---|---|
| `function` | functions, methods, mixins, RPCs |
| `type` | classes, interfaces, structs, enums, type aliases, messages, tables |
| `variable` | variables, constants, CSS custom properties, `$scss`/`@less` variables, Terraform names |
| `parameter` | function parameters |
| `field` | properties, struct fields, object keys, JSON/YAML/TOML/INI/XML keys, env var names |
| `label` | statement labels, Dockerfile stage names |
| `selector` | CSS class and id selectors, and the matching `class`/`id`/`className` values in markup |
| `string` | string contents (URLs, log messages, keys sent over the wire): off unless you ask |
| `comment` | comments |
| `text` | prose: Markdown, HTML text |
| `file` | file names (and the relative imports that point at them) |
| `folder` | folder names |

An identifier is renamed only if **every** kind it is defined as is enabled. Definitions and uses are
matched by name across the project, so `bla` the function and every call to it change together.

## Commands

| Command | What it does | Exit code |
|---|---|---|
| `lexmorph run [PATH]` | Plans the rename and prints the diff, warnings and errors. Changes nothing. | 1 if there are errors |
| `lexmorph run --write` | Applies the plan, then runs each rule's `verify`. Refuses if there are errors. | 1 on errors or failed verify |
| `lexmorph lint [PATH]` | Reports every place that still uses the `from` word (each is an error). | 1 if any |
| `lexmorph lint --fix` | Renames them. | 1 on errors |
| `lexmorph languages` | Lists supported languages, their files, the kinds they produce, and what they embed. | 0 |

Every command takes `-c/--config <file>` and `--format pretty|json`. `run` and `lint` also take
`--reverse`, which uses the dictionary backwards (`to` → `from`). A config error exits with 2.

`--format json` prints one object:

```json
{
  "findings": [{ "path": "src/a.ts", "line": 1, "col": 14, "severity": "error", "code": "collision", "message": "…" }],
  "verify": [],
  "edits": { "src/a.ts": [{ "range": { "start": 6, "end": 9 }, "old": "bla", "new": "hello", "kind": "function" }] },
  "files": { "src/bla/bla.ts": "src/hello/hello.ts" },
  "folders": { "src/bla": "src/hello" }
}
```

## What gets renamed, what gets reported

**Errors** block `--write`:

| Code | Meaning | Fix |
|---|---|---|
| `collision` | The new name already exists (`hello` is already defined), or the target would clash. | Rename it by hand first, or add it to `keep`. |
| `target-exists` | A file or folder rename would overwrite an existing path. | Move it first. |

**Warnings** are things lexmorph deliberately did not touch:

| Code | Meaning |
|---|---|
| `external` | The name isn't defined anywhere in the project. It comes from a library, so it's not renamed. |
| `import` | A module or package import contains the word. Only relative path imports (`./bla`) are rewritten, and only when their target is renamed. |
| `ambiguous` | The name is defined as several kinds and only some are enabled. |
| `possible` | The word appears inside another word (`tabla`). Use `match = "substring"` to rename it. |
| `mixed-case` | `bLa`-style casing; renamed by hand. |
| `contract` | A rename in SQL, GraphQL, Protobuf or Terraform changes something outside the repo: a database schema, an API, a wire format, infrastructure state. Plan a migration. |
| `folder-scope` | A folder's name matches but it holds files no rule covers, so it can't move. |
| `parse-error` | A file (or an embedded `<script>`/fence) has syntax errors and was skipped. |

## Languages

Run `lexmorph languages` for the live list. It currently covers:

| Group | Languages |
|---|---|
| Code | TypeScript, TSX, JavaScript/JSX, Go, Rust, Java, C#, Python, C, C++, Kotlin, Swift, PHP, Ruby, Bash, Scala, Dart, Lua, Elixir |
| Markup | HTML, Vue, Svelte, Astro: `<script>`, `<style>` and Astro frontmatter are parsed in their own language (`lang="ts"`, `lang="scss"` respected) |
| Style | CSS, SCSS, Less |
| Data | JSON/JSONC, YAML, TOML, INI, XML (`.csproj`, `.svg`, …), `.env` |
| Docs | Markdown: code fences (` ```ts `) are parsed in their language |
| Contract | SQL, GraphQL, Protobuf, Terraform/HCL (renames emit `contract` warnings) |
| Infra | Dockerfile |

Embedded code uses the host file's rule. For example, the `.vue` rule's kinds apply to its `<script>`.

## CI: keep the old word out

After the rename lands, stop new code from bringing the old word back:

```yaml
- run: lexmorph lint
```

`lint` exits 1 and lists every new occurrence. `lexmorph lint --fix` renames them.

## Claude Code plugin: generate the config

This repository is also a Claude Code plugin marketplace. The `lexmorph-config` skill analyzes the
current repository and builds the config step by step. It:

- inventories languages
- excludes migrations and generated code
- picks `verify` commands from your toolchains
- writes rules with safe default kinds
- works through every collision with you until the dry run is clean

It never applies the rename itself.

```
/plugin marketplace add fennet82/lexmorph
/plugin install lexmorph@lexmorph
```

Then ask Claude: *"set up lexmorph to rename bla to hello"*.

## Development

```sh
cargo test       # unit tests + fixture round trips (forward, reverse, lint) per language group
cargo clippy --all-targets
```

- `src/words.rs`: word segmentation and case-preserving rendering
- `src/scan.rs`: walking, parsing, query captures, embedded languages
- `src/plan.rs`: kind decisions, collisions, warnings
- `src/paths.rs`: file and folder renames, relative imports
- `src/lang.rs`: the language table
- `queries/*.scm`: one tree-sitter query per language

**Adding a language.**

1. Add a grammar crate (`cargo add tree-sitter-x`).
2. Add a row to `LANGS` in `src/lang.rs`.
3. Write `queries/x.scm`. Capture names: `@def.<kind>` for definitions, `@name` for references,
   `@text.<kind>` for strings/comments/prose, `@import`, `@classes`, and `@inject.<lang>` or
   `@inject.content` + `@inject.lang` for embedded code. Captures starting with `_` are helpers for predicates.
4. Add a fixture under `tests/fixtures/<x>/{input,expected}` and a `fixture_round_trip` test.

**Vendored grammars.** Grammars without an up-to-date crate live in `grammars/`. Each folder has a
`SOURCE` file with its upstream and commit. `build.rs` compiles them. Their `parser.c` is generated
by tree-sitter from the grammar's `grammar.js` and copied unmodified.

**Releasing.** Bump `version` in `Cargo.toml`, merge to `main`, then run the **release** workflow
(Actions → release → Run workflow) with the tag `vX.Y.Z`. It:

1. tests
2. builds Linux (musl), macOS and Windows binaries for x86_64 and arm64
3. publishes them as assets of a GitHub release with that tag
