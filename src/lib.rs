//! `libnd7term`: the headless VT terminal core shared by `nd7d` and `nd7-render`.
//!
//! Pure computation: no I/O, no threads, no clock, and no global state.
//! Rust-native in design and modelled on Ghostty's terminal architecture, using
//! Ghostty as a design model and offline behavioural test oracle rather than a
//! build or runtime dependency.
//!
//! See `docs/DESIGN.md` for the architecture, security defaults, and milestones.

#![forbid(unsafe_code)]

pub mod action;
pub mod charsets;
pub mod clipboard;
pub mod color;
pub mod focus;
pub mod formatter;
pub mod grid;
pub mod key;
mod key_table;
pub mod modes;
pub mod mouse;
pub mod osc;
pub mod parser;
pub mod paste;
pub mod render;
pub mod search;
pub mod selection;
pub mod sgr;
pub mod size_report;
pub mod snapshot;
pub mod stream;
pub mod stream_continuation;
pub mod tabstops;
pub mod unicode;
mod unicode_table;
pub mod width;
mod x11_color_table;

/// The crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!VERSION.is_empty());
    }
}
