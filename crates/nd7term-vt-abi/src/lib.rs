//! `nd7term-vt-abi`: thin C ABI shim exporting the `libghostty-vt` 1.1.0 ABI
//! on top of the safe `nd7term` core crate.
//!
//! Translated from Ghostty's `include/ghostty/vt.h` and `include/ghostty/vt/*.h`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0003).

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(clippy::undocumented_unsafe_blocks)]

pub mod color_api;
pub mod core_api;
pub mod formatter_api;
pub mod input_api;
mod manifest;
pub mod osc_api;
pub mod render_api;
pub mod search_api;
pub mod selection_api;
pub mod sgr_api;
pub mod snapshot_api;
mod stubs;
pub mod terminal_api;
pub mod types;

/// The `libghostty-vt` ABI version this shim targets.
pub const TARGET_ABI_VERSION: &str = "1.1.0";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_vt_1_1_0() {
        assert_eq!(TARGET_ABI_VERSION, "1.1.0");
        assert!(!nd7term::VERSION.is_empty());
    }
}
