//! Table-driven DEC/ANSI VT escape sequence parser.
//!
//! Translated from Ghostty's `src/terminal/Parser.zig` and
//! `src/terminal/parse_table.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT), based on
//! Paul Williams' vt100.net state machine with `:` SGR sub-parameter support.
//! See `THIRD_PARTY_NOTICES`.

/// Maximum number of intermediate bytes collected in an ESC/CSI/DCS sequence.
pub const MAX_INTERMEDIATES: usize = 4;

/// Maximum number of CSI/DCS parameters (`u16` values).
/// Matches Ghostty's `Parser.MAX_PARAMS = 24`.
pub const MAX_PARAMS: usize = 24;

/// Hard cap on inline OSC payload bytes for the S1 prototype.
pub const MAX_OSC_LEN: usize = 2048;

/// Hard cap on DCS passthrough payload bytes (1 MiB, matching Ghostty `dcs.zig`).
pub const MAX_DCS_LEN: usize = 1024 * 1024;

/// Parser states matching Paul Williams' vt100.net DEC/ANSI state machine.
#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ground = 0,
    Escape = 1,
    EscapeIntermediate = 2,
    CsiEntry = 3,
    CsiIntermediate = 4,
    CsiParam = 5,
    CsiIgnore = 6,
    DcsEntry = 7,
    DcsParam = 8,
    DcsIntermediate = 9,
    DcsPassthrough = 10,
    DcsIgnore = 11,
    OscString = 12,
    SosPmApcString = 13,
}

const NUM_STATES: usize = 14;

#[repr(u8)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TransitionAction {
    None = 0,
    Ignore = 1,
    Print = 2,
    Execute = 3,
    Collect = 4,
    Param = 5,
    EscDispatch = 6,
    CsiDispatch = 7,
    Put = 8,
    OscPut = 9,
    ApcPut = 10,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Transition {
    state: State,
    action: TransitionAction,
}

const fn set_single(
    table: &mut [[Transition; 256]; NUM_STATES],
    byte: u8,
    from: State,
    to: State,
    action: TransitionAction,
) {
    table[from as usize][byte as usize] = Transition { state: to, action };
}

const fn set_range(
    table: &mut [[Transition; 256]; NUM_STATES],
    from_byte: u8,
    to_byte: u8,
    from: State,
    to: State,
    action: TransitionAction,
) {
    let mut b = from_byte as usize;
    let end = to_byte as usize;
    while b <= end {
        table[from as usize][b] = Transition { state: to, action };
        b += 1;
    }
}

const fn build_table() -> [[Transition; 256]; NUM_STATES] {
    let mut t = [[Transition {
        state: State::Ground,
        action: TransitionAction::None,
    }; 256]; NUM_STATES];

    let all_states = [
        State::Ground,
        State::Escape,
        State::EscapeIntermediate,
        State::CsiEntry,
        State::CsiIntermediate,
        State::CsiParam,
        State::CsiIgnore,
        State::DcsEntry,
        State::DcsParam,
        State::DcsIntermediate,
        State::DcsPassthrough,
        State::DcsIgnore,
        State::OscString,
        State::SosPmApcString,
    ];

    // Default: stay in same state with None, then apply anywhere transitions.
    let mut s_idx = 0;
    while s_idx < NUM_STATES {
        let s = all_states[s_idx];
        set_range(&mut t, 0x00, 0xFF, s, s, TransitionAction::None);

        // Anywhere => Ground
        set_single(&mut t, 0x18, s, State::Ground, TransitionAction::Execute);
        set_single(&mut t, 0x1A, s, State::Ground, TransitionAction::Execute);
        set_range(
            &mut t,
            0x80,
            0x8F,
            s,
            State::Ground,
            TransitionAction::Execute,
        );
        set_range(
            &mut t,
            0x91,
            0x97,
            s,
            State::Ground,
            TransitionAction::Execute,
        );
        set_single(&mut t, 0x99, s, State::Ground, TransitionAction::Execute);
        set_single(&mut t, 0x9A, s, State::Ground, TransitionAction::Execute);
        set_single(&mut t, 0x9C, s, State::Ground, TransitionAction::None);

        // Anywhere => Escape
        set_single(&mut t, 0x1B, s, State::Escape, TransitionAction::None);

        // Anywhere => SosPmApcString
        set_single(
            &mut t,
            0x98,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );
        set_single(
            &mut t,
            0x9E,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );
        set_single(
            &mut t,
            0x9F,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );

        // Anywhere => CsiEntry / DcsEntry / OscString
        set_single(&mut t, 0x9B, s, State::CsiEntry, TransitionAction::None);
        set_single(&mut t, 0x90, s, State::DcsEntry, TransitionAction::None);
        set_single(&mut t, 0x9D, s, State::OscString, TransitionAction::None);

        s_idx += 1;
    }

    // Ground
    {
        let s = State::Ground;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x20, 0x7F, s, s, TransitionAction::Print);
    }

    // Escape
    {
        let s = State::Escape;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x20,
            0x2F,
            s,
            State::EscapeIntermediate,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x30,
            0x4F,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        set_single(&mut t, 0x50, s, State::DcsEntry, TransitionAction::None);
        set_range(
            &mut t,
            0x51,
            0x57,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        set_single(
            &mut t,
            0x58,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );
        set_single(
            &mut t,
            0x59,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        set_single(
            &mut t,
            0x5A,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        set_single(&mut t, 0x5B, s, State::CsiEntry, TransitionAction::None);
        set_single(
            &mut t,
            0x5C,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
        set_single(&mut t, 0x5D, s, State::OscString, TransitionAction::None);
        set_single(
            &mut t,
            0x5E,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );
        set_single(
            &mut t,
            0x5F,
            s,
            State::SosPmApcString,
            TransitionAction::None,
        );
        set_range(
            &mut t,
            0x60,
            0x7E,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
    }

    // EscapeIntermediate
    {
        let s = State::EscapeIntermediate;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x20, 0x2F, s, s, TransitionAction::Collect);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);
        set_range(
            &mut t,
            0x30,
            0x7E,
            s,
            State::Ground,
            TransitionAction::EscDispatch,
        );
    }

    // SosPmApcString
    {
        let s = State::SosPmApcString;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::ApcPut);
        set_single(&mut t, 0x19, s, s, TransitionAction::ApcPut);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::ApcPut);
        set_range(&mut t, 0x20, 0x7F, s, s, TransitionAction::ApcPut);
    }

    // CsiEntry
    {
        let s = State::CsiEntry;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x20,
            0x2F,
            s,
            State::CsiIntermediate,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x30,
            0x39,
            s,
            State::CsiParam,
            TransitionAction::Param,
        );
        set_single(&mut t, 0x3A, s, State::CsiIgnore, TransitionAction::None);
        set_single(&mut t, 0x3B, s, State::CsiParam, TransitionAction::Param);
        set_range(
            &mut t,
            0x3C,
            0x3F,
            s,
            State::CsiParam,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
    }

    // CsiParam (modified from vt100.net to accept `:` for SGR sub-parameters)
    {
        let s = State::CsiParam;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x30, 0x39, s, s, TransitionAction::Param);
        set_single(&mut t, 0x3A, s, s, TransitionAction::Param);
        set_single(&mut t, 0x3B, s, s, TransitionAction::Param);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x20,
            0x2F,
            s,
            State::CsiIntermediate,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x3C,
            0x3F,
            s,
            State::CsiIgnore,
            TransitionAction::None,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
    }

    // CsiIntermediate
    {
        let s = State::CsiIntermediate;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x20, 0x2F, s, s, TransitionAction::Collect);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x30,
            0x3F,
            s,
            State::CsiIgnore,
            TransitionAction::None,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::Ground,
            TransitionAction::CsiDispatch,
        );
    }

    // CsiIgnore
    {
        let s = State::CsiIgnore;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Execute);
        set_single(&mut t, 0x19, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Execute);
        set_range(&mut t, 0x20, 0x3F, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x40, 0x7E, s, State::Ground, TransitionAction::None);
    }

    // DcsEntry
    {
        let s = State::DcsEntry;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x19, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x20,
            0x2F,
            s,
            State::DcsIntermediate,
            TransitionAction::Collect,
        );
        set_single(&mut t, 0x3A, s, State::DcsIgnore, TransitionAction::None);
        set_range(
            &mut t,
            0x30,
            0x39,
            s,
            State::DcsParam,
            TransitionAction::Param,
        );
        set_single(&mut t, 0x3B, s, State::DcsParam, TransitionAction::Param);
        set_range(
            &mut t,
            0x3C,
            0x3F,
            s,
            State::DcsParam,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    // DcsParam
    {
        let s = State::DcsParam;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x19, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x30, 0x39, s, s, TransitionAction::Param);
        set_single(&mut t, 0x3B, s, s, TransitionAction::Param);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_single(&mut t, 0x3A, s, State::DcsIgnore, TransitionAction::None);
        set_range(
            &mut t,
            0x3C,
            0x3F,
            s,
            State::DcsIgnore,
            TransitionAction::None,
        );
        set_range(
            &mut t,
            0x20,
            0x2F,
            s,
            State::DcsIntermediate,
            TransitionAction::Collect,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    // DcsIntermediate
    {
        let s = State::DcsIntermediate;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x19, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x20, 0x2F, s, s, TransitionAction::Collect);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);

        set_range(
            &mut t,
            0x30,
            0x3F,
            s,
            State::DcsIgnore,
            TransitionAction::None,
        );
        set_range(
            &mut t,
            0x40,
            0x7E,
            s,
            State::DcsPassthrough,
            TransitionAction::None,
        );
    }

    // DcsPassthrough (high bytes 0x80..=0xFF are payload data, matching Ghostty)
    {
        let s = State::DcsPassthrough;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Put);
        set_single(&mut t, 0x19, s, s, TransitionAction::Put);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Put);
        set_range(&mut t, 0x20, 0x7E, s, s, TransitionAction::Put);
        set_single(&mut t, 0x7F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x80, 0xFF, s, s, TransitionAction::Put);
    }

    // DcsIgnore (high bytes 0x80..=0xFF are ignored payload data, matching Ghostty)
    {
        let s = State::DcsIgnore;
        set_range(&mut t, 0x00, 0x17, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x19, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x20, 0x7F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x80, 0xFF, s, s, TransitionAction::Ignore);
    }

    // OscString (high bytes 0x80..=0xFF are payload data; BEL terminates)
    {
        let s = State::OscString;
        set_range(&mut t, 0x00, 0x06, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x07, s, State::Ground, TransitionAction::None);
        set_range(&mut t, 0x08, 0x17, s, s, TransitionAction::Ignore);
        set_single(&mut t, 0x19, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x1C, 0x1F, s, s, TransitionAction::Ignore);
        set_range(&mut t, 0x20, 0xFF, s, s, TransitionAction::OscPut);
    }

    t
}

static TABLE: [[Transition; 256]; NUM_STATES] = build_table();

/// Parsed CSI sequence borrowed from the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Csi<'a> {
    pub intermediates: &'a [u8],
    pub params: &'a [u16],
    /// Bit `i` is `1` if the separator after `params[i]` was `:`, else `;`.
    pub params_sep: u32,
    pub final_byte: u8,
}

impl Csi<'_> {
    /// Returns true if the separator immediately following `params[idx]` was `:`.
    #[inline]
    pub fn is_colon_after(&self, idx: usize) -> bool {
        idx < MAX_PARAMS && ((self.params_sep >> idx) & 1) != 0
    }
}

/// Parsed ESC sequence borrowed from the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Esc<'a> {
    pub intermediates: &'a [u8],
    pub final_byte: u8,
}

/// Parsed DCS header borrowed from the parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Dcs<'a> {
    pub intermediates: &'a [u8],
    pub params: &'a [u16],
    pub final_byte: u8,
}

/// Low-level parser actions emitted to a callback.
pub trait ParserSink {
    fn print(&mut self, byte: u8);
    fn execute(&mut self, byte: u8);
    fn csi_dispatch(&mut self, csi: Csi<'_>);
    fn esc_dispatch(&mut self, esc: Esc<'_>);
    fn osc_start(&mut self) {}
    fn osc_put(&mut self, _byte: u8) {}
    fn osc_end(&mut self, _terminator: u8) {}
    fn osc_dispatch(&mut self, data: &[u8], truncated: bool, terminator: u8);
    fn dcs_hook(&mut self, dcs: Dcs<'_>);
    fn dcs_put(&mut self, byte: u8);
    fn dcs_unhook(&mut self);
    fn apc_start(&mut self);
    fn apc_put(&mut self, byte: u8);
    fn apc_end(&mut self);
    fn apc_cancel(&mut self) {}
}

/// Table-driven VT escape sequence parser with bounded fixed-capacity state.
pub struct Parser {
    state: State,
    intermediates: [u8; MAX_INTERMEDIATES],
    intermediates_len: u8,
    params: [u16; MAX_PARAMS],
    params_sep: u32,
    params_len: u8,
    param_acc: u16,
    param_acc_has_digits: bool,
    osc_buf: [u8; MAX_OSC_LEN],
    osc_len: usize,
    osc_truncated: bool,
    dcs_bytes: usize,
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Parser {
    /// Create a new parser in the `Ground` state.
    pub fn new() -> Self {
        Self {
            state: State::Ground,
            intermediates: [0; MAX_INTERMEDIATES],
            intermediates_len: 0,
            params: [0; MAX_PARAMS],
            params_sep: 0,
            params_len: 0,
            param_acc: 0,
            param_acc_has_digits: false,
            osc_buf: [0; MAX_OSC_LEN],
            osc_len: 0,
            osc_truncated: false,
            dcs_bytes: 0,
        }
    }

    /// Return the current parser state.
    #[inline]
    pub fn state(&self) -> State {
        self.state
    }

    /// Returns true when the parser is in `State::Ground`.
    #[inline]
    pub fn is_ground(&self) -> bool {
        self.state == State::Ground
    }

    /// Clear intermediate and parameter buffers on entry to Escape/CSI/DCS.
    #[inline]
    fn clear(&mut self) {
        self.intermediates_len = 0;
        self.params_len = 0;
        self.params_sep = 0;
        self.param_acc = 0;
        self.param_acc_has_digits = false;
    }

    /// Feed a single byte into the state machine, invoking `sink` in
    /// exit -> transition -> entry order.
    #[inline]
    pub fn advance(&mut self, byte: u8, sink: &mut impl ParserSink) {
        let effect = TABLE[self.state as usize][byte as usize];
        let prev = self.state;
        let next = effect.state;

        // 1. Exit action
        if prev != next {
            match prev {
                State::OscString => {
                    sink.osc_end(byte);
                    // CAN (0x18) and SUB (0x1A) cancel OSC rather than dispatching.
                    if byte != 0x18 && byte != 0x1A {
                        sink.osc_dispatch(&self.osc_buf[..self.osc_len], self.osc_truncated, byte);
                    }
                }
                State::DcsPassthrough => sink.dcs_unhook(),
                State::SosPmApcString => {
                    if byte == 0x18 || byte == 0x1A {
                        sink.apc_cancel();
                    }
                    sink.apc_end();
                }
                _ => {}
            }
        }

        // 2. Transition action
        match effect.action {
            TransitionAction::None | TransitionAction::Ignore => {}
            TransitionAction::Print => sink.print(byte),
            TransitionAction::Execute => sink.execute(byte),
            TransitionAction::Collect => {
                let idx = self.intermediates_len as usize;
                if idx < MAX_INTERMEDIATES {
                    self.intermediates[idx] = byte;
                    self.intermediates_len += 1;
                }
            }
            TransitionAction::Param => match byte {
                b'0'..=b'9' => {
                    if (self.params_len as usize) < MAX_PARAMS {
                        self.param_acc = self
                            .param_acc
                            .saturating_mul(10)
                            .saturating_add((byte - b'0') as u16);
                        self.param_acc_has_digits = true;
                    }
                }
                b';' | b':' => {
                    let idx = self.params_len as usize;
                    if idx < MAX_PARAMS {
                        self.params[idx] = self.param_acc;
                        if byte == b':' {
                            self.params_sep |= 1u32 << idx;
                        }
                        self.params_len += 1;
                        self.param_acc = 0;
                        self.param_acc_has_digits = false;
                    }
                }
                _ => {}
            },
            TransitionAction::EscDispatch => {
                let esc = Esc {
                    intermediates: &self.intermediates[..self.intermediates_len as usize],
                    final_byte: byte,
                };
                sink.esc_dispatch(esc);
            }
            TransitionAction::CsiDispatch => {
                // Match Ghostty (`Parser.zig`): ignore CSI when parameter count reaches MAX_PARAMS,
                // or when colon sub-parameter separators are used on a non-'m' final byte.
                if (self.params_len as usize) < MAX_PARAMS && (byte == b'm' || self.params_sep == 0)
                {
                    if self.param_acc_has_digits || self.params_len > 0 {
                        let idx = self.params_len as usize;
                        self.params[idx] = self.param_acc;
                        self.params_len += 1;
                    }
                    let csi = Csi {
                        intermediates: &self.intermediates[..self.intermediates_len as usize],
                        params: &self.params[..self.params_len as usize],
                        params_sep: self.params_sep,
                        final_byte: byte,
                    };
                    sink.csi_dispatch(csi);
                }
            }
            TransitionAction::Put => {
                if self.dcs_bytes < MAX_DCS_LEN {
                    self.dcs_bytes += 1;
                    sink.dcs_put(byte);
                }
            }
            TransitionAction::OscPut => {
                sink.osc_put(byte);
                if self.osc_len < MAX_OSC_LEN {
                    self.osc_buf[self.osc_len] = byte;
                    self.osc_len += 1;
                } else {
                    self.osc_truncated = true;
                }
            }
            TransitionAction::ApcPut => sink.apc_put(byte),
        }

        // 3. Entry action
        if prev != next {
            match next {
                State::Escape | State::DcsEntry | State::CsiEntry => self.clear(),
                State::OscString => {
                    self.osc_len = 0;
                    self.osc_truncated = false;
                    sink.osc_start();
                }
                State::DcsPassthrough => {
                    self.dcs_bytes = 0;
                    if (self.params_len as usize) < MAX_PARAMS {
                        if self.param_acc_has_digits || self.params_len > 0 {
                            let idx = self.params_len as usize;
                            self.params[idx] = self.param_acc;
                            self.params_len += 1;
                        }
                        let dcs = Dcs {
                            intermediates: &self.intermediates[..self.intermediates_len as usize],
                            params: &self.params[..self.params_len as usize],
                            final_byte: byte,
                        };
                        sink.dcs_hook(dcs);
                    }
                }
                State::SosPmApcString => sink.apc_start(),
                _ => {}
            }
        }

        self.state = next;
    }

    /// Bulk-append OSC payload bytes (`>= 0x20`) into the bounded inline buffer
    /// while the parser is in `State::OscString`.
    #[inline]
    pub(crate) fn osc_put_slice(&mut self, bytes: &[u8]) {
        debug_assert_eq!(self.state, State::OscString);
        let avail = MAX_OSC_LEN.saturating_sub(self.osc_len);
        if bytes.len() <= avail {
            self.osc_buf[self.osc_len..self.osc_len + bytes.len()].copy_from_slice(bytes);
            self.osc_len += bytes.len();
        } else {
            if avail > 0 {
                self.osc_buf[self.osc_len..MAX_OSC_LEN].copy_from_slice(&bytes[..avail]);
                self.osc_len = MAX_OSC_LEN;
            }
            self.osc_truncated = true;
        }
    }

    /// Feed a byte slice through the parser.
    pub fn advance_slice(&mut self, bytes: &[u8], sink: &mut impl ParserSink) {
        for &b in bytes {
            self.advance(b, sink);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct RecordSink {
        prints: Vec<u8>,
        execs: Vec<u8>,
        csis: Vec<(Vec<u8>, Vec<u16>, u32, u8)>,
        escs: Vec<(Vec<u8>, u8)>,
        oscs: Vec<(Vec<u8>, bool, u8)>,
        dcs_hooks: Vec<(Vec<u8>, Vec<u16>, u8)>,
        dcs_data: Vec<u8>,
        dcs_unhooks: usize,
        apc_starts: usize,
        apc_data: Vec<u8>,
        apc_ends: usize,
    }

    impl ParserSink for RecordSink {
        fn print(&mut self, byte: u8) {
            self.prints.push(byte);
        }
        fn execute(&mut self, byte: u8) {
            self.execs.push(byte);
        }
        fn csi_dispatch(&mut self, csi: Csi<'_>) {
            self.csis.push((
                csi.intermediates.to_vec(),
                csi.params.to_vec(),
                csi.params_sep,
                csi.final_byte,
            ));
        }
        fn esc_dispatch(&mut self, esc: Esc<'_>) {
            self.escs.push((esc.intermediates.to_vec(), esc.final_byte));
        }
        fn osc_dispatch(&mut self, data: &[u8], truncated: bool, terminator: u8) {
            self.oscs.push((data.to_vec(), truncated, terminator));
        }
        fn dcs_hook(&mut self, dcs: Dcs<'_>) {
            self.dcs_hooks.push((
                dcs.intermediates.to_vec(),
                dcs.params.to_vec(),
                dcs.final_byte,
            ));
        }
        fn dcs_put(&mut self, byte: u8) {
            self.dcs_data.push(byte);
        }
        fn dcs_unhook(&mut self) {
            self.dcs_unhooks += 1;
        }
        fn apc_start(&mut self) {
            self.apc_starts += 1;
        }
        fn apc_put(&mut self, byte: u8) {
            self.apc_data.push(byte);
        }
        fn apc_end(&mut self) {
            self.apc_ends += 1;
        }
    }

    #[test]
    fn parses_csi_with_colon_subparams() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        p.advance_slice(b"\x1b[4:3;38:2::255:128:0m", &mut s);
        assert_eq!(s.csis.len(), 1);
        let (inter, params, sep, fin) = &s.csis[0];
        assert!(inter.is_empty());
        assert_eq!(params, &[4, 3, 38, 2, 0, 255, 128, 0]);
        assert_eq!(*fin, b'm');
        // Colons after indices 0, 2, 3, 4, 5, 6; semicolon after index 1.
        assert_eq!(
            *sep,
            (1 << 0) | (1 << 2) | (1 << 3) | (1 << 4) | (1 << 5) | (1 << 6)
        );
    }

    #[test]
    fn caps_params_and_intermediates() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        // Exactly MAX_PARAMS dispatches cleanly.
        let mut exact = b"\x1b[".to_vec();
        for i in 0..MAX_PARAMS as u16 {
            if i > 0 {
                exact.push(b';');
            }
            exact.extend_from_slice(i.to_string().as_bytes());
        }
        exact.push(b'm');
        p.advance_slice(&exact, &mut s);
        assert_eq!(s.csis.len(), 1);
        assert_eq!(s.csis[0].1.len(), MAX_PARAMS);

        // Exceeding MAX_PARAMS drops the CSI dispatch (matching Ghostty's Parser.zig).
        let mut seq = b"\x1b[".to_vec();
        for i in 0..40u16 {
            if i > 0 {
                seq.push(b';');
            }
            seq.extend_from_slice(i.to_string().as_bytes());
        }
        seq.push(b'm');
        p.advance_slice(&seq, &mut s);
        assert_eq!(s.csis.len(), 1);

        // Intermediates capped at MAX_INTERMEDIATES
        p.advance_slice(b"\x1b !\"#$%&0", &mut s);
        assert_eq!(s.escs.len(), 1);
        assert_eq!(s.escs[0].0.len(), MAX_INTERMEDIATES);
        assert_eq!(s.escs[0].1, b'0');
    }

    #[test]
    fn parses_osc_and_truncates_beyond_cap() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        p.advance_slice(b"\x1b]2;hello\x07", &mut s);
        assert_eq!(s.oscs.len(), 1);
        assert_eq!(s.oscs[0], (b"2;hello".to_vec(), false, 0x07));

        // Oversized OSC is bounded and marked truncated.
        let mut big = b"\x1b]2;".to_vec();
        big.extend(std::iter::repeat_n(b'a', MAX_OSC_LEN + 500));
        big.extend_from_slice(b"\x1b\\");
        p.advance_slice(&big, &mut s);
        assert_eq!(s.oscs.len(), 2);
        assert_eq!(s.oscs[1].0.len(), MAX_OSC_LEN);
        assert!(s.oscs[1].1);
        assert_eq!(s.oscs[1].2, 0x1B);
    }

    #[test]
    fn osc_cancelled_by_can_does_not_dispatch() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        p.advance_slice(b"\x1b]2;aborted\x18", &mut s);
        assert!(s.oscs.is_empty());
        assert_eq!(s.execs, vec![0x18]);
        assert!(p.is_ground());
    }

    #[test]
    fn dcs_passthrough_preserves_utf8_high_bytes() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        // UTF-8 "Ü" is 0xC3 0x9C (0x9C must NOT terminate DCS passthrough!).
        p.advance_slice(b"\x1bP+q\xC3\x9C\x1b\\", &mut s);
        assert_eq!(s.dcs_hooks.len(), 1);
        assert_eq!(s.dcs_hooks[0], (vec![b'+'], vec![], b'q'));
        assert_eq!(s.dcs_data, vec![0xC3, 0x9C]);
        assert_eq!(s.dcs_unhooks, 1);
    }

    #[test]
    fn csi_entry_colon_enters_ignore() {
        let mut p = Parser::new();
        let mut s = RecordSink::default();
        p.advance_slice(b"\x1b[:1m", &mut s);
        assert!(s.csis.is_empty());
        assert!(p.is_ground());
    }
}
