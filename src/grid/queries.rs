//! Terminal query responses, DCS dispatch (DECRQSS, XTGETTCAP), and DECRQCRA checksums.
//!
//! Translated from Ghostty `src/terminal/{Terminal,xt_checksum}.zig` and
//! `src/terminfo/ghostty.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::action::{CursorStyle, DeviceStatus, DeviceStatusRequest, Mode, XtChecksumRequest};
use crate::parser::Dcs;

use super::Terminal;
use super::effects::{ColorScheme, Effects};
use super::page::{CellWide, MAX_DCS_BYTES, MAX_TERMINFO_NAME_BYTES, StyleColor, style_flags};
use super::types::DcsState;

impl Terminal {
    /// Format current SGR attributes for `DECRQSS m` (translated from Ghostty `Terminal.printAttributes`).
    pub fn format_sgr_attributes(&self) -> String {
        let mut out = String::from("0");
        let pen = self.cursor_style;
        let f = pen.flags;
        if (f & style_flags::BOLD) != 0 {
            out.push_str(";1");
        }
        if (f & style_flags::FAINT) != 0 {
            out.push_str(";2");
        }
        if (f & style_flags::ITALIC) != 0 {
            out.push_str(";3");
        }
        let ul = pen.underline();
        if ul != 0 {
            if ul == 1 {
                out.push_str(";4");
            } else {
                out.push_str(&format!(";4:{ul}"));
            }
        }
        if (f & style_flags::OVERLINE) != 0 {
            out.push_str(";53");
        }
        if (f & style_flags::BLINK) != 0 {
            out.push_str(";5");
        }
        if (f & style_flags::INVERSE) != 0 {
            out.push_str(";7");
        }
        if (f & style_flags::INVISIBLE) != 0 {
            out.push_str(";8");
        }
        if (f & style_flags::STRIKETHROUGH) != 0 {
            out.push_str(";9");
        }
        match pen.fg {
            StyleColor::None => {}
            StyleColor::Palette(idx) => {
                if idx >= 16 {
                    out.push_str(&format!(";38:5:{idx}"));
                } else if idx >= 8 {
                    out.push_str(&format!(";9{}", idx - 8));
                } else {
                    out.push_str(&format!(";3{idx}"));
                }
            }
            StyleColor::Rgb(r, g, b) => out.push_str(&format!(";38:2::{r}:{g}:{b}")),
        }
        match pen.bg {
            StyleColor::None => {}
            StyleColor::Palette(idx) => {
                if idx >= 16 {
                    out.push_str(&format!(";48:5:{idx}"));
                } else if idx >= 8 {
                    out.push_str(&format!(";10{}", idx - 8));
                } else {
                    out.push_str(&format!(";4{idx}"));
                }
            }
            StyleColor::Rgb(r, g, b) => out.push_str(&format!(";48:2::{r}:{g}:{b}")),
        }
        out
    }

    fn encode_decrqss(&self, body: &[u8]) -> String {
        let payload: Option<String> = match body {
            b"m" => Some(format!("{}m", self.format_sgr_attributes())),
            b" q" => {
                let blink = self.modes.get(Mode::CursorBlinking);
                let code: u8 = match self.cursor_shape {
                    CursorStyle::Default
                    | CursorStyle::BlinkingBlock
                    | CursorStyle::SteadyBlock => {
                        if blink {
                            1
                        } else {
                            2
                        }
                    }
                    CursorStyle::BlinkingUnderline | CursorStyle::SteadyUnderline => {
                        if blink {
                            3
                        } else {
                            4
                        }
                    }
                    CursorStyle::BlinkingBar | CursorStyle::SteadyBar => {
                        if blink {
                            5
                        } else {
                            6
                        }
                    }
                };
                Some(format!("{code} q"))
            }
            b"r" => Some(format!(
                "{};{}r",
                self.scrolling_region.top + 1,
                self.scrolling_region.bottom + 1
            )),
            b"s" => {
                if self.modes.get(Mode::EnableLeftAndRightMargin) {
                    Some(format!(
                        "{};{}s",
                        self.scrolling_region.left + 1,
                        self.scrolling_region.right + 1
                    ))
                } else {
                    None
                }
            }
            b">4m" => {
                let pv = if self.modify_other_keys_2 { 2 } else { 1 };
                Some(format!(">4;{pv}m"))
            }
            _ => None,
        };
        match payload {
            Some(p) => format!("\x1bP1$r{p}\x1b\\"),
            None => "\x1bP0$r\x1b\\".to_owned(),
        }
    }

    fn encode_hex_upper(bytes: &[u8]) -> String {
        const HEX: &[u8; 16] = b"0123456789ABCDEF";
        let mut out = String::with_capacity(bytes.len() * 2);
        for &b in bytes {
            out.push(HEX[(b >> 4) as usize] as char);
            out.push(HEX[(b & 0xF) as usize] as char);
        }
        out
    }

    fn lookup_xtgettcap(&self, upper_hex_key: &str) -> Option<String> {
        if upper_hex_key == "544E" {
            let name = self.terminfo_name.as_deref()?;
            if name.is_empty() || name.len() > MAX_TERMINFO_NAME_BYTES {
                return None;
            }
            return Some(format!(
                "\x1bP1+r544E={}\x1b\\",
                Self::encode_hex_upper(name.as_bytes())
            ));
        }
        // Static capabilities matching Ghostty `terminfo/ghostty.zig`.
        let val: Option<&[u8]> = match upper_hex_key {
            "436F" | "636F6C6F7273" => Some(b"256"), // Co, colors
            "524742" => Some(b"8"),                  // RGB
            "5463" | "5375" => Some(b""),            // Tc, Su (boolean capabilities)
            "536D756C78" => Some(b"\\E[4:%p1%dm"),   // Smulx
            "536574756C63" => {
                Some(b"\\E[58:2::%p1%{65536}%/%d:%p1%{256}%/%{255}%&%d:%p1%{255}%&%d%;m")
            }
            "53796E63" => Some(b"\\E[?2026%?%p1%{1}%-%tl%eh%;"), // Sync
            _ => None,
        };
        let v = val?;
        if v.is_empty() {
            Some(format!("\x1bP1+r{upper_hex_key}\x1b\\"))
        } else {
            Some(format!(
                "\x1bP1+r{upper_hex_key}={}\x1b\\",
                Self::encode_hex_upper(v)
            ))
        }
    }

    /// Compute the 16-bit DECRQCRA rectangular checksum (translated from Ghostty `xt_checksum.zig`).
    pub fn compute_xt_checksum(&self, req: XtChecksumRequest) -> u16 {
        let rows = self.rows;
        let cols = self.cols;
        if rows == 0 || cols == 0 {
            return 0;
        }
        let origin = self.modes.get(Mode::Origin);
        let top_margin = if origin { self.scrolling_region.top } else { 0 };
        let left_margin = if origin {
            self.scrolling_region.left
        } else {
            0
        };
        let limit = |v: u16, def: u16, margin: u16, max: u16| -> u16 {
            let n = if v == 0 { def } else { v };
            n.saturating_add(margin).clamp(1, max)
        };
        let top = limit(req.top, 1, top_margin, rows);
        let left = limit(req.left, 1, left_margin, cols);
        let bottom = limit(req.bottom, rows, top_margin, rows);
        let right = limit(req.right, cols, left_margin, cols);
        if top > bottom || left > right {
            return 0;
        }

        let flags = self.xt_checksum_flags;
        let mut sum: u16 = 0;
        let mut first = true;
        for ay in (top - 1)..=(bottom - 1) {
            let (pidx, ly) = self.locate_active_row(ay);
            let page = &self.pages[pidx];
            for ax in (left - 1)..=(right - 1) {
                let Some(cell) = page.cell(ax, ly) else {
                    continue;
                };
                let mut ch: u16 = if cell.wide() == CellWide::SpacerTail {
                    if flags.full {
                        continue;
                    }
                    0x1B
                } else if !cell.has_text() {
                    if flags.no_trim || flags.undrawn {
                        u16::from(b' ')
                    } else {
                        continue;
                    }
                } else {
                    let cp = cell.cp();
                    if flags.full {
                        cp as u16
                    } else {
                        match cp {
                            0x7F | 0xFF => 0,
                            0x20..=0x7E | 0x80..=0x9F | 0xA1..=0xFE => (cp & 0x7F) as u16,
                            _ => 0x1B,
                        }
                    }
                };

                let style = page.cell_style(ax, ly).unwrap_or_default();
                if !flags.no_attributes {
                    let mut attr: u16 = 0;
                    if cell.is_protected() {
                        attr += 0x04;
                    }
                    if (style.flags & style_flags::INVISIBLE) != 0 {
                        attr += 0x08;
                    }
                    if style.underline() != 0 {
                        attr += 0x10;
                    }
                    if (style.flags & style_flags::INVERSE) != 0 {
                        attr += 0x20;
                    }
                    if (style.flags & style_flags::BLINK) != 0 {
                        attr += 0x40;
                    }
                    if (style.flags & style_flags::BOLD) != 0 {
                        attr += 0x80;
                    }
                    ch = ch.wrapping_add(attr);
                }

                let extended = (style.flags
                    & (style_flags::FAINT | style_flags::ITALIC | style_flags::STRIKETHROUGH))
                    != 0
                    || style.underline() == 2;
                if flags.no_trim {
                    sum = sum.wrapping_add(ch);
                    if !flags.full
                        && cell.has_grapheme()
                        && let Some(cps) = page.cell_graphemes(ax, ly)
                    {
                        for &cp in cps {
                            sum = sum.wrapping_add(cp as u16);
                        }
                    }
                } else if first || ch != u16::from(b' ') || extended {
                    sum = sum.wrapping_add(ch);
                }
                first = flags.no_trim;
            }
            if !flags.no_trim {
                first = false;
            }
        }
        if flags.positive {
            sum
        } else {
            0u16.wrapping_sub(sum)
        }
    }

    pub(super) fn dcs_hook(&mut self, dcs: Dcs<'_>) {
        self.dcs_state = match (dcs.intermediates, dcs.final_byte) {
            (b"$", b'q') => DcsState::Decrqss(Vec::new()),
            (b"+", b'q') => DcsState::Xtgettcap(Vec::new()),
            _ => DcsState::Ignore,
        };
    }

    pub(super) fn dcs_put(&mut self, byte: u8) {
        match &mut self.dcs_state {
            DcsState::Decrqss(buf) | DcsState::Xtgettcap(buf) => {
                if buf.len() < MAX_DCS_BYTES {
                    buf.push(byte);
                }
            }
            DcsState::Inactive | DcsState::Ignore => {}
        }
    }

    pub(super) fn dcs_unhook(&mut self, effects: Option<&mut dyn Effects>) {
        let state = core::mem::take(&mut self.dcs_state);
        let Some(eff) = effects else {
            return;
        };
        if !eff.has_write_pty() {
            return;
        }
        match state {
            DcsState::Decrqss(body) => {
                let reply = self.encode_decrqss(&body);
                eff.write_pty(reply.as_bytes());
            }
            DcsState::Xtgettcap(mut body) => {
                for b in &mut body {
                    *b = b.to_ascii_uppercase();
                }
                for key_bytes in body.split(|&b| b == b';') {
                    if key_bytes.is_empty() {
                        continue;
                    }
                    if let Ok(key) = core::str::from_utf8(key_bytes)
                        && let Some(reply) = self.lookup_xtgettcap(key)
                    {
                        eff.write_pty(reply.as_bytes());
                    }
                }
            }
            DcsState::Inactive | DcsState::Ignore => {}
        }
    }

    pub(super) fn handle_device_status(&self, status: DeviceStatus, effects: &mut dyn Effects) {
        let DeviceStatus { request, id } = status;
        match request {
            DeviceStatusRequest::OperatingStatus => effects.write_pty(b"\x1b[0n"),
            DeviceStatusRequest::CursorPosition => {
                let (row, col) = self.cursor_report_pos();
                let reply = format!("\x1b[{row};{col}R");
                effects.write_pty(reply.as_bytes());
            }
            DeviceStatusRequest::CursorPositionExtended => {
                let (row, col) = self.cursor_report_pos();
                let reply = format!("\x1b[?{row};{col};1R");
                effects.write_pty(reply.as_bytes());
            }
            DeviceStatusRequest::PrinterStatus => effects.write_pty(b"\x1b[?13n"),
            DeviceStatusRequest::UdkStatus => effects.write_pty(b"\x1b[?21n"),
            DeviceStatusRequest::LocatorStatus => effects.write_pty(b"\x1b[?50n"),
            DeviceStatusRequest::LocatorType => effects.write_pty(b"\x1b[?57;0n"),
            DeviceStatusRequest::MacroSpace => effects.write_pty(b"\x1b[0*{"),
            DeviceStatusRequest::DataIntegrity => effects.write_pty(b"\x1b[?70n"),
            DeviceStatusRequest::MultipleSessions => effects.write_pty(b"\x1b[?83n"),
            DeviceStatusRequest::KeyboardStatus => {
                let level = effects
                    .device_attributes()
                    .map_or(62, |a| a.primary_conformance_level);
                let reply: &[u8] = if level >= 64 {
                    b"\x1b[?27;0;0;0n"
                } else if level >= 63 {
                    b"\x1b[?27;0;0n"
                } else {
                    b"\x1b[?27;0n"
                };
                effects.write_pty(reply);
            }
            DeviceStatusRequest::MemoryChecksum => {
                let reply = format!("\x1bP{id}!~0000\x1b\\");
                effects.write_pty(reply.as_bytes());
            }
            DeviceStatusRequest::ColorScheme => {
                if let Some(scheme) = effects.color_scheme() {
                    let reply: &[u8] = match scheme {
                        ColorScheme::Dark => b"\x1b[?997;1n",
                        ColorScheme::Light => b"\x1b[?997;2n",
                    };
                    effects.write_pty(reply);
                }
            }
            DeviceStatusRequest::Visibility => {}
        }
    }
}
