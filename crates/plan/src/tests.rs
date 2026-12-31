//! Planning tests: kinds, imports, contracts and warnings on small projects.

use crate::testkit::*;

const EXAMPLE: &str = "const bla = (BLA: string) => { Bla: BLA };\n";
#[test]
fn example_all_kinds() {
    let (_dir, project, _, plan) = plan_for(
        &[("a.ts", EXAMPLE)],
        r#"["function","parameter","field"]"#,
        "[]",
    );
    assert_eq!(
        out(&project, &plan, "a.ts"),
        "const hello = (HELLO: string) => { Hello: HELLO };\n"
    );
}
#[test]
fn disabled_kind_untouched_silently() {
    let (_dir, project, _, plan) = plan_for(&[("a.ts", EXAMPLE)], r#"["function"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "a.ts"),
        "const hello = (BLA: string) => { Bla: BLA };\n"
    );
    assert!(plan.findings.is_empty());
}
#[test]
fn undefined_name_is_external() {
    let (_dir, _, _, plan) = plan_for(
        &[("a.ts", "import { blaHelper } from \"lib\";\nblaHelper();\n")],
        r#"["function","variable"]"#,
        "[]",
    );
    assert_eq!(codes(&plan), vec![(1, 10, "external"), (2, 1, "external")]);
}
#[test]
fn mixed_kinds_is_ambiguous() {
    let (_dir, _, _, plan) = plan_for(
        &[
            ("a.ts", "type Bla = number;\n"),
            ("b.ts", "const Bla = 1;\n"),
        ],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(plan.edits.len(), 0);
    assert!(
        plan.findings
            .iter()
            .all(|finding| finding.code == "ambiguous")
            && plan.findings.len() == 2
    );
}
#[test]
fn keep_is_untouched() {
    let (_dir, project, _, plan) = plan_for(
        &[("a.ts", "const blaKeep = 1; const bla = 2;\n")],
        r#"["variable"]"#,
        r#"["blaKeep"]"#,
    );
    assert_eq!(
        out(&project, &plan, "a.ts"),
        "const blaKeep = 1; const hello = 2;\n"
    );
}
#[test]
fn possible_and_import_warnings() {
    let (_dir, _, _, plan) = plan_for(
        &[
            ("a.ts", "const tabla = 1;\n"),
            ("b.ts", "import x from \"bla-lib\";\n"),
        ],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(codes(&plan), vec![(1, 9, "possible"), (1, 16, "import")]);
}
#[test]
fn unicode_before_hit() {
    let (_dir, project, _, plan) = plan_for(
        &[("a.ts", "const café = 1; const bla = 2;\n")],
        r#"["variable"]"#,
        "[]",
    );
    assert_eq!(
        out(&project, &plan, "a.ts"),
        "const café = 1; const hello = 2;\n"
    );
}
#[test]
fn relative_import_follows_rename() {
    let (_dir, project, _, plan) = plan_for(
        &[
            ("src/bla/bla.ts", "export const bla = 1;\n"),
            ("src/main.ts", "import { bla } from \"./bla/bla\";\n"),
        ],
        r#"["variable","file","folder"]"#,
        "[]",
    );
    assert_eq!(
        out(&project, &plan, "src/main.ts"),
        "import { hello } from \"./hello/hello\";\n"
    );
}
#[test]
fn destructuring_follows_field() {
    let source = "interface Opts { blaSize: number }\nfunction finding(o: Opts) { const { blaSize } = o; return blaSize; }\nfunction g({ blaSize }: Opts) { return blaSize; }\n";
    let (_dir, project, _, plan) = plan_for(&[("a.ts", source)], r#"["field"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "a.ts"),
        source.replace("blaSize", "helloSize")
    );
}
#[test]
fn unrewritten_relative_import_warns() {
    let (_dir, _, _, plan) = plan_for(
        &[("a.ts", "import x from \"./bla\";\n")],
        r#"["variable","file"]"#,
        "[]",
    );
    assert_eq!(codes(&plan), vec![(1, 18, "import")]);
}
#[test]
fn yaml_block_scalar_is_string() {
    let (_dir, project, _, plan) = plan_for(
        &[("v.yml", "script: |\n  run bla now\n")],
        r#"["string"]"#,
        "[]",
    );
    assert_eq!(
        out(&project, &plan, "v.yml"),
        "script: |\n  run hello now\n"
    );
}
#[test]
fn parse_error_is_warning() {
    let (_dir, _, _, plan) = plan_for(&[("a.ts", "const bla = ;")], r#"["variable"]"#, "[]");
    assert_eq!(codes(&plan), vec![(0, 0, "parse-error")]);
}

#[test]
fn member_of_a_library_import_warns_instead_of_renaming() {
    let source = "import { chart } from \"chart-lib\";\nimport * as lib from \"lib\";\nimport { local } from \"./local\";\nexport interface State { blaCount: number }\nchart.options.blaCount = 3;\nlib.blaCount = 4;\nlocal.blaCount = 1;\nthis.blaCount = 2;\n";
    let (_dir, project, _, plan) = plan_for(&[("a.ts", source)], r#"["field"]"#, "[]");
    let expected = source
        .replace("blaCount", "helloCount")
        .replace("options.helloCount", "options.blaCount")
        .replace("lib.helloCount", "lib.blaCount");
    assert_eq!(out(&project, &plan, "a.ts"), expected);
    assert_eq!(codes(&plan), vec![(5, 15, "external"), (6, 5, "external")]);
}

#[test]
fn python_member_of_a_library_import_warns() {
    let source = "import numpy as np\nfrom lib import thing\n\nclass A:\n    bla_size = 1\n\n    def f(self):\n        return np.bla_size + thing.bla_size + self.bla_size\n";
    let (_dir, project, _, plan) = plan_for(&[("a.py", source)], r#"["variable", "field"]"#, "[]");
    let expected = source
        .replace("    bla_size = 1", "    hello_size = 1")
        .replace("self.bla_size", "self.hello_size");
    assert_eq!(out(&project, &plan, "a.py"), expected);
    assert_eq!(codes(&plan), vec![(8, 19, "external"), (8, 36, "external")]);
}

#[test]
fn rust_use_inside_the_own_crate_is_renamed() {
    let source = "mod inner {\n    pub fn bla() {}\n}\nuse crate::inner::{bla};\nuse self::inner::bla as again;\nuse external::bla;\nfn main() {\n    bla();\n}\n";
    let (_dir, project, _, plan) = plan_for(&[("a.rs", source)], r#"["function"]"#, "[]");
    let expected = source
        .replace("fn bla", "fn hello")
        .replace("inner::{bla}", "inner::{hello}")
        .replace("inner::bla as", "inner::hello as")
        .replace("    bla();", "    hello();");
    assert_eq!(out(&project, &plan, "a.rs"), expected);
    assert_eq!(codes(&plan), vec![(6, 15, "import")]);
}

#[test]
fn imports_that_resolve_into_the_project_are_not_external() {
    let files = [
        ("package.json", "{\"name\": \"my-lib\"}\n"),
        (
            "src/index.ts",
            "export const api = { blaCount: 1 };\nexport default api;\n",
        ),
        ("src/store.ts", "export const store = { blaCount: 0 };\n"),
        (
            "test/a.ts",
            "import api from 'my-lib';\nimport { store } from '@/store';\nimport { chart } from 'chart-lib';\napi.blaCount = 2;\nstore.blaCount = 3;\nchart.blaCount = 4;\n",
        ),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["field"]"#, "[]");
    let expected = files[3]
        .1
        .replace("blaCount = 2", "helloCount = 2")
        .replace("blaCount = 3", "helloCount = 3");
    assert_eq!(out(&project, &plan, "test/a.ts"), expected);
    assert_eq!(codes(&plan), vec![(6, 7, "external")]);
}

#[test]
fn python_import_of_the_own_package_is_not_external() {
    let files = [
        ("myapp/__init__.py", ""),
        ("myapp/models.py", "class User:\n    bla_size = 1\n"),
        (
            "main.py",
            "import numpy as np\nimport myapp.models as models\nfrom myapp import models as again\n\nprint(models.User.bla_size, again.User.bla_size, np.bla_size)\n",
        ),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["variable", "field"]"#, "[]");
    let expected = files[2].1.replace("User.bla_size", "User.hello_size");
    assert_eq!(out(&project, &plan, "main.py"), expected);
    assert_eq!(codes(&plan), vec![(5, 53, "external")]);
}

#[test]
fn every_way_to_load_a_module_follows_the_move() {
    let source = "const a = require(\"./bla\");\nconst b = import(\"./bla.js\");\njest.mock(\"./bla\", () => ({}));\nconst w = new URL(\"./bla.js\", import.meta.url);\n";
    let expected = source.replace("./bla", "./hello");
    for main in ["main.js", "main.ts", "main.tsx"] {
        let files = [("bla.js", "export const x = 1;\n"), (main, source)];
        let (_dir, project, _, plan) = plan_for(&files, r#"["file"]"#, "[]");
        assert_eq!(out(&project, &plan, main), expected, "{main}");
    }
    let files = [
        ("bla.ts", "export type X = 1;\n"),
        ("main.ts", "type Q = import(\"./bla\").X;\n"),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["file"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "main.ts"),
        "type Q = import(\"./hello\").X;\n"
    );
}

#[test]
fn python_imported_names_follow_their_definition() {
    let files = [
        ("util.py", "def get_bla(): pass\n"),
        (
            "main.py",
            "from util import get_bla\nfrom .util import (get_bla as again)\nget_bla()\n",
        ),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "main.py"),
        files[1].1.replace("get_bla", "get_hello")
    );
    assert_eq!(codes(&plan), vec![]);
}

#[test]
fn a_name_imported_from_a_library_is_left_even_if_the_project_defines_it_too() {
    let files = [
        ("util.py", "def get_bla(): pass\n"),
        (
            "main.py",
            "from lib import get_bla\nfrom lib import get_bla as again\nget_bla()\n",
        ),
        ("util.ts", "export function getBla() {}\n"),
        (
            "main.ts",
            "import { getBla } from \"lib\";\nimport { getBla as again } from \"lib\";\ngetBla();\n",
        ),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    for (name, source) in [files[1], files[3]] {
        assert_eq!(out(&project, &plan, name), source);
    }
}

#[test]
fn rust_inline_format_arguments_follow_the_variable() {
    let source =
        "fn main() {\n    let bla = 1;\n    println!(\"bla {bla} {bla:?} {{bla}} {}\", bla);\n}\n";
    let files = [("a.rs", source)];
    let (_dir, project, _, plan) = plan_for(&files, r#"["variable"]"#, "[]");
    let expected = "fn main() {\n    let hello = 1;\n    println!(\"bla {hello} {hello:?} {{bla}} {}\", hello);\n}\n";
    assert_eq!(out(&project, &plan, "a.rs"), expected);
    let (_dir, project, _, plan) = plan_for(&files, r#"["variable", "string"]"#, "[]");
    assert_eq!(out(&project, &plan, "a.rs"), source.replace("bla", "hello"));
}

#[test]
fn rust_use_of_another_crate_in_the_workspace_is_renamed() {
    let main = "mod inner;\nuse my_words::bla::{Bla, make_bla};\nuse ::my_words::bla::Bla as Again;\nuse inner::BlaKind;\nuse other::BlaThing;\nfn main() {\n    let bla = make_bla();\n    my_words::bla::Bla::new(bla);\n}\n";
    let files = [
        ("words/Cargo.toml", "[package]\nname = \"my-words\"\n"),
        (
            "words/src/bla.rs",
            "pub struct Bla;\npub fn make_bla() -> Bla { Bla }\n",
        ),
        ("app/src/inner.rs", "pub enum BlaKind {}\n"),
        ("app/src/main.rs", main),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function", "type", "variable"]"#, "[]");
    // modules (`bla::`) are never renamed, even when a variable has the same name
    let expected = main
        .replace("{Bla, make_bla}", "{Hello, make_hello}")
        .replace("Bla as", "Hello as")
        .replace("BlaKind", "HelloKind")
        .replace("let bla = make_bla", "let hello = make_hello")
        .replace("::Bla::new(bla)", "::Hello::new(hello)");
    assert_eq!(out(&project, &plan, "app/src/main.rs"), expected);
}

#[test]
fn a_glob_import_keeps_its_module() {
    let main = "use my_words::bla::*;\nuse crate::bla::*;\nuse my_words::bla;\nuse my_words::{bla, Bla};\nfn main() {\n    let bla = bla::run();\n    drop(bla);\n}\n";
    let files = [
        ("words/Cargo.toml", "[package]\nname = \"my-words\"\n"),
        ("words/src/bla.rs", "pub struct Bla;\npub fn run() {}\n"),
        ("app/src/main.rs", main),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function", "type", "variable"]"#, "[]");
    let expected = main
        .replace("Bla", "Hello")
        .replace("let bla", "let hello")
        .replace("drop(bla)", "drop(hello)");
    assert_eq!(out(&project, &plan, "app/src/main.rs"), expected);
}

#[test]
fn an_imported_python_module_keeps_its_name() {
    let kinds = r#"["function", "variable", "parameter"]"#;
    let main = "from app import bla as m\ndef f(bla):\n    return bla + m.X\n";
    let files = [("app/bla.py", "X = 1\n"), ("main.py", main)];
    let (_dir, project, _, plan) = plan_for(&files, kinds, "[]");
    let expected = main
        .replace("f(bla)", "f(hello)")
        .replace("return bla", "return hello");
    assert_eq!(out(&project, &plan, "main.py"), expected);
    assert_eq!(codes(&plan), vec![(1, 17, "import")]);
    // without an alias, every use in the file is the module
    let main = "from . import bla\nprint(bla.X)\n";
    let files = [("app/bla.py", "X = 1\nbla = 2\n"), ("app/main.py", main)];
    let (_dir, project, _, plan) = plan_for(&files, kinds, "[]");
    assert_eq!(out(&project, &plan, "app/main.py"), main);
}

#[test]
fn an_aliased_library_name_leaves_the_projects_own_alone() {
    let own = "from models import Bla\n";
    let library = "from authlib import Bla as Auth\n";
    let uses = "print(Bla(), Auth)\n";
    for [first, second] in [[own, library], [library, own]] {
        let main = format!("{first}{second}{uses}");
        let files = [
            ("models.py", "class Bla: pass\n"),
            ("main.py", main.as_str()),
        ];
        let (_dir, project, _, plan) = plan_for(&files, r#"["type"]"#, "[]");
        let expected = main
            .replace("models import Bla", "models import Hello")
            .replace("print(Bla", "print(Hello");
        assert_eq!(out(&project, &plan, "main.py"), expected);
        assert_eq!(codes(&plan).len(), 1, "{:?}", codes(&plan));
    }
    let own = "import { Bla } from \"./models\";\n";
    let library = "import { Bla as Auth } from \"authlib\";\n";
    for [first, second] in [[own, library], [library, own]] {
        let main = format!("{first}{second}new Bla(); new Auth();\n");
        for name in ["main.ts", "main.js"] {
            let files = [
                ("models.ts", "export class Bla {}\n"),
                (name, main.as_str()),
            ];
            let (_dir, project, _, plan) = plan_for(&files, r#"["type"]"#, "[]");
            let expected = main
                .replace("{ Bla }", "{ Hello }")
                .replace("new Bla", "new Hello");
            assert_eq!(out(&project, &plan, name), expected);
        }
    }
}

#[test]
fn only_calls_that_load_a_module_are_imports() {
    let source = "vi.stubEnv(\"BLA_KEY\", \"1\");\njest.fn(\"bla\");\nprocess.env[\"BLA_KEY\"];\n";
    for name in ["a.ts", "a.js"] {
        let (_dir, project, _, plan) = plan_for(&[(name, source)], r#"["string"]"#, "[]");
        let expected = source.replace("BLA", "HELLO").replace("bla", "hello");
        assert_eq!(out(&project, &plan, name), expected);
    }
}

#[test]
fn rust_format_arguments_are_only_read_from_format_strings() {
    let source = "fn main() {\n    let bla = 1;\n    assert_eq!(route(&[1, 2]), \"/{bla}/x\");\n    format!(\"{}\", \"{bla}\");\n    assert_eq!(1, 1, \"{bla:>bla$}\");\n    write!(out(1, 2), \"{bla}\");\n    log::info!(target: \"{bla}\", \"{bla}\");\n    other!(\"{bla}\");\n}\n";
    let (_dir, project, _, plan) = plan_for(&[("a.rs", source)], r#"["variable"]"#, "[]");
    let expected = source
        .replace("let bla", "let hello")
        .replace("{bla:>bla$}", "{hello:>hello$}")
        .replace("2), \"{bla}\"", "2), \"{hello}\"")
        .replace(", \"{bla}\");\n    other", ", \"{hello}\");\n    other");
    assert_eq!(out(&project, &plan, "a.rs"), expected);
}

#[test]
fn markdown_links_follow_files_and_urls_stay() {
    let source = "# bla\n\n[bla](./bla.md) [bla](docs/bla.md#bla) [bla](#bla) [bla](https://bla.io/bla) <https://bla.io> https://bla.io/bla. ![bla](missing-bla.png)\n\n[bla]: ./bla.md\n";
    let files = [("a.md", source), ("bla.md", ""), ("docs/bla.md", "")];
    let moved = "# hello\n\n[hello](./hello.md) [hello](docs/hello.md#hello) [hello](#hello) [hello](https://bla.io/bla) <https://bla.io> https://bla.io/bla. ![hello](missing-bla.png)\n\n[hello]: ./hello.md\n";
    let (_dir, project, _, plan) = plan_for(&files, r#"["text", "file"]"#, "[]");
    assert_eq!(out(&project, &plan, "a.md"), moved);
    let (_dir, project, _, plan) = plan_for(&files, r#"["text"]"#, "[]");
    let kept = moved
        .replace("./hello.md", "./bla.md")
        .replace("docs/hello.md", "docs/bla.md");
    assert_eq!(out(&project, &plan, "a.md"), kept);
}

#[test]
fn a_function_named_like_a_file_follows_its_imports() {
    let layouts: [&[(&str, &str)]; 2] = [
        &[
            ("src/lib.rs", "mod bla;\npub use bla::*;\n"),
            (
                "src/bla.rs",
                "pub fn bla() {}\nmod tests {\n    use super::bla;\n    fn works() { bla() }\n}\n",
            ),
        ],
        &[
            (
                "src/lib.rs",
                "pub mod api;\npub fn bla() {}\nmod tests { use super::bla; }\n",
            ),
            ("src/api.rs", "use crate::bla;\npub fn go() { bla() }\n"),
            ("tests/bla.rs", "fn any() {}\n"),
        ],
    ];
    for files in layouts {
        let (_dir, project, _, plan) = plan_for(files, r#"["function"]"#, "[]");
        for (file, source) in files {
            let expected = source
                .replace("bla", "hello")
                .replace("mod hello", "mod bla")
                .replace("use hello::", "use bla::");
            assert_eq!(out(&project, &plan, file), expected, "{file}");
        }
    }
}

#[test]
fn a_nested_or_inline_module_keeps_its_name_in_a_use() {
    let main = "use core_lib::{sub::bla as nested, sub::other, sub::{bla as again}};\nuse core_lib::inline::bla as inner;\nmod tests {\n    use super::own::bla;\n}\nmod own {\n    pub mod bla {}\n}\nfn main() { let bla = 1; }\n";
    let files = [
        ("core/Cargo.toml", "[package]\nname = \"core-lib\"\n"),
        (
            "core/src/lib.rs",
            "pub mod sub;\npub mod inline { pub mod bla {} }\n",
        ),
        ("core/src/sub/mod.rs", "pub mod bla;\npub mod other;\n"),
        ("core/src/sub/bla.rs", ""),
        ("app/src/main.rs", main),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["variable"]"#, "[]");
    let expected = main.replace("let bla", "let hello");
    assert_eq!(out(&project, &plan, "app/src/main.rs"), expected);
}

#[test]
fn an_imported_module_does_not_hold_back_other_imports() {
    let main = "from app import bla\nfrom app.bla import bla as run\nprint(bla.X, run())\n";
    let files = [("app/bla.py", "def bla(): pass\n"), ("main.py", main)];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    let expected = main.replace("import bla as", "import hello as");
    assert_eq!(out(&project, &plan, "main.py"), expected);
}

#[test]
fn markdown_addresses_stay_and_escaped_links_follow() {
    let source = "bla [m](mailto:bla@x.io) <bla@bla.io> www.bla.io. [a](my%20bla.md#bla) [b](<my bla.md> \"bla\") bla@1.2\n\n[c]: <my bla.md#bla>\n";
    let expected = "hello [m](mailto:bla@x.io) <bla@bla.io> www.bla.io. [a](my%20hello.md#hello) [b](<my hello.md> \"hello\") hello@1.2\n\n[c]: <my hello.md#hello>\n";
    let files = [("a.md", source), ("my bla.md", "")];
    let (_dir, project, _, plan) = plan_for(&files, r#"["text", "file"]"#, "[]");
    assert_eq!(out(&project, &plan, "a.md"), expected);
}

#[test]
fn links_from_the_project_root_follow_files() {
    let source = "[u](/docs/bla.md) [v](/docs/bla.md#bla) [w](/api/bla)\n";
    let files = [("docs/bla.md", "# bla\n"), ("guide/a.md", source)];
    let (_dir, project, _, plan) = plan_for(&files, r#"["text", "file"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "guide/a.md"),
        "[u](/docs/hello.md) [v](/docs/hello.md#hello) [w](/api/bla)\n"
    );
    assert_eq!(codes(&plan), vec![(1, 50, "import")]);
}

#[test]
fn modules_of_tests_and_binaries_are_found() {
    let test = "mod common;\nuse common::bla as helper;\nuse crate::common::bla as again;\nfn main() { let bla = 1; }\n";
    let tool = "mod bla;\nuse crate::bla as helper;\nfn main() { let bla = 1; }\n";
    let files = [
        ("Cargo.toml", "[package]\nname = \"app\"\n"),
        ("tests/it.rs", test),
        ("tests/common/mod.rs", "pub mod bla;\n"),
        ("tests/common/bla.rs", ""),
        ("src/bin/tool/main.rs", tool),
        ("src/bin/tool/bla.rs", ""),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["variable"]"#, "[]");
    for (file, source) in [("tests/it.rs", test), ("src/bin/tool/main.rs", tool)] {
        let expected = source.replace("let bla", "let hello");
        assert_eq!(out(&project, &plan, file), expected, "{file}");
    }
}

#[test]
fn a_function_that_shares_its_path_with_a_module_follows_its_calls() {
    let files = [
        (
            "src/lib.rs",
            "mod bla;\nmod api;\nmod other;\nmod alias;\npub use bla::*;\n",
        ),
        // with an alias, the call is to another `bla`
        (
            "src/alias.rs",
            "use crate::bla as top;\nfn bla() {}\npub fn go() { top::bla(); bla() }\n",
        ),
        ("src/bla.rs", "pub fn bla() {}\n"),
        ("src/api.rs", "use crate::bla;\npub fn go() { bla() }\n"),
        (
            "src/other.rs",
            "use crate::bla;\npub fn go() { bla::bla() }\n",
        ),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "src/api.rs"),
        files[3].1.replace("bla", "hello")
    );
    assert_eq!(
        out(&project, &plan, "src/other.rs"),
        files[4].1.replace("::bla()", "::hello()")
    );
    assert_eq!(
        out(&project, &plan, "src/alias.rs"),
        files[1].1.replace("bla()", "hello()")
    );
}

#[test]
fn a_method_call_says_nothing_about_an_imported_module() {
    let app = "pub use core_lib::bla;\npub fn run(item: &core_lib::Item) { item.bla(); core_lib::x::bla() }\n";
    let files = [
        ("core/Cargo.toml", "[package]\nname = \"core-lib\"\n"),
        (
            "core/src/lib.rs",
            "pub mod bla;\npub mod x { pub fn bla() {} }\n",
        ),
        ("core/src/bla.rs", ""),
        ("app/src/lib.rs", app),
    ];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    assert_eq!(
        out(&project, &plan, "app/src/lib.rs"),
        app.replace("bla()", "hello()")
    );
}

#[test]
fn a_python_module_imported_for_its_side_effects_stays() {
    let main = "from app import bla\nclass Request:\n    def bla(self): return 7\nprint(Request().bla())\n";
    let files = [("app/bla.py", ""), ("main.py", main)];
    let (_dir, project, _, plan) = plan_for(&files, r#"["function"]"#, "[]");
    // the method shares the module's name, so all of this file is left, with warnings
    assert!(out(&project, &plan, "main.py").starts_with("from app import bla\n"));
    assert!(codes(&plan).contains(&(1, 17, "import")));
}
