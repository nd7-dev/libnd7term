//! Stream continuation tracking, normalization, and validation.
//!
//! Translated from Ghostty's `src/terminal/stream_continuation.zig` at tag
//! `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use std::io;

use crate::parser::{Csi, Dcs, Esc, Parser, ParserSink, State};
use crate::stream::Utf8Decoder;

/// Errors returned by [`validate`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValidateError {
    /// Non-empty input left both the VT parser and UTF-8 decoder at ground.
    NoPendingState,
    /// Input contains extra leading bytes or raw 8-bit C1 introducers.
    NonCanonicalContinuation,
    /// Replaying the input would commit handler-visible side effects.
    ReplayWouldCommit,
}

/// Which state machine is unfinished at the end of a feed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pending {
    Vt,
    Utf8,
}

/// How one byte affects committed work and the continuation suffix.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Effect {
    /// Commits no handler-visible work; required to rebuild unfinished state.
    Uncommitted,
    /// Commits handler-visible work and changes state or reaches ground.
    Committed,
    /// Commits handler-visible work without changing either state tag or reaching ground;
    /// can be omitted during export so replay does not repeat the effect.
    Omittable,
}

/// Find the index of the latest `ESC` (`0x1B`) in `input`.
///
/// When a VT feed ends outside ground, replaying from the last `ESC` onward
/// reproduces the unfinished parser state. Returns `None` if `input` contains no `ESC`.
pub fn find_vt_replay_start(input: &[u8]) -> Option<usize> {
    input.iter().rposition(|&b| b == 0x1B)
}

/// Find the lead byte of a pending UTF-8 codepoint near the end of `input`.
///
/// An incomplete UTF-8 sequence has at most 3 bytes, so only the final 3 bytes
/// are searched for a lead byte (`>= 0xC0`).
pub fn find_utf8_replay_start(input: &[u8]) -> Option<usize> {
    const MAX_PENDING: usize = 3;
    let mut idx = input.len();
    while idx > 0 && input.len() - idx < MAX_PENDING {
        idx -= 1;
        if input[idx] >= 0xC0 {
            return Some(idx);
        }
    }
    None
}

#[derive(Default)]
struct CommitSink {
    committed: bool,
}

impl ParserSink for CommitSink {
    fn print(&mut self, _byte: u8) {
        self.committed = true;
    }
    fn execute(&mut self, _byte: u8) {
        self.committed = true;
    }
    fn csi_dispatch(&mut self, _csi: Csi<'_>) {
        self.committed = true;
    }
    fn esc_dispatch(&mut self, _esc: Esc<'_>) {
        self.committed = true;
    }
    fn osc_dispatch(&mut self, _data: &[u8], _truncated: bool, _terminator: u8) {
        self.committed = true;
    }
    fn dcs_hook(&mut self, _dcs: Dcs<'_>) {}
    fn dcs_put(&mut self, _byte: u8) {}
    fn dcs_unhook(&mut self) {
        self.committed = true;
    }
    fn apc_start(&mut self) {}
    fn apc_put(&mut self, _byte: u8) {}
    fn apc_end(&mut self) {
        self.committed = true;
    }
    fn apc_cancel(&mut self) {
        self.committed = true;
    }
}

/// Allocation-free scanner classifying bytes of a continuation suffix for export
/// and validation.
pub struct BoundaryScanner {
    parser: Parser,
    utf8: Utf8Decoder,
    c1_restart: Option<u8>,
}

impl Default for BoundaryScanner {
    fn default() -> Self {
        Self::new()
    }
}

impl BoundaryScanner {
    /// Create a fresh scanner at ground.
    pub fn new() -> Self {
        Self {
            parser: Parser::new(),
            utf8: Utf8Decoder::new(),
            c1_restart: None,
        }
    }

    /// True only when neither the VT parser nor the UTF-8 decoder has pending state.
    #[inline]
    pub fn ground(&self) -> bool {
        self.parser.is_ground() && self.utf8.is_ground()
    }

    /// Current VT parser state.
    #[inline]
    pub fn parser_state(&self) -> State {
        self.parser.state()
    }

    /// If the most recent `next` byte was an 8-bit C1 introducer that started a new
    /// sequence, returns the 7-bit byte that follows `ESC` (e.g. `b'['` for `0x9B`).
    #[inline]
    pub fn c1_restart(&self) -> Option<u8> {
        self.c1_restart
    }

    /// Consume one byte and classify its effect on continuation construction.
    pub fn next(&mut self, c: u8) -> Effect {
        let prev_parser = self.parser.state();
        let prev_utf8 = self.utf8.state_raw();
        self.c1_restart = None;

        let committed = if self.parser.state() == State::Ground {
            let mut committed = false;
            let (cp1, consumed1) = self.utf8.next(c);
            if let Some(ch) = cp1 {
                committed = self.handle_codepoint(ch) || committed;
            }
            if !consumed1 {
                let (cp2, consumed2) = self.utf8.next(c);
                debug_assert!(consumed2);
                if let Some(ch) = cp2 {
                    committed = self.handle_codepoint(ch) || committed;
                }
            }
            committed
        } else {
            let mut sink = CommitSink::default();
            self.parser.advance(c, &mut sink);

            let intro = match c {
                0x90 => Some((b'P', State::DcsEntry)),
                0x98 => Some((b'X', State::SosPmApcString)),
                0x9B => Some((b'[', State::CsiEntry)),
                0x9D => Some((b']', State::OscString)),
                0x9E => Some((b'^', State::SosPmApcString)),
                0x9F => Some((b'_', State::SosPmApcString)),
                _ => None,
            };
            if let Some((final_byte, target_state)) = intro
                && self.parser.state() == target_state
                && prev_parser != target_state
            {
                self.c1_restart = Some(final_byte);
            }

            sink.committed
        };

        if !committed {
            return Effect::Uncommitted;
        }

        let state_changed =
            prev_parser != self.parser.state() || prev_utf8 != self.utf8.state_raw();
        if !state_changed && !self.ground() {
            Effect::Omittable
        } else {
            Effect::Committed
        }
    }

    fn handle_codepoint(&mut self, ch: char) -> bool {
        if ch == '\x1b' {
            let mut sink = CommitSink::default();
            self.parser.advance(0x1B, &mut sink);
            return false;
        }
        true
    }
}

/// Validate that `bytes` is a canonical, replay-safe continuation produced by [`Tracker::write`].
pub fn validate(bytes: &[u8]) -> Result<(), ValidateError> {
    if bytes.is_empty() {
        return Ok(());
    }

    let mut scanner = BoundaryScanner::new();
    let mut committed_work = false;
    let mut c1_restart = false;
    for &byte in bytes {
        if scanner.next(byte) != Effect::Uncommitted {
            committed_work = true;
        }
        if scanner.c1_restart().is_some() {
            c1_restart = true;
        }
    }

    if scanner.ground() {
        return Err(ValidateError::NoPendingState);
    }

    if c1_restart {
        return Err(ValidateError::NonCanonicalContinuation);
    }

    let replay_start = if scanner.parser_state() != State::Ground {
        find_vt_replay_start(bytes)
    } else {
        find_utf8_replay_start(bytes)
    };
    if replay_start != Some(0) {
        return Err(ValidateError::NonCanonicalContinuation);
    }

    if committed_work {
        return Err(ValidateError::ReplayWouldCommit);
    }

    Ok(())
}

/// Retains and normalizes the minimal input suffix needed to reconstruct unfinished
/// VT or UTF-8 stream state without repeating committed effects.
#[derive(Debug, Clone)]
pub struct Tracker {
    max_bytes: usize,
    bytes: Vec<u8>,
    broken: bool,
    /// Optional simulated allocation failure budget for deterministic testing.
    fail_next_alloc: bool,
}

impl Tracker {
    /// Create a new continuation tracker with hard byte cap `max_bytes`.
    pub fn new(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            bytes: Vec::with_capacity(max_bytes.min(4096)),
            broken: false,
            fail_next_alloc: false,
        }
    }

    /// Create a tracker whose next retention attempt simulates an allocation failure
    /// (for testing deferred allocation-failure recovery).
    pub fn new_failing_once(max_bytes: usize) -> Self {
        Self {
            max_bytes,
            bytes: Vec::new(),
            broken: false,
            fail_next_alloc: true,
        }
    }

    /// Configured maximum byte cap for retained continuation bytes.
    #[inline]
    pub fn max_bytes(&self) -> usize {
        self.max_bytes
    }

    /// True if tracking overflowed `max_bytes` or failed to allocate and has not yet recovered.
    #[inline]
    pub fn is_broken(&self) -> bool {
        self.broken
    }

    /// Currently retained raw suffix length (before export normalization).
    #[inline]
    pub fn raw_len(&self) -> usize {
        self.bytes.len()
    }

    /// Clear retained bytes and broken state while keeping allocated capacity.
    #[inline]
    pub fn reset(&mut self) {
        self.broken = false;
        self.bytes.clear();
    }

    /// Retain the bytes from `input` needed to reconstruct unfinished `pending` state.
    pub fn append(&mut self, pending: Pending, input: &[u8]) {
        let start = match pending {
            Pending::Vt => find_vt_replay_start(input),
            Pending::Utf8 => find_utf8_replay_start(input),
        };
        match start {
            Some(idx) => self.replace(&input[idx..]),
            None => self.extend(input),
        }
    }

    fn replace(&mut self, suffix: &[u8]) {
        self.bytes.clear();
        if self.fail_next_alloc {
            self.fail_next_alloc = false;
            self.mark_broken();
            return;
        }
        if suffix.len() > self.max_bytes {
            self.mark_broken();
            return;
        }
        if self.bytes.try_reserve(suffix.len()).is_err() {
            self.mark_broken();
            return;
        }
        self.bytes.extend_from_slice(suffix);
        self.broken = false;
    }

    fn extend(&mut self, fragment: &[u8]) {
        if self.broken {
            return;
        }
        if self.fail_next_alloc {
            self.fail_next_alloc = false;
            self.mark_broken();
            return;
        }
        if fragment.len() > self.max_bytes.saturating_sub(self.bytes.len()) {
            self.mark_broken();
            return;
        }
        if self.bytes.try_reserve(fragment.len()).is_err() {
            self.mark_broken();
            return;
        }
        self.bytes.extend_from_slice(fragment);
    }

    /// Mark the tracker broken and discard any buffered partial suffix.
    #[inline]
    pub fn mark_broken(&mut self) {
        self.broken = true;
        self.bytes.clear();
    }

    /// Update the configured byte limit at runtime.
    /// If the current buffered suffix exceeds `new_max`, it is discarded and the
    /// tracker is marked broken until a fresh replay start or ground state.
    pub fn set_max_bytes(&mut self, new_max: usize) {
        self.max_bytes = new_max;
        if !self.broken && self.bytes.len() > new_max {
            self.mark_broken();
        }
    }

    /// Write the normalized, replay-safe continuation bytes to `writer`.
    pub fn write<W: io::Write>(&self, writer: &mut W) -> io::Result<()> {
        // Pass 1: find the last 8-bit C1 introducer that started a new sequence.
        let mut restart: Option<(usize, u8)> = None;
        {
            let mut scanner = BoundaryScanner::new();
            for (i, &c) in self.bytes.iter().enumerate() {
                let _ = scanner.next(c);
                if let Some(final_byte) = scanner.c1_restart() {
                    restart = Some((i, final_byte));
                }
            }
        }

        // Pass 2: emit normalized 7-bit introducer (if any) and skip omittable bytes.
        let mut scanner = BoundaryScanner::new();
        let rest = match restart {
            Some((idx, final_byte)) => {
                for b in [0x1B, final_byte] {
                    let eff = scanner.next(b);
                    debug_assert_eq!(eff, Effect::Uncommitted);
                    writer.write_all(&[b])?;
                }
                &self.bytes[idx + 1..]
            }
            None => &self.bytes[..],
        };

        for &c in rest {
            if scanner.next(c) == Effect::Omittable {
                continue;
            }
            writer.write_all(&[c])?;
        }
        Ok(())
    }

    /// Convenience helper returning normalized continuation bytes in a `Vec<u8>`.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.bytes.len());
        let _ = self.write(&mut out);
        out
    }
}
