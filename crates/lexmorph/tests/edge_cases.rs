//! The edge fixture: markup expressions, file references, ids, dependencies, macros.
//! Regressions from the whole-branch review: each would otherwise leave broken references.
mod common;

use common::*;

#[test]
fn edge_fixture() {
    fixture_round_trip("edge", &[]);
}
