//! Benchmarks the hot path: scanning a project and planning the rename.
#![allow(
    missing_docs,
    reason = "criterion_main! generates an undocumented main"
)]
#![expect(
    clippy::expect_used,
    reason = "a failed setup step should abort the benchmark"
)]

use criterion::{Criterion, criterion_group, criterion_main};
use lexmorph::config::Config;
use lexmorph::core::{plan, scan};
use std::hint::black_box;

/// Enough files to keep every core busy.
const FILES: usize = 400;

/// A project of `FILES` TypeScript files that define and use names containing the word.
fn project() -> tempfile::TempDir {
    let d = tempfile::tempdir().expect("temp dir");
    for i in 0..FILES {
        let src = format!(
            "import {{ blaHelper{i} }} from \"./bla{i}\";\n\
             export interface BlaOptions{i} {{ blaCount: number; other: string }}\n\
             export function getBla{i}(id: number): BlaOptions{i} {{\n\
             \x20 const plain = id * 2; // the bla handler\n\
             \x20 return {{ blaCount: plain, other: \"bla\" }};\n\
             }}\n"
        );
        std::fs::write(d.path().join(format!("bla{i}.ts")), src).expect("write");
    }
    d
}

/// Times scanning and planning the generated project.
fn bench(c: &mut Criterion) {
    let d = project();
    let cfg = Config::parse(
        "[[words]]\nfrom = \"bla\"\nto = \"hello\"\n\
         [files.\"**/*.ts\"]\nkinds = [\"function\", \"type\", \"variable\", \"field\", \"comment\", \"file\"]\n",
    )
    .expect("config");
    c.bench_function("scan", |b| {
        b.iter(|| scan::project(black_box(d.path()), &cfg));
    });
    let p = scan::project(d.path(), &cfg);
    c.bench_function("plan", |b| b.iter(|| plan::build(black_box(&p), &cfg)));
}

criterion_group!(benches, bench);
criterion_main!(benches);
