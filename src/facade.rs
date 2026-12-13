//! High-level ergonomic Rust facade methods on [`Terminal`].
//!
//! These helpers wrap the lower-level `formatter`, `snapshot`, `events`, and
//! `input` (`key`, `mouse`, `paste`, `focus`) modules so Rust embedders like
//! `nd7d` and `nd7-render` have a concise, idiomatic API without wiring mode
//! flags or options structs manually.

use crate::action::Mode;
use crate::events::{Event, EventCollector};
use crate::focus::{self, FocusEvent};
use crate::formatter::{Format, FormatterOptions, extras, format_terminal};
use crate::grid::Terminal;
use crate::key::{self, KeyEncoderOptions, KeyEvent};
use crate::mouse::{MouseEncoder, MouseEncoderSize};
use crate::paste::{self, PasteOptions};
use crate::snapshot::{SnapshotDecoder, SnapshotError, encode_terminal};

impl Terminal {
    /// Feed VT bytes and return all typed [`Event`] values produced during processing
    /// (PTY replies, bell, title/pwd changes, notifications, progress, OSC 133 marks,
    /// clipboard requests, resize requests, etc.).
    ///
    /// For zero-copy synchronous handling or custom query responses (DA, XTVERSION,
    /// clipboard policy), use [`Terminal::feed_with_effects`] with a custom [`crate::Effects`]
    /// implementation instead.
    pub fn feed_events(&mut self, bytes: &[u8]) -> Vec<Event> {
        let mut collector = EventCollector::new();
        self.feed_with_effects(bytes, &mut collector);
        collector.take_events()
    }

    /// Format the active screen (including scrollback) as plain UTF-8 text (`String`).
    ///
    /// - `trim`: strip trailing blank rows and trailing spaces per line.
    /// - `unwrap`: join soft-wrapped rows back into logical lines.
    pub fn format_text(&self, trim: bool, unwrap: bool) -> String {
        let opts = FormatterOptions {
            emit: Format::Plain,
            trim,
            unwrap,
            extras: extras::NONE,
            ..FormatterOptions::default()
        };
        let bytes = format_terminal(self, &opts);
        String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into())
    }

    /// Format the active screen as a standalone HTML fragment with CSS variables and inline styles.
    pub fn format_html(&self) -> String {
        let opts = FormatterOptions {
            emit: Format::Html,
            trim: true,
            unwrap: false,
            extras: extras::PALETTE | extras::STYLE | extras::HYPERLINK,
            ..FormatterOptions::default()
        };
        let bytes = format_terminal(self, &opts);
        String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into())
    }

    /// Serialize the terminal state as a VT replay byte stream (for attach snapshots, e.g. `0x04`).
    ///
    /// Emits palette, non-default modes, tabstops, screen content with SGR styles and OSC 8
    /// hyperlinks, scroll regions, `modifyOtherKeys`, PWD, cursor position, DECSCA protection,
    /// Kitty keyboard flags, and G0–G3 charsets.
    pub fn snapshot_vt(&self) -> Vec<u8> {
        let opts = FormatterOptions {
            emit: Format::Vt,
            trim: false,
            unwrap: false,
            extras: extras::ALL,
            ..FormatterOptions::default()
        };
        format_terminal(self, &opts)
    }

    /// Encode the complete terminal state (primary + alternate screens, scrollback,
    /// modes, colors, metadata, and optional mid-sequence continuation) into a binary
    /// `GHOSTSNP` snapshot.
    pub fn encode_snapshot(&self) -> Result<Vec<u8>, SnapshotError> {
        encode_terminal(self)
    }

    /// Restore a terminal from a binary `GHOSTSNP` snapshot in a single shot.
    ///
    /// For progressive history restoration (renderable active screen before scrollback
    /// finishes decoding), use [`SnapshotDecoder`] directly.
    pub fn from_snapshot(bytes: &[u8]) -> Result<Self, SnapshotError> {
        let mut decoder = SnapshotDecoder::new();
        let (term, _meta) = decoder.decode_all(bytes)?;
        Ok(term)
    }

    /// Encode a key event using this terminal's current input modes (DECCKM, DECBKM,
    /// keypad mode, `modifyOtherKeys`, Kitty keyboard protocol flags).
    pub fn encode_key(&self, event: &KeyEvent<'_>) -> Vec<u8> {
        let opts = KeyEncoderOptions::from_terminal(self);
        let mut out = Vec::new();
        key::encode_into(event, &opts, &mut out);
        out
    }

    /// Encode clipboard bytes for pasting into this terminal, honoring DEC mode 2004
    /// (bracketed paste) and stripping unsafe xterm control bytes.
    pub fn encode_paste(&self, data: &[u8]) -> Vec<u8> {
        let opts = PasteOptions {
            bracketed: self.get_mode(Mode::BracketedPaste),
        };
        let mut out = Vec::with_capacity(data.len() + paste::MAX_FRAME_SIZE);
        paste::encode_into(data, opts, &mut out);
        out
    }

    /// Encode a focus gained/lost event (`CSI I` / `CSI O`) if DEC mode 1004
    /// (focus reporting) is active on this terminal; returns an empty slice otherwise.
    pub fn encode_focus(&self, event: FocusEvent) -> &'static [u8] {
        if self.get_mode(Mode::FocusEvent) {
            focus::encode(event)
        } else {
            b""
        }
    }

    /// Construct a [`MouseEncoder`] synchronized with this terminal's current mouse
    /// tracking mode and format, configured with `size`.
    pub fn mouse_encoder(&self, size: MouseEncoderSize) -> MouseEncoder {
        let mut enc = MouseEncoder::new();
        enc.set_from_terminal(self);
        let _ = enc.set_size(size);
        enc
    }
}
