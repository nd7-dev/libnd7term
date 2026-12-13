//! Terminal focus event encoding (CSI I / CSI O).
//!
//! Translated from Ghostty's `src/terminal/focus.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

/// Maximum encoded byte length of a focus report (`ESC [ I` or `ESC [ O`).
pub const MAX_ENCODE_SIZE: usize = 3;

/// Focus change event reported to terminals with DEC mode 1004 enabled.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FocusEvent {
    Gained = 0,
    Lost = 1,
}

/// Encode a focus event into its VT byte sequence.
#[inline]
pub const fn encode(event: FocusEvent) -> &'static [u8] {
    match event {
        FocusEvent::Gained => b"\x1b[I",
        FocusEvent::Lost => b"\x1b[O",
    }
}
