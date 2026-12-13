//! `libnd7term`: the headless VT terminal core shared by `nd7d` and `nd7-render`.
//!
//! Pure computation: no I/O, no threads, no wall-clock access, and no global mutable state.
//! Rust-native in design (`#![forbid(unsafe_code)]`) and verified against Ghostty's
//! `libghostty-vt` 1.1.0 offline oracle.
//!
//! # Quick start
//!
//! ```rust
//! use nd7term::{Config, Event, RenderState, Terminal};
//!
//! let mut term = Terminal::new(Config::new(80, 24));
//! let events = term.feed_events(b"\x1b]0;build\x07Hello, \x1b[1;32mworld\x1b[0m!\x07");
//!
//! assert_eq!(term.format_text(true, true), "Hello, world!");
//! assert!(events.contains(&Event::Bell));
//! assert!(events.contains(&Event::TitleChanged("build".into())));
//!
//! // Render frames incrementally
//! let mut render = RenderState::new();
//! render.update(&mut term);
//! assert_eq!(render.cols(), 80);
//! assert_eq!(render.rows(), 24);
//!
//! // Serialize a VT attach snapshot or full binary snapshot
//! let vt_replay = term.snapshot_vt();
//! let mut replayed = Terminal::new(Config::new(80, 24));
//! replayed.feed(&vt_replay);
//! assert_eq!(replayed.format_text(true, true), "Hello, world!");
//!
//! let binary = term.encode_snapshot().unwrap();
//! let restored = Terminal::from_snapshot(&binary).unwrap();
//! assert_eq!(restored.title(), "build");
//! ```
//!
//! # Input encoding
//!
//! ```rust
//! use nd7term::input::key::{Key, KeyAction, KeyEvent};
//! use nd7term::input::mouse::mod_bits;
//! use nd7term::{Config, Terminal};
//!
//! let mut term = Terminal::new(Config::new(80, 24));
//! term.feed(b"\x1b[>1u\x1b[?2004h"); // Kitty disambiguate + bracketed paste
//!
//! let ctrl_c = KeyEvent {
//!     action: KeyAction::Press,
//!     key: Key::KeyC,
//!     mods: mod_bits::CTRL,
//!     unshifted_codepoint: 'c' as u32,
//!     ..KeyEvent::default()
//! };
//! assert_eq!(term.encode_key(&ctrl_c), b"\x1b[99;5u");
//! assert_eq!(term.encode_paste(b"hi"), b"\x1b[200~hi\x1b[201~");
//! ```
//!
//! # Module overview
//!
//! Most Rust consumers (`nd7d`, `nd7-render`) only need the top-level re-exports
//! ([`Terminal`], [`Config`], [`Event`], [`EventCollector`], [`Effects`],
//! [`RenderState`], [`Selection`], [`TerminalSearch`], [`FormatterOptions`],
//! [`SnapshotDecoder`]) and [`input`] (`key`, `mouse`, `paste`, `focus`).
//!
//! Lower-level protocol modules ([`parser`], [`stream`], [`action`], [`sgr`],
//! [`osc`], [`modes`], [`clipboard`], [`unicode`], [`grid`]) remain public for
//! custom embedders, fuzz harnesses, and `nd7term-vt-abi`.
//!
//! See `docs/DESIGN.md` for architecture, security defaults, and milestones.

#![forbid(unsafe_code)]

pub mod action;
pub mod charsets;
pub mod clipboard;
pub mod color;
pub mod events;
mod facade;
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
#[doc(hidden)]
pub mod stream_continuation;
pub mod tabstops;
pub mod unicode;
mod unicode_table;
pub mod width;
mod x11_color_table;

/// Grouped input-encoding modules (`key`, `mouse`, `paste`, `focus`).
pub mod input {
    pub use crate::focus;
    pub use crate::key;
    pub use crate::mouse;
    pub use crate::paste;
}

// Ergonomic top-level re-exports for downstream Rust embedders (`nd7d`, `nd7-render`).
pub use crate::action::Mode;
pub use crate::color::Rgb;
pub use crate::events::{Event, EventCollector};
pub use crate::focus::FocusEvent;
pub use crate::formatter::{Format, FormatterOptions};
pub use crate::grid::{
    Config, Effects, MouseShape, PackedCell, PackedRow, ReplyCollector, ScreenId, ScrollViewport,
    Scrollbar, Style, Terminal, style_flags,
};
pub use crate::render::{RenderCursor, RenderDirty, RenderOverscan, RenderRow, RenderState};
pub use crate::search::{SearchDirection, SearchScroll, SearchStatus, TerminalSearch};
pub use crate::selection::{
    ScreenPoint, Selection, SelectionAdjust, SelectionGesture, SelectionOrder,
};
pub use crate::snapshot::{SnapshotDecoder, SnapshotError, SnapshotMetadata};

/// The crate version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_is_non_empty() {
        assert!(!VERSION.is_empty());
    }

    #[test]
    fn facade_round_trips_events_snapshots_and_input() {
        let mut term = Terminal::new(Config::new(40, 8));
        let events = term.feed_events(
            b"\x1b]0;Title\x07\x1b]7;file://host/work\x07\x07\x1b[?1004h\x1b[?2004h\x1b[>1uhello",
        );
        assert!(events.contains(&Event::Bell));
        assert!(events.contains(&Event::TitleChanged("Title".into())));
        assert!(events.contains(&Event::PwdChanged("file://host/work".into())));
        assert_eq!(term.format_text(true, true), "hello");
        assert!(term.format_html().contains("hello"));
        assert_eq!(term.encode_focus(FocusEvent::Gained), b"\x1b[I");
        assert_eq!(term.encode_paste(b"abc"), b"\x1b[200~abc\x1b[201~");

        let bin = term.encode_snapshot().expect("snapshot encode");
        let restored = Terminal::from_snapshot(&bin).expect("snapshot decode");
        assert_eq!(restored.format_text(true, true), "hello");
        assert_eq!(restored.title(), "Title");
        assert_eq!(restored.pwd(), "file://host/work");
    }
}
