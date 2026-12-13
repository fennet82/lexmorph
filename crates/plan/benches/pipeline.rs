//! Benchmarks the hot path: scanning a project and planning the rename.
#![allow(
    missing_docs,
    reason = "criterion_main! generates an undocumented main"
)]
#![expect(
    clippy::expect_used,
    reason = "a failed setup step should abort the benchmark"
)]

use config::Config;
use criterion::{Criterion, criterion_group, criterion_main};
use std::hint::black_box;

/// Enough files to keep every core busy.
const FILES: usize = 400;

/// A project of `FILES` TypeScript files that define and use names containing the word.
fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    for index in 0..FILES {
        let source = format!(
            "import {{ blaHelper{index} }} from \"./bla{index}\";\n\
             export interface BlaOptions{index} {{ blaCount: number; other: string }}\n\
             export function getBla{index}(id: number): BlaOptions{index} {{\n\
             \x20 const plain = id * 2; // the bla handler\n\
             \x20 return {{ blaCount: plain, other: \"bla\" }};\n\
             }}\n"
        );
        std::fs::write(dir.path().join(format!("bla{index}.ts")), source).expect("write");
    }
    dir
}

/// Times scanning and planning the generated project.
fn bench(criterion: &mut Criterion) {
    let dir = project();
    let config = Config::parse(
        "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n\
         [files.\"**/*.ts\"]\nkinds = [\"function\", \"type\", \"variable\", \"field\", \"comment\", \"file\"]\n",
    )
    .expect("config");
    criterion.bench_function("scan", |bencher| {
        bencher.iter(|| scan::project(black_box(dir.path()), &config));
    });
    let project = scan::project(dir.path(), &config);
    criterion.bench_function("plan", |bencher| {
        bencher.iter(|| plan::build(black_box(&project), &config));
    });
}

criterion_group!(benches, bench);
criterion_main!(benches);
