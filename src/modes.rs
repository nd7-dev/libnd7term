//! Terminal ANSI and DEC private mode state, defaults, save/restore, and DECRPM encoding.
//!
//! Translated from Ghostty's `src/terminal/modes.zig`
//! (pinned reference: tag `vt-1.1.0`, commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::Mode;

/// All supported terminal modes in declaration order (matching Ghostty `modes.zig`).
pub const ALL_MODES: &[Mode] = &[
    Mode::DisableKeyboard,
    Mode::Insert,
    Mode::SendReceiveMode,
    Mode::Linefeed,
    Mode::CursorKeys,
    Mode::Column132,
    Mode::SlowScroll,
    Mode::ReverseColors,
    Mode::Origin,
    Mode::Wraparound,
    Mode::Autorepeat,
    Mode::MouseEventX10,
    Mode::CursorBlinking,
    Mode::CursorVisible,
    Mode::EnableMode3,
    Mode::ReverseWrap,
    Mode::AltScreenLegacy,
    Mode::KeypadKeys,
    Mode::BackarrowKeyMode,
    Mode::EnableLeftAndRightMargin,
    Mode::MouseEventNormal,
    Mode::MouseEventButton,
    Mode::MouseEventAny,
    Mode::FocusEvent,
    Mode::MouseFormatUtf8,
    Mode::MouseFormatSgr,
    Mode::MouseAlternateScroll,
    Mode::MouseFormatUrxvt,
    Mode::MouseFormatSgrPixels,
    Mode::IgnoreKeypadWithNumlock,
    Mode::AltEscPrefix,
    Mode::AltSendsEscape,
    Mode::ReverseWrapExtended,
    Mode::AltScreen,
    Mode::SaveCursor,
    Mode::AltScreenSaveCursorClearEnter,
    Mode::BracketedPaste,
    Mode::SynchronizedOutput,
    Mode::GraphemeCluster,
    Mode::ReportColorScheme,
    Mode::ReportVisibility,
    Mode::InBandSizeReports,
    Mode::KittyPasteEvents,
    Mode::Win32Input,
];

/// Compact 64-bit bitset storing one boolean per supported [`Mode`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModePacked(u64);

impl ModePacked {
    /// Default mode values matching Ghostty `modes.zig` (`ModePacked{}`).
    pub const DEFAULT: Self = Self(
        Self::bit(Mode::SendReceiveMode)
            | Self::bit(Mode::Wraparound)
            | Self::bit(Mode::CursorVisible)
            | Self::bit(Mode::MouseAlternateScroll)
            | Self::bit(Mode::IgnoreKeypadWithNumlock)
            | Self::bit(Mode::AltEscPrefix),
    );

    #[inline]
    const fn bit(mode: Mode) -> u64 {
        let idx: u32 = match mode {
            Mode::DisableKeyboard => 0,
            Mode::Insert => 1,
            Mode::SendReceiveMode => 2,
            Mode::Linefeed => 3,
            Mode::CursorKeys => 4,
            Mode::Column132 => 5,
            Mode::SlowScroll => 6,
            Mode::ReverseColors => 7,
            Mode::Origin => 8,
            Mode::Wraparound => 9,
            Mode::Autorepeat => 10,
            Mode::MouseEventX10 => 11,
            Mode::CursorBlinking => 12,
            Mode::CursorVisible => 13,
            Mode::EnableMode3 => 14,
            Mode::ReverseWrap => 15,
            Mode::AltScreenLegacy => 16,
            Mode::KeypadKeys => 17,
            Mode::BackarrowKeyMode => 18,
            Mode::EnableLeftAndRightMargin => 19,
            Mode::MouseEventNormal => 20,
            Mode::MouseEventButton => 21,
            Mode::MouseEventAny => 22,
            Mode::FocusEvent => 23,
            Mode::MouseFormatUtf8 => 24,
            Mode::MouseFormatSgr => 25,
            Mode::MouseAlternateScroll => 26,
            Mode::MouseFormatUrxvt => 27,
            Mode::MouseFormatSgrPixels => 28,
            Mode::IgnoreKeypadWithNumlock => 29,
            Mode::AltEscPrefix => 30,
            Mode::AltSendsEscape => 31,
            Mode::ReverseWrapExtended => 32,
            Mode::AltScreen => 33,
            Mode::SaveCursor => 34,
            Mode::AltScreenSaveCursorClearEnter => 35,
            Mode::BracketedPaste => 36,
            Mode::SynchronizedOutput => 37,
            Mode::GraphemeCluster => 38,
            Mode::ReportColorScheme => 39,
            Mode::ReportVisibility => 40,
            Mode::InBandSizeReports => 41,
            Mode::KittyPasteEvents => 42,
            Mode::Win32Input => 43,
        };
        1u64 << idx
    }

    #[inline]
    pub const fn get(self, mode: Mode) -> bool {
        (self.0 & Self::bit(mode)) != 0
    }

    #[inline]
    pub fn set(&mut self, mode: Mode, value: bool) {
        let mask = Self::bit(mode);
        if value {
            self.0 |= mask;
        } else {
            self.0 &= !mask;
        }
    }
}

impl Default for ModePacked {
    #[inline]
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// Return whether an embedder may configure `mode` as a reset default via
/// `ghostty_terminal_mode_set_default` (matching Ghostty `modes.defaultConfigurable`).
pub const fn default_configurable(mode: Mode) -> bool {
    !matches!(
        mode,
        Mode::Column132
            | Mode::Origin
            | Mode::MouseEventX10
            | Mode::CursorBlinking
            | Mode::AltScreenLegacy
            | Mode::EnableLeftAndRightMargin
            | Mode::MouseEventNormal
            | Mode::MouseEventButton
            | Mode::MouseEventAny
            | Mode::MouseFormatUtf8
            | Mode::MouseFormatSgr
            | Mode::MouseFormatUrxvt
            | Mode::MouseFormatSgrPixels
            | Mode::AltScreen
            | Mode::SaveCursor
            | Mode::AltScreenSaveCursorClearEnter
            | Mode::SynchronizedOutput
            | Mode::ReportVisibility
    )
}

/// Packed C ABI mode identifier (`value: u15`, `ansi: bit 15`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ModeTag {
    pub value: u16,
    pub ansi: bool,
}

impl ModeTag {
    #[inline]
    pub const fn from_packed(raw: u16) -> Self {
        Self {
            value: raw & 0x7FFF,
            ansi: (raw & 0x8000) != 0,
        }
    }

    #[inline]
    pub const fn to_packed(self) -> u16 {
        (self.value & 0x7FFF) | if self.ansi { 0x8000 } else { 0 }
    }

    #[inline]
    pub const fn from_mode(mode: Mode) -> Self {
        Self {
            value: mode.number(),
            ansi: mode.is_ansi(),
        }
    }

    #[inline]
    pub const fn to_mode(self) -> Option<Mode> {
        Mode::from_int(self.value, self.ansi)
    }
}

/// DECRPM report state matching `GhosttyModeReportState`.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModeReportState {
    NotRecognized = 0,
    Set = 1,
    Reset = 2,
    PermanentlySet = 3,
    PermanentlyReset = 4,
}

impl ModeReportState {
    #[inline]
    pub const fn from_i32(raw: i32) -> Option<Self> {
        match raw {
            0 => Some(Self::NotRecognized),
            1 => Some(Self::Set),
            2 => Some(Self::Reset),
            3 => Some(Self::PermanentlySet),
            4 => Some(Self::PermanentlyReset),
            _ => None,
        }
    }
}

/// A DECRPM mode report response (`CSI [?] Ps ; Pm $ y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeReport {
    pub tag: ModeTag,
    pub state: ModeReportState,
}

impl ModeReport {
    /// Maximum encoded byte length (`\x1b[?65535;4$y` = 13 bytes).
    pub const MAX_SIZE: usize = 13;

    /// Encode this report into a stack buffer, returning the populated length.
    pub fn encode_array(&self) -> ([u8; Self::MAX_SIZE], usize) {
        let mut buf = [0u8; Self::MAX_SIZE];
        let mut len = 0usize;
        buf[len] = 0x1B;
        len += 1;
        buf[len] = b'[';
        len += 1;
        if !self.tag.ansi {
            buf[len] = b'?';
            len += 1;
        }
        len += write_u16_decimal(self.tag.value, &mut buf[len..]);
        buf[len] = b';';
        len += 1;
        buf[len] = b'0' + (self.state as u8);
        len += 1;
        buf[len] = b'$';
        len += 1;
        buf[len] = b'y';
        len += 1;
        (buf, len)
    }

    /// Encode into `out`, returning `Ok(written)` or `Err(required_len)` if `out` is too small.
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, usize> {
        let (buf, len) = self.encode_array();
        if out.len() < len {
            return Err(len);
        }
        out[..len].copy_from_slice(&buf[..len]);
        Ok(len)
    }
}

fn write_u16_decimal(mut v: u16, out: &mut [u8]) -> usize {
    let mut digits = [0u8; 5];
    let mut n = 0usize;
    loop {
        digits[n] = b'0' + (v % 10) as u8;
        n += 1;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    for i in 0..n {
        out[i] = digits[n - 1 - i];
    }
    n
}

/// Complete terminal mode state (current values, XTSAVE/XTRESTORE saved values, and reset defaults).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ModeState {
    values: ModePacked,
    saved: ModePacked,
    default: ModePacked,
}

impl Default for ModeState {
    #[inline]
    fn default() -> Self {
        Self::new()
    }
}

impl ModeState {
    #[inline]
    pub const fn new() -> Self {
        Self {
            values: ModePacked::DEFAULT,
            saved: ModePacked::DEFAULT,
            default: ModePacked::DEFAULT,
        }
    }

    /// Reset current mode values to their configured defaults and clear saved state.
    #[inline]
    pub fn reset(&mut self) {
        self.values = self.default;
        self.saved = ModePacked::DEFAULT;
    }

    #[inline]
    pub fn set(&mut self, mode: Mode, value: bool) {
        self.values.set(mode, value);
    }

    #[inline]
    pub fn set_default(&mut self, mode: Mode, value: bool) {
        self.values.set(mode, value);
        self.default.set(mode, value);
    }

    #[inline]
    pub const fn get(&self, mode: Mode) -> bool {
        self.values.get(mode)
    }

    #[inline]
    pub const fn get_default(&self, mode: Mode) -> bool {
        self.default.get(mode)
    }

    #[inline]
    pub fn save(&mut self, mode: Mode) {
        self.saved.set(mode, self.values.get(mode));
    }

    #[inline]
    pub fn restore(&mut self, mode: Mode) -> bool {
        let v = self.saved.get(mode);
        self.values.set(mode, v);
        v
    }

    /// Raw packed `(values, saved, default)` bits for snapshot serialization.
    #[inline]
    pub(crate) const fn to_raw(self) -> [u64; 3] {
        [self.values.0, self.saved.0, self.default.0]
    }

    /// Reconstruct `ModeState` from raw snapshot bits.
    #[inline]
    pub(crate) const fn from_raw(raw: [u64; 3]) -> Self {
        Self {
            values: ModePacked(raw[0]),
            saved: ModePacked(raw[1]),
            default: ModePacked(raw[2]),
        }
    }

    /// Compute the DECRPM report for `tag` (matching Ghostty `ModeState.getReport`).
    pub const fn get_report(&self, tag: ModeTag) -> ModeReport {
        // DEC private mode 117 (DECECM): permanently reset in Ghostty.
        if !tag.ansi && tag.value == 117 {
            return ModeReport {
                tag,
                state: ModeReportState::PermanentlyReset,
            };
        }

        // Unimplemented ANSI modes reported as permanently reset (matching xterm & Ghostty).
        if tag.ansi
            && matches!(
                tag.value,
                1 | 5 | 7 | 10 | 11 | 13 | 14 | 15 | 16 | 17 | 18 | 19
            )
        {
            return ModeReport {
                tag,
                state: ModeReportState::PermanentlyReset,
            };
        }

        match Mode::from_int(tag.value, tag.ansi) {
            None => ModeReport {
                tag,
                state: ModeReportState::NotRecognized,
            },
            Some(mode) => ModeReport {
                tag,
                state: if self.get(mode) {
                    ModeReportState::Set
                } else {
                    ModeReportState::Reset
                },
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_and_save_restore_match_ghostty() {
        let mut st = ModeState::new();
        assert!(st.get(Mode::Wraparound));
        assert!(st.get(Mode::CursorVisible));
        assert!(st.get(Mode::SendReceiveMode));
        assert!(st.get(Mode::MouseAlternateScroll));
        assert!(st.get(Mode::IgnoreKeypadWithNumlock));
        assert!(st.get(Mode::AltEscPrefix));
        assert!(!st.get(Mode::Insert));
        assert!(!st.get(Mode::Origin));

        st.set(Mode::CursorKeys, true);
        st.save(Mode::CursorKeys);
        st.set(Mode::CursorKeys, false);
        assert!(st.restore(Mode::CursorKeys));
        assert!(st.get(Mode::CursorKeys));

        st.set_default(Mode::Wraparound, false);
        assert!(!st.get(Mode::Wraparound));
        assert!(!st.get_default(Mode::Wraparound));
        st.set(Mode::Wraparound, true);
        st.reset();
        assert!(!st.get(Mode::Wraparound));
        assert!(!st.get(Mode::CursorKeys));
    }

    #[test]
    fn decrpm_reports_and_encoding() {
        let st = ModeState::new();
        let r1 = st.get_report(ModeTag {
            value: 117,
            ansi: false,
        });
        assert_eq!(r1.state, ModeReportState::PermanentlyReset);
        let mut buf = [0u8; ModeReport::MAX_SIZE];
        let n = r1.encode(&mut buf).unwrap();
        assert_eq!(&buf[..n], b"\x1b[?117;4$y");

        let r2 = st.get_report(ModeTag {
            value: 14,
            ansi: true,
        });
        assert_eq!(r2.state, ModeReportState::PermanentlyReset);
        let n2 = r2.encode(&mut buf).unwrap();
        assert_eq!(&buf[..n2], b"\x1b[14;4$y");

        let r3 = st.get_report(ModeTag {
            value: 7,
            ansi: false,
        });
        assert_eq!(r3.state, ModeReportState::Set);
        let n3 = r3.encode(&mut buf).unwrap();
        assert_eq!(&buf[..n3], b"\x1b[?7;1$y");

        let r4 = st.get_report(ModeTag {
            value: 9999,
            ansi: false,
        });
        assert_eq!(r4.state, ModeReportState::NotRecognized);
        assert_eq!(r4.encode(&mut [0u8; 2]), Err(11));
    }
}
