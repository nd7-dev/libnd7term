//! Semantic prompt handling (OSC 133), program status reports (OSC 7501),
//! prompt-jump viewport scrolling, and APC capture/glyph protocol.
//!
//! Translated from Ghostty `src/terminal/{Terminal,PageList}.zig` at tag
//! `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::osc::{Terminator as OscTerminator, base64_decode};

use super::Terminal;
use super::effects::{
    Effects, ProgramStatusKind, ProgramStatusReport, ProgramStatusState, SemanticPromptEvent,
    SemanticPromptKind, SemanticPromptPromptKind,
};
use super::page::{
    CELL_SEMANTIC_INPUT, CELL_SEMANTIC_OUTPUT, CELL_SEMANTIC_PROMPT, PackedRow, ROW_SEMANTIC_NONE,
    ROW_SEMANTIC_PROMPT, ROW_SEMANTIC_PROMPT_CONTINUATION,
};
use super::types::{ScreenId, ViewportState};

impl Terminal {
    #[inline]
    fn row_semantic_prompt_at_screen(&self, screen_y: usize) -> u8 {
        let Some((pidx, ly)) = self.locate_screen_row(screen_y) else {
            return ROW_SEMANTIC_NONE;
        };
        self.pages[pidx]
            .row(ly)
            .map_or(ROW_SEMANTIC_NONE, PackedRow::semantic_prompt)
    }

    pub(super) fn scroll_viewport_prompt(&mut self, delta: isize) {
        if delta == 0 {
            return;
        }
        let sb = self.scrollback_rows();
        let total = self.total_rows;
        let tl = self.viewport_row_offset();
        let mut rem = delta.unsigned_abs();
        let mut found: Option<usize> = None;

        if delta < 0 {
            let mut cur_opt = tl.checked_sub(1);
            while rem > 0 {
                let Some(mut y) = cur_opt else { break };
                let mut hit: Option<usize> = None;
                loop {
                    match self.row_semantic_prompt_at_screen(y) {
                        ROW_SEMANTIC_NONE => {}
                        ROW_SEMANTIC_PROMPT => {
                            cur_opt = y.checked_sub(1);
                            hit = Some(y);
                            break;
                        }
                        _ => {
                            // Prompt continuation: walk up to find prompt start or non-prompt.
                            let mut end = y;
                            let mut resolved = None;
                            while let Some(prior) = end.checked_sub(1) {
                                match self.row_semantic_prompt_at_screen(prior) {
                                    ROW_SEMANTIC_NONE => {
                                        cur_opt = Some(prior);
                                        resolved = Some(end);
                                        break;
                                    }
                                    ROW_SEMANTIC_PROMPT => {
                                        cur_opt = prior.checked_sub(1);
                                        resolved = Some(prior);
                                        break;
                                    }
                                    _ => {
                                        end = prior;
                                    }
                                }
                            }
                            if let Some(r) = resolved {
                                hit = Some(r);
                            } else {
                                cur_opt = None;
                                hit = Some(y);
                            }
                            break;
                        }
                    }
                    let Some(prev) = y.checked_sub(1) else {
                        cur_opt = None;
                        break;
                    };
                    y = prev;
                }
                let Some(p) = hit else { break };
                found = Some(p);
                rem -= 1;
            }
        } else {
            if tl + 1 >= total {
                return;
            }
            let mut adjusted = tl + 1;
            if self.row_semantic_prompt_at_screen(tl) != ROW_SEMANTIC_NONE {
                while self.row_semantic_prompt_at_screen(adjusted)
                    == ROW_SEMANTIC_PROMPT_CONTINUATION
                {
                    if adjusted + 1 < total {
                        adjusted += 1;
                    } else {
                        break;
                    }
                }
            }
            let mut cur_opt = Some(adjusted);
            while rem > 0 {
                let Some(mut y) = cur_opt else { break };
                let mut hit: Option<usize> = None;
                while y < total {
                    match self.row_semantic_prompt_at_screen(y) {
                        ROW_SEMANTIC_NONE => {
                            y += 1;
                        }
                        _ => {
                            let mut next = y + 1;
                            while next < total
                                && self.row_semantic_prompt_at_screen(next)
                                    == ROW_SEMANTIC_PROMPT_CONTINUATION
                            {
                                next += 1;
                            }
                            cur_opt = if next < total { Some(next) } else { None };
                            hit = Some(y);
                            break;
                        }
                    }
                }
                if hit.is_none() {
                    break;
                }
                found = hit;
                rem -= 1;
            }
        }

        if let Some(p) = found {
            if p >= sb {
                self.viewport = ViewportState::Active;
            } else {
                self.viewport = ViewportState::Row(p);
            }
        }
    }

    /// Return whether the cursor is currently at a shell prompt (OSC 133),
    /// matching Ghostty `Terminal.cursorIsAtPrompt`.
    pub fn cursor_is_at_prompt(&self) -> bool {
        if self.active_screen == ScreenId::Alternate {
            return false;
        }
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        if self.pages[pidx]
            .row(ly)
            .is_some_and(|r| r.semantic_prompt() != ROW_SEMANTIC_NONE)
        {
            return true;
        }
        self.cursor_semantic_content != CELL_SEMANTIC_OUTPUT
    }

    fn semantic_prompt_fresh_line(&mut self) {
        let left_margin = if self.cursor_x < self.scrolling_region.left {
            0
        } else {
            self.scrolling_region.left
        };
        if self.cursor_x == left_margin {
            return;
        }
        self.carriage_return();
        self.index();
    }

    fn cursor_set_semantic_prompt(&mut self, kind: u8) {
        self.semantic_prompt_seen = true;
        self.cursor_semantic_content = CELL_SEMANTIC_PROMPT;
        self.cursor_semantic_clear_eol = false;
        let row_marker = match kind {
            b'c' | b's' => ROW_SEMANTIC_PROMPT_CONTINUATION,
            _ => ROW_SEMANTIC_PROMPT,
        };
        let (pidx, ly) = self.locate_active_row(self.cursor_y);
        self.pages[pidx]
            .row_mut(ly)
            .expect("row")
            .set_semantic_prompt(row_marker);
    }

    fn parse_semantic_prompt_kind(opts: &[u8]) -> u8 {
        for part in opts.split(|&b| b == b';') {
            if let Some(val) = part.strip_prefix(b"k=")
                && val.len() == 1
                && matches!(val[0], b'i' | b'r' | b'c' | b's')
            {
                return val[0];
            }
        }
        b'i'
    }

    pub(super) fn parse_semantic_prompt_event(payload: &[u8]) -> Option<SemanticPromptEvent> {
        if payload.is_empty() || (payload.len() > 1 && payload[1] != b';') {
            return None;
        }
        let opts = if payload.len() > 2 {
            &payload[2..]
        } else {
            b""
        };
        let to_prompt_kind = |k: u8| match k {
            b'r' => SemanticPromptPromptKind::Right,
            b'c' => SemanticPromptPromptKind::Continuation,
            b's' => SemanticPromptPromptKind::Secondary,
            _ => SemanticPromptPromptKind::Primary,
        };
        match payload[0] {
            b'L' => None,
            b'A' | b'N' | b'P' => Some(SemanticPromptEvent {
                kind: SemanticPromptKind::PromptStart,
                prompt_kind: to_prompt_kind(Self::parse_semantic_prompt_kind(opts)),
                exit_code: None,
                command: Vec::new(),
                error: Vec::new(),
            }),
            b'B' | b'I' => Some(SemanticPromptEvent {
                kind: SemanticPromptKind::InputStart,
                prompt_kind: SemanticPromptPromptKind::Primary,
                exit_code: None,
                command: Vec::new(),
                error: Vec::new(),
            }),
            b'C' => {
                let mut command = Vec::new();
                for part in opts.split(|&b| b == b';') {
                    if let Some(val) = part.strip_prefix(b"cmdline_url=") {
                        command = Self::url_percent_decode(val);
                        break;
                    }
                    if let Some(val) = part.strip_prefix(b"cmdline=") {
                        command = Self::printf_q_decode(val);
                        break;
                    }
                }
                Some(SemanticPromptEvent {
                    kind: SemanticPromptKind::OutputStart,
                    prompt_kind: SemanticPromptPromptKind::Primary,
                    exit_code: None,
                    command,
                    error: Vec::new(),
                })
            }
            b'D' => {
                let mut parts = opts.split(|&b| b == b';');
                let exit_code = parts
                    .next()
                    .and_then(|first| core::str::from_utf8(first).ok())
                    .and_then(|s| s.parse::<i32>().ok());
                let mut error = Vec::new();
                for part in opts.split(|&b| b == b';') {
                    if let Some(val) = part.strip_prefix(b"err=") {
                        error = val.to_vec();
                        break;
                    }
                }
                Some(SemanticPromptEvent {
                    kind: SemanticPromptKind::CommandEnd,
                    prompt_kind: SemanticPromptPromptKind::Primary,
                    exit_code,
                    command: Vec::new(),
                    error,
                })
            }
            _ => None,
        }
    }

    fn url_percent_decode(input: &[u8]) -> Vec<u8> {
        let hex = |b: u8| -> Option<u8> {
            match b {
                b'0'..=b'9' => Some(b - b'0'),
                b'a'..=b'f' => Some(b - b'a' + 10),
                b'A'..=b'F' => Some(b - b'A' + 10),
                _ => None,
            }
        };
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            if input[i] == b'%'
                && i + 2 < input.len()
                && let (Some(hi), Some(lo)) = (hex(input[i + 1]), hex(input[i + 2]))
            {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
            out.push(input[i]);
            i += 1;
        }
        out
    }

    fn printf_q_decode(input: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(input.len());
        let mut i = 0;
        while i < input.len() {
            if input[i] == b'\\' && i + 1 < input.len() {
                i += 1;
                out.push(input[i]);
            } else {
                out.push(input[i]);
            }
            i += 1;
        }
        out
    }

    fn parse_program_status_report(payload: &[u8]) -> Option<ProgramStatusReport> {
        let mut state: Option<ProgramStatusState> = None;
        let mut kind = ProgramStatusKind::None;
        let mut progress: i8 = -1;
        let mut id = Vec::new();
        let mut app = Vec::new();
        let mut title = Vec::new();
        let mut message = Vec::new();

        for part in payload.split(|&b| b == b':') {
            let Some(eq) = part.iter().position(|&b| b == b'=') else {
                continue;
            };
            let key = &part[..eq];
            let val = &part[eq + 1..];
            match key {
                b"state" => {
                    state = match val {
                        b"idle" => Some(ProgramStatusState::Idle),
                        b"working" => Some(ProgramStatusState::Working),
                        b"done" => Some(ProgramStatusState::Done),
                        b"blocked" => Some(ProgramStatusState::Blocked),
                        b"error" => Some(ProgramStatusState::Error),
                        b"clear" => Some(ProgramStatusState::Clear),
                        _ => return None,
                    };
                }
                b"kind" => {
                    kind = match val {
                        b"permission" => ProgramStatusKind::Permission,
                        b"question" => ProgramStatusKind::Question,
                        b"auth" => ProgramStatusKind::Auth,
                        b"" => ProgramStatusKind::None,
                        _ => continue,
                    };
                }
                b"progress" => {
                    if let Ok(s) = core::str::from_utf8(val)
                        && let Ok(v) = s.parse::<u8>()
                    {
                        progress = v.min(100) as i8;
                    }
                }
                b"id" => id = val.to_vec(),
                b"app" => app = val.to_vec(),
                b"title" => {
                    if let Some(dec) = base64_decode(val) {
                        title = dec;
                    }
                }
                b"msg" => {
                    if let Some(dec) = base64_decode(val) {
                        message = dec;
                    }
                }
                _ => {}
            }
        }
        Some(ProgramStatusReport {
            state: state?,
            kind,
            progress,
            id,
            app,
            title,
            message,
        })
    }

    pub(super) fn handle_program_status(
        &self,
        payload: &[u8],
        terminator: OscTerminator,
        effects: &mut dyn Effects,
    ) {
        if payload == b"?" {
            if effects.has_program_status() && effects.has_write_pty() {
                let mut reply =
                    b"\x1b]7501;?:states=idle,working,done,blocked,error:kinds=permission,question,auth"
                        .to_vec();
                reply.extend_from_slice(terminator.as_bytes());
                effects.write_pty(&reply);
            }
            return;
        }
        if !effects.has_program_status() {
            return;
        }
        if let Some(report) = Self::parse_program_status_report(payload) {
            effects.program_status(&report);
        }
    }

    pub(super) fn apc_start(&mut self) {
        self.apc_active = true;
        self.apc_buf.clear();
        self.apc_truncated = false;
    }

    pub(super) fn apc_put(&mut self, byte: u8) {
        if !self.apc_active {
            return;
        }
        let cap = self
            .unknown_max_bytes
            .max(if self.glyph_protocol { 4096 } else { 0 });
        if cap == 0 {
            return;
        }
        if self.apc_buf.len() < cap {
            self.apc_buf.push(byte);
        } else {
            self.apc_truncated = true;
        }
    }

    pub(super) fn apc_cancel(&mut self) {
        self.apc_active = false;
        self.apc_buf.clear();
        self.apc_truncated = false;
    }

    pub(super) fn apc_end(&mut self, effects: Option<&mut dyn Effects>) {
        if !self.apc_active {
            return;
        }
        self.apc_active = false;
        let buf = core::mem::take(&mut self.apc_buf);
        let truncated = core::mem::take(&mut self.apc_truncated);

        // Glyph protocol (`25a1;...`) when explicitly enabled.
        if self.glyph_protocol
            && let Some(rest) = buf.strip_prefix(b"25a1;")
        {
            if let Some(after_r) = rest.strip_prefix(b"r;") {
                let mut parts = after_r.split(|&b| b == b';');
                if let Some(cp_kv) = parts.next()
                    && let Some(hex) = cp_kv.strip_prefix(b"cp=")
                    && let Ok(hex_str) = core::str::from_utf8(hex)
                    && let Ok(cp) = u32::from_str_radix(hex_str, 16)
                {
                    self.glyph_glossary.insert(cp);
                    if let Some(eff) = effects
                        && eff.has_write_pty()
                    {
                        let reply = format!("\x1b_25a1;r;cp={hex_str};status=0\x1b\\");
                        eff.write_pty(reply.as_bytes());
                    }
                }
            } else if let Some(after_q) = rest.strip_prefix(b"q;")
                && let Some(hex) = after_q.strip_prefix(b"cp=")
                && let Ok(hex_str) = core::str::from_utf8(hex)
                && let Ok(cp) = u32::from_str_radix(hex_str, 16)
                && let Some(eff) = effects
                && eff.has_write_pty()
            {
                let status = if self.glyph_glossary.contains(&cp) {
                    "glossary"
                } else {
                    ""
                };
                let reply = format!("\x1b_25a1;q;cp={hex_str};status={status}\x1b\\");
                eff.write_pty(reply.as_bytes());
            }
            return;
        }

        if self.unknown_max_bytes > 0
            && let Some(eff) = effects
        {
            let trunc = truncated || buf.len() > self.unknown_max_bytes;
            let slice = &buf[..buf.len().min(self.unknown_max_bytes)];
            eff.unknown_apc(slice, trunc);
        }
    }

    /// Apply an OSC 133 semantic prompt command payload (translated from Ghostty
    /// `Terminal.semanticPrompt`, `Terminal.zig:2788-2914`).
    pub(super) fn semantic_prompt(&mut self, payload: &[u8]) {
        if payload.is_empty() {
            return;
        }
        if payload.len() > 1 && payload[1] != b';' {
            return;
        }
        let opts = if payload.len() > 2 {
            &payload[2..]
        } else {
            b""
        };
        match payload[0] {
            b'L' => self.semantic_prompt_fresh_line(),
            b'A' | b'N' => {
                self.semantic_prompt_fresh_line();
                if self.cursor_x == 0 {
                    let (pidx, ly) = self.locate_active_row(self.cursor_y);
                    let is_cont = self.pages[pidx]
                        .row(ly)
                        .is_some_and(PackedRow::wrap_continuation);
                    if is_cont {
                        self.row_clear_wrap_continuation(self.cursor_y);
                        let cur_screen = self.scrollback_rows() + usize::from(self.cursor_y);
                        if let Some(prev) = cur_screen.checked_sub(1) {
                            self.row_clear_wrap_screen(prev);
                        }
                    }
                }
                let kind = Self::parse_semantic_prompt_kind(opts);
                self.cursor_set_semantic_prompt(kind);
            }
            b'P' => {
                let kind = Self::parse_semantic_prompt_kind(opts);
                self.cursor_set_semantic_prompt(kind);
            }
            b'B' => {
                self.semantic_prompt_seen = true;
                self.cursor_semantic_content = CELL_SEMANTIC_INPUT;
                self.cursor_semantic_clear_eol = false;
            }
            b'I' => {
                self.semantic_prompt_seen = true;
                self.cursor_semantic_content = CELL_SEMANTIC_INPUT;
                self.cursor_semantic_clear_eol = true;
            }
            b'C' => {
                self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
                self.cursor_semantic_clear_eol = false;
                if self.cursor_x == 0 {
                    let (pidx, ly) = self.locate_active_row(self.cursor_y);
                    let row = self.pages[pidx].row_mut(ly).expect("row");
                    if row.semantic_prompt() != ROW_SEMANTIC_NONE {
                        row.set_semantic_prompt(ROW_SEMANTIC_NONE);
                    }
                }
            }
            b'D' => {
                self.cursor_semantic_content = CELL_SEMANTIC_OUTPUT;
                self.cursor_semantic_clear_eol = false;
            }
            _ => {}
        }
    }
}
