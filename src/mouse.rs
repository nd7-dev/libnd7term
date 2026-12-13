//! Mouse event types and terminal mouse protocol encoder (X10, UTF-8, SGR, URXVT, SGR-Pixels).
//!
//! Translated from Ghostty's `src/input/{mouse,mouse_encode}.zig` and `src/renderer/size.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::grid::{MouseEventMode, MouseFormat, Terminal};

/// Modifier bitmask matching Ghostty `input.Mods` / `GhosttyMods` (`u16`).
pub mod mod_bits {
    pub const SHIFT: u16 = 1 << 0;
    pub const CTRL: u16 = 1 << 1;
    pub const ALT: u16 = 1 << 2;
    pub const SUPER: u16 = 1 << 3;
    pub const CAPS_LOCK: u16 = 1 << 4;
    pub const NUM_LOCK: u16 = 1 << 5;
    pub const SIDES_SHIFT: u16 = 1 << 6;
    pub const SIDES_CTRL: u16 = 1 << 7;
    pub const SIDES_ALT: u16 = 1 << 8;
    pub const SIDES_SUPER: u16 = 1 << 9;
}

/// Mouse action kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseAction {
    #[default]
    Press = 0,
    Release = 1,
    Motion = 2,
}

/// Mouse button identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MouseButton {
    #[default]
    Unknown = 0,
    Left = 1,
    Right = 2,
    Middle = 3,
    Four = 4,
    Five = 5,
    Six = 6,
    Seven = 7,
    Eight = 8,
    Nine = 9,
    Ten = 10,
    Eleven = 11,
}

/// Surface-space mouse position in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MousePosition {
    pub x: f32,
    pub y: f32,
}

/// Normalized mouse event for protocol encoding.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MouseEvent {
    pub action: MouseAction,
    pub button: Option<MouseButton>,
    pub mods: u16,
    pub pos: MousePosition,
}

/// Renderer geometry used to map surface pixels to grid cells or terminal pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MouseEncoderSize {
    pub screen_width: u32,
    pub screen_height: u32,
    pub cell_width: u32,
    pub cell_height: u32,
    pub padding_top: u32,
    pub padding_bottom: u32,
    pub padding_right: u32,
    pub padding_left: u32,
}

impl Default for MouseEncoderSize {
    fn default() -> Self {
        Self {
            screen_width: 1,
            screen_height: 1,
            cell_width: 1,
            cell_height: 1,
            padding_top: 0,
            padding_bottom: 0,
            padding_right: 0,
            padding_left: 0,
        }
    }
}

impl MouseEncoderSize {
    fn grid_dims(self) -> (u16, u16) {
        let term_w = self
            .screen_width
            .saturating_sub(self.padding_left.saturating_add(self.padding_right));
        let term_h = self
            .screen_height
            .saturating_sub(self.padding_top.saturating_add(self.padding_bottom));
        let cols = ((term_w as f32) / (self.cell_width as f32)) as u16;
        let rows = ((term_h as f32) / (self.cell_height as f32)) as u16;
        (cols.max(1), rows.max(1))
    }

    fn pos_out_of_viewport(self, pos: MousePosition) -> bool {
        let max_x = self.screen_width as f32;
        let max_y = self.screen_height as f32;
        pos.x < 0.0 || pos.y < 0.0 || pos.x > max_x || pos.y > max_y
    }

    fn pos_to_cell(self, pos: MousePosition) -> (u16, u16) {
        let term_x = f64::from(pos.x) - f64::from(self.padding_left);
        let term_y = f64::from(pos.y) - f64::from(self.padding_top);
        let (cols, rows) = self.grid_dims();
        let clamped_x = term_x.max(0.0);
        let clamped_y = term_y.max(0.0);
        let col = (clamped_x / f64::from(self.cell_width)) as u16;
        let row = (clamped_y / f64::from(self.cell_height)) as u16;
        (col.min(cols - 1), row.min(rows - 1))
    }

    fn pos_to_pixels(self, pos: MousePosition) -> (i32, i32) {
        let term_x = f64::from(pos.x) - f64::from(self.padding_left);
        let term_y = f64::from(pos.y) - f64::from(self.padding_top);
        (term_x.round() as i32, term_y.round() as i32)
    }
}

/// Stateful mouse protocol encoder with optional motion cell deduplication.
#[derive(Debug, Clone)]
pub struct MouseEncoder {
    event: MouseEventMode,
    format: MouseFormat,
    size: MouseEncoderSize,
    any_button_pressed: bool,
    track_last_cell: bool,
    last_cell: Option<(u16, u16)>,
}

impl Default for MouseEncoder {
    fn default() -> Self {
        Self::new()
    }
}

impl MouseEncoder {
    pub fn new() -> Self {
        Self {
            event: MouseEventMode::None,
            format: MouseFormat::X10,
            size: MouseEncoderSize::default(),
            any_button_pressed: false,
            track_last_cell: false,
            last_cell: None,
        }
    }

    #[inline]
    pub fn event_mode(&self) -> MouseEventMode {
        self.event
    }

    #[inline]
    pub fn set_event_mode(&mut self, mode: MouseEventMode) {
        if self.event != mode {
            self.last_cell = None;
        }
        self.event = mode;
    }

    #[inline]
    pub fn format(&self) -> MouseFormat {
        self.format
    }

    #[inline]
    pub fn set_format(&mut self, format: MouseFormat) {
        if self.format != format {
            self.last_cell = None;
        }
        self.format = format;
    }

    #[inline]
    pub fn size(&self) -> MouseEncoderSize {
        self.size
    }

    /// Returns `false` if `cell_width == 0 || cell_height == 0`.
    pub fn set_size(&mut self, size: MouseEncoderSize) -> bool {
        if size.cell_width == 0 || size.cell_height == 0 {
            return false;
        }
        if self.size != size {
            self.last_cell = None;
        }
        self.size = size;
        true
    }

    #[inline]
    pub fn any_button_pressed(&self) -> bool {
        self.any_button_pressed
    }

    #[inline]
    pub fn set_any_button_pressed(&mut self, pressed: bool) {
        self.any_button_pressed = pressed;
    }

    #[inline]
    pub fn track_last_cell(&self) -> bool {
        self.track_last_cell
    }

    #[inline]
    pub fn set_track_last_cell(&mut self, track: bool) {
        self.track_last_cell = track;
        if !track {
            self.last_cell = None;
        }
    }

    /// Synchronize mouse tracking mode and format from a [`Terminal`].
    /// Preserves motion deduplication state when neither mode nor format changed.
    pub fn set_from_terminal(&mut self, term: &Terminal) {
        let ev = term.mouse_event_mode();
        let fmt = term.mouse_format();
        if self.event != ev || self.format != fmt {
            self.last_cell = None;
        }
        self.event = ev;
        self.format = fmt;
    }

    /// Reset internal motion deduplication state.
    #[inline]
    pub fn reset(&mut self) {
        self.last_cell = None;
    }

    /// Save / restore dedupe snapshot (used by C ABI when output buffer is too small).
    #[inline]
    pub fn last_cell_snapshot(&self) -> Option<(u16, u16)> {
        self.last_cell
    }

    #[inline]
    pub fn restore_last_cell(&mut self, snap: Option<(u16, u16)>) {
        self.last_cell = snap;
    }

    fn should_report(&self, ev: &MouseEvent) -> bool {
        match self.event {
            MouseEventMode::None => false,
            MouseEventMode::X10 => {
                ev.action == MouseAction::Press
                    && matches!(
                        ev.button,
                        Some(MouseButton::Left | MouseButton::Middle | MouseButton::Right)
                    )
            }
            MouseEventMode::Normal => ev.action != MouseAction::Motion,
            MouseEventMode::Button => ev.button.is_some(),
            MouseEventMode::Any => true,
        }
    }

    fn button_code(&self, ev: &MouseEvent) -> Option<u8> {
        let mut acc: u8 = if let Some(btn) = ev.button {
            if ev.action == MouseAction::Release
                && self.format != MouseFormat::Sgr
                && self.format != MouseFormat::SgrPixels
            {
                3
            } else {
                match btn {
                    MouseButton::Left => 0,
                    MouseButton::Middle => 1,
                    MouseButton::Right => 2,
                    MouseButton::Four => 64,
                    MouseButton::Five => 65,
                    MouseButton::Six => 66,
                    MouseButton::Seven => 67,
                    MouseButton::Eight => 128,
                    MouseButton::Nine => 129,
                    _ => return None,
                }
            }
        } else {
            3
        };

        if self.event != MouseEventMode::X10 {
            if (ev.mods & mod_bits::SHIFT) != 0 {
                acc += 4;
            }
            if (ev.mods & mod_bits::ALT) != 0 {
                acc += 8;
            }
            if (ev.mods & mod_bits::CTRL) != 0 {
                acc += 16;
            }
        }
        if ev.action == MouseAction::Motion {
            acc += 32;
        }
        Some(acc)
    }

    /// Encode `ev` into `out`. May write 0 bytes if the event should not be reported.
    pub fn encode_into(&mut self, ev: &MouseEvent, out: &mut Vec<u8>) {
        if !self.should_report(ev) {
            return;
        }

        if ev.action != MouseAction::Release && self.size.pos_out_of_viewport(ev.pos) {
            let sends_motion = matches!(self.event, MouseEventMode::Button | MouseEventMode::Any);
            if !sends_motion || !self.any_button_pressed {
                return;
            }
        }

        let cell = self.size.pos_to_cell(ev.pos);

        if ev.action == MouseAction::Motion
            && self.format != MouseFormat::SgrPixels
            && self.track_last_cell
            && self.last_cell == Some(cell)
        {
            return;
        }

        if self.track_last_cell {
            self.last_cell = Some(cell);
        }

        let Some(button_code) = self.button_code(ev) else {
            return;
        };

        match self.format {
            MouseFormat::X10 => {
                if cell.0 > 222 || cell.1 > 222 {
                    return;
                }
                out.extend_from_slice(b"\x1b[M");
                out.push(32u8.wrapping_add(button_code));
                out.push(32u8 + (cell.0 as u8) + 1);
                out.push(32u8 + (cell.1 as u8) + 1);
            }
            MouseFormat::Utf8 => {
                out.extend_from_slice(b"\x1b[M");
                let mut tmp = [0u8; 4];
                if let Some(ch) = char::from_u32(32 + u32::from(button_code)) {
                    out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                }
                if let Some(ch) = char::from_u32(u32::from(cell.0) + 33) {
                    out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                }
                if let Some(ch) = char::from_u32(u32::from(cell.1) + 33) {
                    out.extend_from_slice(ch.encode_utf8(&mut tmp).as_bytes());
                }
            }
            MouseFormat::Sgr => {
                let term_ch = if ev.action == MouseAction::Release {
                    'm'
                } else {
                    'M'
                };
                let s = format!(
                    "\x1b[<{};{};{}{}",
                    button_code,
                    cell.0 + 1,
                    cell.1 + 1,
                    term_ch
                );
                out.extend_from_slice(s.as_bytes());
            }
            MouseFormat::Urxvt => {
                let s = format!(
                    "\x1b[{};{};{}M",
                    32 + u32::from(button_code),
                    cell.0 + 1,
                    cell.1 + 1
                );
                out.extend_from_slice(s.as_bytes());
            }
            MouseFormat::SgrPixels => {
                let (px, py) = self.size.pos_to_pixels(ev.pos);
                let term_ch = if ev.action == MouseAction::Release {
                    'm'
                } else {
                    'M'
                };
                let s = format!("\x1b[<{button_code};{px};{py}{term_ch}");
                out.extend_from_slice(s.as_bytes());
            }
        }
    }

    /// Encode `ev` into a newly allocated byte vector.
    pub fn encode(&mut self, ev: &MouseEvent) -> Vec<u8> {
        let mut out = Vec::new();
        self.encode_into(ev, &mut out);
        out
    }
}
