//! Checks Upgradecheck's change classification against the Soroban host.
//!
//! The tests in `tests/classification.rs` define each change as an old and a
//! new `#[contracttype]`, store a value of the old type in contract storage,
//! read it back as the new type on the host, and compare what happens with
//! the severity Upgradecheck reports for the same pair of definitions.
#![no_std]
