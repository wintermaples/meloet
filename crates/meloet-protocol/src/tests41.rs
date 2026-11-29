//! Protocol 41 (2026-11-29), round 13. The shapes it added are tested in the `r13_*` and
//! `tests_r13_*` files.

use super::*;

#[test]
fn the_version() {
    assert_eq!(PROTOCOL_VERSION, 41);
}
