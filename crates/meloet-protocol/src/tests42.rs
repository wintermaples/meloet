//! Protocol 42 (2026-11-29), round 14. The shapes it added are tested in the `r14_*` and
//! `tests_r14_*` files.

use super::*;

#[test]
fn the_version() {
    assert_eq!(PROTOCOL_VERSION, 42);
}
