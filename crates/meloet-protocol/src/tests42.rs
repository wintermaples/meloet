//! Protocol 42. The shapes it added are tested in the `r14_*` and
//! `tests_r14_*` files.

use super::*;

#[test]
fn the_version() {
    assert_eq!(PROTOCOL_VERSION, 42);
}
