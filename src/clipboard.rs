//! Clipboard protocol types, strict RFC 4648 base64, and Kitty OSC 5522 state machine.
//!
//! Translated from Ghostty's `src/terminal/clipboard.zig`,
//! `src/terminal/kitty/clipboard*.zig`, and `src/simd/base64.zig` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use crate::osc::Terminator;

/// Default maximum total decoded bytes accumulated by one Kitty clipboard write transaction (64 MiB).
pub const KITTY_MAX_WRITE_SIZE: usize = 64 * 1024 * 1024;
/// Maximum sanitized Kitty clipboard transaction ID length.
pub const KITTY_MAX_ID_LEN: usize = 512;
/// Maximum decoded password length.
pub const KITTY_MAX_PW_LEN: usize = 128;
/// Maximum decoded MIME type length.
pub const KITTY_MAX_MIME_LEN: usize = 256;
/// Maximum decoded human-friendly requesting program name length.
pub const KITTY_MAX_NAME_LEN: usize = 256;
/// Maximum distinct MIME representations per write transaction.
pub const KITTY_MAX_WRITE_MIMES: usize = 64;
/// Maximum MIME aliases per write transaction.
pub const KITTY_MAX_WRITE_ALIASES: usize = 64;
/// Maximum raw (pre-base64) bytes per DATA packet in Kitty read responses.
pub const KITTY_READ_CHUNK_SIZE: usize = 4096;
/// Maximum requested MIME types served by a single Kitty read request.
pub const KITTY_MAX_READ_MIMES: usize = 4;
/// Special MIME type requesting the list of available clipboard targets.
pub const KITTY_TARGETS_MIME: &[u8] = b".";

/// Clipboard destination for a read or write request.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ClipboardLocation {
    #[default]
    Standard = 0,
    Selection = 1,
    Primary = 2,
}

impl ClipboardLocation {
    /// Normalize an OSC 52 selection selector byte to a [`ClipboardLocation`].
    #[inline]
    pub const fn from_osc52_kind(kind: u8) -> Self {
        match kind {
            b's' => Self::Selection,
            b'p' => Self::Primary,
            _ => Self::Standard,
        }
    }

    /// OSC 52 selector byte used when encoding read responses.
    #[inline]
    pub const fn osc52_kind(self) -> u8 {
        match self {
            Self::Selection => b's',
            Self::Primary => b'p',
            Self::Standard => b'c',
        }
    }
}

/// Returns true if `mime` names plain text across terminal platforms.
#[inline]
pub fn is_text_mime(mime: &[u8]) -> bool {
    matches!(
        mime,
        b"text/plain" | b"text/plain;charset=utf-8" | b"UTF8_STRING" | b"TEXT" | b"STRING"
    )
}

/// A borrowed MIME representation of clipboard data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClipboardContent<'a> {
    pub mime: &'a [u8],
    pub data: &'a [u8],
}

/// An owned MIME representation of clipboard data (returned by clipboard reads).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnedClipboardContent {
    pub mime: Vec<u8>,
    pub data: Vec<u8>,
}

/// A synchronous request to write or clear clipboard contents.
#[derive(Debug, Clone)]
pub struct ClipboardWriteRequest<'a> {
    pub location: ClipboardLocation,
    pub contents: &'a [ClipboardContent<'a>],
    pub name: &'a [u8],
    pub granted: bool,
    pub can_remember: bool,
}

/// Reply to a [`ClipboardWriteRequest`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClipboardWriteReply {
    Success { remember: bool },
    Denied,
    Unsupported,
    Busy,
    InvalidData,
    IoError,
}

/// A synchronous request to read clipboard contents.
#[derive(Debug, Clone)]
pub struct ClipboardReadRequest<'a> {
    pub location: ClipboardLocation,
    pub mimes: &'a [&'a [u8]],
    pub list: bool,
    pub name: &'a [u8],
    pub granted: bool,
    pub can_remember: bool,
}

/// Reply to a [`ClipboardReadRequest`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClipboardReadReply {
    Success {
        contents: Vec<OwnedClipboardContent>,
        available: Vec<Vec<u8>>,
        remember: bool,
    },
    Denied,
    Unsupported,
    Busy,
    IoError,
}

/// Strict RFC 4648 base64 padding requirement.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Base64Padding {
    Required,
    Optional,
}

#[inline]
const fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

/// Error returned when strict RFC 4648 base64 decoding fails.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Base64Error;

/// Decode strict RFC 4648 standard-alphabet base64 into `out`.
/// Rejects whitespace, non-alphabet characters, misplaced padding, and
/// non-canonical trailing padding bits when padding is invalid.
pub fn base64_decode_strict(
    input: &[u8],
    padding: Base64Padding,
    out: &mut Vec<u8>,
) -> Result<usize, Base64Error> {
    let start_len = out.len();
    if input.is_empty() {
        return Ok(0);
    }

    let mut pad = 0usize;
    if input[input.len() - 1] == b'=' {
        pad += 1;
        if input.len() >= 2 && input[input.len() - 2] == b'=' {
            pad += 1;
        }
    }

    match padding {
        Base64Padding::Required => {
            if !input.len().is_multiple_of(4) {
                return Err(Base64Error);
            }
        }
        Base64Padding::Optional => {
            if pad > 0 {
                if !input.len().is_multiple_of(4) {
                    return Err(Base64Error);
                }
            } else if input.len() % 4 == 1 {
                return Err(Base64Error);
            }
        }
    }

    let body = &input[..input.len() - pad];
    if body.is_empty() {
        return Err(Base64Error);
    }

    let expected = match input.len() % 4 {
        0 => (input.len() / 4) * 3 - pad,
        2 => (input.len() / 4) * 3 + 1,
        3 => (input.len() / 4) * 3 + 2,
        _ => return Err(Base64Error),
    };
    out.reserve(expected);

    let full_groups = body.len() / 4;
    for chunk in body[..full_groups * 4].chunks_exact(4) {
        let (Some(a), Some(b), Some(c), Some(d)) = (
            b64_val(chunk[0]),
            b64_val(chunk[1]),
            b64_val(chunk[2]),
            b64_val(chunk[3]),
        ) else {
            out.truncate(start_len);
            return Err(Base64Error);
        };
        let triple =
            (u32::from(a) << 18) | (u32::from(b) << 12) | (u32::from(c) << 6) | u32::from(d);
        out.push(((triple >> 16) & 0xFF) as u8);
        out.push(((triple >> 8) & 0xFF) as u8);
        out.push((triple & 0xFF) as u8);
    }

    let tail = &body[full_groups * 4..];
    match tail.len() {
        0 => {}
        2 => {
            let (Some(a), Some(b)) = (b64_val(tail[0]), b64_val(tail[1])) else {
                out.truncate(start_len);
                return Err(Base64Error);
            };
            out.push((a << 2) | (b >> 4));
        }
        3 => {
            let (Some(a), Some(b), Some(c)) =
                (b64_val(tail[0]), b64_val(tail[1]), b64_val(tail[2]))
            else {
                out.truncate(start_len);
                return Err(Base64Error);
            };
            out.push((a << 2) | (b >> 4));
            out.push((b << 4) | (c >> 2));
        }
        _ => {
            out.truncate(start_len);
            return Err(Base64Error);
        }
    }

    let written = out.len() - start_len;
    if written != expected {
        out.truncate(start_len);
        return Err(Base64Error);
    }
    Ok(written)
}

/// Encode bytes using standard RFC 4648 base64 with `=` padding, appending to `out`.
pub fn base64_encode_into(input: &[u8], out: &mut Vec<u8>) {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    out.reserve(input.len().div_ceil(3) * 4);
    let mut chunks = input.chunks_exact(3);
    for c in &mut chunks {
        let v = (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2]);
        out.push(TABLE[((v >> 18) & 0x3F) as usize]);
        out.push(TABLE[((v >> 12) & 0x3F) as usize]);
        out.push(TABLE[((v >> 6) & 0x3F) as usize]);
        out.push(TABLE[(v & 0x3F) as usize]);
    }
    match chunks.remainder() {
        [] => {}
        [a] => {
            let v = u32::from(*a) << 16;
            out.push(TABLE[((v >> 18) & 0x3F) as usize]);
            out.push(TABLE[((v >> 12) & 0x3F) as usize]);
            out.push(b'=');
            out.push(b'=');
        }
        [a, b] => {
            let v = (u32::from(*a) << 16) | (u32::from(*b) << 8);
            out.push(TABLE[((v >> 18) & 0x3F) as usize]);
            out.push(TABLE[((v >> 12) & 0x3F) as usize]);
            out.push(TABLE[((v >> 6) & 0x3F) as usize]);
            out.push(b'=');
        }
        _ => unreachable!(),
    }
}

/// Streaming strict RFC 4648 base64 decoder matching Ghostty's `simd.base64.Streaming`.
#[derive(Debug, Default, Clone)]
pub struct Base64Streaming {
    carry: [u8; 4],
    carry_len: usize,
}

impl Base64Streaming {
    #[inline]
    fn valid_partial_char(pos: usize, b: u8) -> bool {
        b64_val(b).is_some() || (pos >= 2 && b == b'=')
    }

    /// Feed a chunk into the stream, appending decoded bytes to `out` and returning
    /// the number of newly decoded bytes.
    pub fn feed(&mut self, input: &[u8], out: &mut Vec<u8>) -> Result<usize, Base64Error> {
        if input.is_empty() {
            return Ok(0);
        }
        let mut rem = input;
        let mut written = 0usize;

        if self.carry_len > 0 {
            let take = (4 - self.carry_len).min(rem.len());
            for (offset, &b) in rem[..take].iter().enumerate() {
                if !Self::valid_partial_char(self.carry_len + offset, b) {
                    return Err(Base64Error);
                }
            }
            self.carry[self.carry_len..self.carry_len + take].copy_from_slice(&rem[..take]);
            self.carry_len += take;
            rem = &rem[take..];
            if self.carry_len < 4 {
                return Ok(0);
            }
            self.carry_len = 0;
            let padded = self.carry[3] == b'=';
            written += base64_decode_strict(&self.carry, Base64Padding::Required, out)?;
            if padded {
                if !rem.is_empty() {
                    return Err(Base64Error);
                }
                return Ok(written);
            }
        }

        let bulk_len = rem.len() - (rem.len() % 4);
        let bulk = &rem[..bulk_len];
        if !bulk.is_empty() {
            written += base64_decode_strict(bulk, Base64Padding::Required, out)?;
            if bulk[bulk.len() - 1] == b'=' {
                if bulk.len() != rem.len() {
                    return Err(Base64Error);
                }
                return Ok(written);
            }
        }

        let tail = &rem[bulk_len..];
        for (pos, &b) in tail.iter().enumerate() {
            if !Self::valid_partial_char(pos, b) {
                return Err(Base64Error);
            }
        }
        self.carry[..tail.len()].copy_from_slice(tail);
        self.carry_len = tail.len();
        Ok(written)
    }

    /// Finish the stream; returns `Err(Base64Error)` if an incomplete group remains.
    pub fn finish(&mut self) -> Result<(), Base64Error> {
        let len = self.carry_len;
        self.carry_len = 0;
        if len != 0 { Err(Base64Error) } else { Ok(()) }
    }
}

/// Kitty OSC 5522 operation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KittyClipboardOp {
    Read,
    Write,
    Wdata,
    Walias,
}

impl KittyClipboardOp {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match bytes {
            b"read" => Some(Self::Read),
            b"write" => Some(Self::Write),
            b"wdata" => Some(Self::Wdata),
            b"walias" => Some(Self::Walias),
            _ => None,
        }
    }

    pub const fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Read => b"read",
            Self::Write => b"write",
            Self::Wdata => b"wdata",
            Self::Walias => b"walias",
        }
    }
}

/// Kitty OSC 5522 response status.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KittyClipboardStatus {
    Ok,
    Data,
    Done,
    Eperm,
    Enosys,
    Ebusy,
    Einval,
    Eio,
    Efbig,
}

impl KittyClipboardStatus {
    pub const fn as_bytes(self) -> &'static [u8] {
        match self {
            Self::Ok => b"OK",
            Self::Data => b"DATA",
            Self::Done => b"DONE",
            Self::Eperm => b"EPERM",
            Self::Enosys => b"ENOSYS",
            Self::Ebusy => b"EBUSY",
            Self::Einval => b"EINVAL",
            Self::Eio => b"EIO",
            Self::Efbig => b"EFBIG",
        }
    }
}

/// Decoded metadata for one OSC 5522 packet.
#[derive(Debug, Clone)]
pub struct KittyMetadata {
    pub op: KittyClipboardOp,
    pub loc: ClipboardLocation,
    pub id: Vec<u8>,
    pub mime: Vec<u8>,
    pub pw: Vec<u8>,
    pub name: Vec<u8>,
}

/// Result of parsing raw OSC 5522 metadata.
#[derive(Debug)]
pub enum KittyMetadataParse {
    /// Syntactically invalid or unrecognized type: drop silently.
    Drop,
    /// Valid syntax & operation, but invalid base64/UTF-8/length in a textual metadata field.
    InvalidValue(KittyClipboardOp),
    /// Successfully decoded metadata.
    Ok(KittyMetadata),
}

struct RawKittyFields<'a> {
    op: Option<&'a [u8]>,
    loc: &'a [u8],
    id: &'a [u8],
    mime: &'a [u8],
    pw: &'a [u8],
    name: &'a [u8],
}

impl<'a> RawKittyFields<'a> {
    fn parse(raw: &'a [u8]) -> Option<Self> {
        let mut res = Self {
            op: None,
            loc: b"",
            id: b"",
            mime: b"",
            pw: b"",
            name: b"",
        };
        for record in raw.split(|&b| b == b':') {
            let eq = record.iter().position(|&b| b == b'=')?;
            let key = &record[..eq];
            let val = &record[eq + 1..];
            match key {
                b"type" => res.op = Some(val),
                b"loc" => res.loc = val,
                b"id" => res.id = val,
                b"mime" => res.mime = val,
                b"pw" => res.pw = val,
                b"name" => res.name = val,
                _ => {}
            }
        }
        Some(res)
    }
}

fn sanitize_kitty_id(raw: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(raw.len().min(KITTY_MAX_ID_LEN));
    for &b in raw {
        if matches!(b, b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'+' | b'.') {
            if out.len() >= KITTY_MAX_ID_LEN {
                break;
            }
            out.push(b);
        }
    }
    out
}

enum DecodeMetaError {
    Overflow,
    Invalid,
}

fn decode_kitty_meta_value(value: &[u8], max_len: usize) -> Result<Vec<u8>, DecodeMetaError> {
    if value.is_empty() {
        return Ok(Vec::new());
    }
    let max_b64 = max_len.div_ceil(3) * 4;
    if value.len() > max_b64 {
        return Err(DecodeMetaError::Overflow);
    }
    let mut decoded = Vec::new();
    base64_decode_strict(value, Base64Padding::Required, &mut decoded)
        .map_err(|_| DecodeMetaError::Invalid)?;
    if core::str::from_utf8(&decoded).is_err() {
        return Err(DecodeMetaError::Invalid);
    }
    if decoded.len() > max_len {
        return Err(DecodeMetaError::Overflow);
    }
    Ok(decoded)
}

impl KittyMetadata {
    pub fn parse(raw: &[u8]) -> KittyMetadataParse {
        let Some(fields) = RawKittyFields::parse(raw) else {
            return KittyMetadataParse::Drop;
        };
        let Some(op) = fields.op.and_then(KittyClipboardOp::parse) else {
            return KittyMetadataParse::Drop;
        };
        let loc = if fields.loc == b"primary" {
            ClipboardLocation::Primary
        } else {
            ClipboardLocation::Standard
        };
        let id = sanitize_kitty_id(fields.id);
        let mime = match decode_kitty_meta_value(fields.mime, KITTY_MAX_MIME_LEN) {
            Ok(v) => v,
            Err(_) => return KittyMetadataParse::InvalidValue(op),
        };
        let pw = match decode_kitty_meta_value(fields.pw, KITTY_MAX_PW_LEN) {
            Ok(v) => v,
            // Over-long password behaves as if none was given (never matches a stored grant).
            Err(DecodeMetaError::Overflow) => Vec::new(),
            Err(DecodeMetaError::Invalid) => return KittyMetadataParse::InvalidValue(op),
        };
        let name = match decode_kitty_meta_value(fields.name, KITTY_MAX_NAME_LEN) {
            Ok(v) => v,
            Err(_) => return KittyMetadataParse::InvalidValue(op),
        };
        KittyMetadataParse::Ok(Self {
            op,
            loc,
            id,
            mime,
            pw,
            name,
        })
    }
}

/// Error from accumulating `wdata`/`walias` chunks into [`KittyWriteState`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KittyWriteError {
    TooLarge,
    Invalid,
}

#[derive(Debug, Clone)]
struct KittyWriteEntry {
    mime: Vec<u8>,
    start: usize,
    len: usize,
}

#[derive(Debug, Clone)]
struct KittyWriteAlias {
    alias: Vec<u8>,
    target: Vec<u8>,
}

/// In-flight Kitty OSC 5522 write transaction.
#[derive(Debug, Clone)]
pub struct KittyWriteState {
    pub loc: ClipboardLocation,
    pub id: Vec<u8>,
    pub pw: Vec<u8>,
    pub name: Vec<u8>,
    spool: Vec<u8>,
    entries: Vec<KittyWriteEntry>,
    aliases: Vec<KittyWriteAlias>,
    max_size: usize,
    current: Option<usize>,
    decoder: Base64Streaming,
}

impl KittyWriteState {
    pub fn new(meta: &KittyMetadata, max_size: usize) -> Self {
        Self {
            loc: meta.loc,
            id: meta.id.clone(),
            pw: meta.pw.clone(),
            name: meta.name.clone(),
            spool: Vec::new(),
            entries: Vec::new(),
            aliases: Vec::new(),
            max_size,
            current: None,
            decoder: Base64Streaming::default(),
        }
    }

    pub fn data(&mut self, mime: &[u8], payload: &[u8]) -> Result<(), KittyWriteError> {
        let switched = match self.current {
            Some(idx) if self.entries[idx].mime == mime => false,
            Some(idx) => {
                self.decoder
                    .finish()
                    .map_err(|_| KittyWriteError::Invalid)?;
                self.entries[idx].len = self.spool.len() - self.entries[idx].start;
                true
            }
            None => true,
        };

        if switched {
            if let Some(idx) = self.entries.iter().position(|e| e.mime == mime) {
                self.entries[idx].start = self.spool.len();
                self.entries[idx].len = 0;
                self.current = Some(idx);
            } else if self.entries.len() >= KITTY_MAX_WRITE_MIMES {
                self.current = None;
                return Ok(());
            } else {
                self.entries.push(KittyWriteEntry {
                    mime: mime.to_vec(),
                    start: self.spool.len(),
                    len: 0,
                });
                self.current = Some(self.entries.len() - 1);
            }
        }

        let prev_len = self.spool.len();
        let written = self
            .decoder
            .feed(payload, &mut self.spool)
            .map_err(|_| KittyWriteError::Invalid)?;
        let remaining = self.max_size.saturating_sub(prev_len);
        if written > remaining {
            self.spool.truncate(prev_len);
            return Err(KittyWriteError::TooLarge);
        }
        Ok(())
    }

    pub fn alias(&mut self, target_mime: &[u8], payload: &[u8]) -> Result<(), KittyWriteError> {
        let mut decoded = Vec::new();
        base64_decode_strict(payload, Base64Padding::Required, &mut decoded)
            .map_err(|_| KittyWriteError::Invalid)?;
        let text = core::str::from_utf8(&decoded).map_err(|_| KittyWriteError::Invalid)?;
        for name in text.split_ascii_whitespace() {
            if name.len() > KITTY_MAX_MIME_LEN {
                continue;
            }
            if let Some(a) = self.aliases.iter_mut().find(|a| a.alias == name.as_bytes()) {
                a.target.clear();
                a.target.extend_from_slice(target_mime);
            } else if self.aliases.len() < KITTY_MAX_WRITE_ALIASES {
                self.aliases.push(KittyWriteAlias {
                    alias: name.as_bytes().to_vec(),
                    target: target_mime.to_vec(),
                });
            } else {
                return Ok(());
            }
        }
        Ok(())
    }

    /// Finalize the transaction and return resolved `(mime, data)` representations.
    pub fn commit(&mut self) -> Result<Vec<OwnedClipboardContent>, KittyWriteError> {
        if let Some(idx) = self.current.take() {
            self.decoder
                .finish()
                .map_err(|_| KittyWriteError::Invalid)?;
            self.entries[idx].len = self.spool.len() - self.entries[idx].start;
        }

        let mut contents: Vec<OwnedClipboardContent> =
            Vec::with_capacity(self.entries.len() + self.aliases.len());
        for entry in &self.entries {
            contents.push(OwnedClipboardContent {
                mime: entry.mime.clone(),
                data: self.spool[entry.start..entry.start + entry.len].to_vec(),
            });
        }

        for alias in &self.aliases {
            let Some(target_data) = contents
                .iter()
                .find(|c| c.mime == alias.target)
                .map(|c| c.data.clone())
            else {
                continue;
            };
            if let Some(existing) = contents.iter_mut().find(|c| c.mime == alias.alias) {
                existing.data = target_data;
            } else {
                contents.push(OwnedClipboardContent {
                    mime: alias.alias.clone(),
                    data: target_data,
                });
            }
        }

        Ok(contents)
    }
}

/// Direction of a Kitty clipboard password grant.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KittyGrantDir {
    Read,
    Write,
}

#[derive(Debug, Clone)]
struct KittyGrantEntry {
    pw: Vec<u8>,
    read: bool,
    write: bool,
    one_time: bool,
}

/// Session password grants for Kitty OSC 5522.
#[derive(Debug, Default, Clone)]
pub struct KittyGrants {
    entries: Vec<KittyGrantEntry>,
}

impl KittyGrants {
    pub const MAX_ENTRIES: usize = 32;

    pub fn clear(&mut self) {
        self.entries.clear();
    }

    pub fn grant(&mut self, pw: &[u8], dir: KittyGrantDir, one_time: bool) {
        if pw.is_empty() || pw.len() > KITTY_MAX_PW_LEN {
            return;
        }
        let idx = if let Some(idx) = self.entries.iter().position(|e| e.pw == pw) {
            self.entries[idx].one_time = self.entries[idx].one_time && one_time;
            idx
        } else {
            if self.entries.len() >= Self::MAX_ENTRIES {
                self.entries.remove(0);
            }
            self.entries.push(KittyGrantEntry {
                pw: pw.to_vec(),
                read: false,
                write: false,
                one_time,
            });
            self.entries.len() - 1
        };
        match dir {
            KittyGrantDir::Read => self.entries[idx].read = true,
            KittyGrantDir::Write => self.entries[idx].write = true,
        }
    }

    /// Check whether `pw` grants `dir`. One-time grants are consumed on check even on mismatch.
    pub fn use_grant(&mut self, pw: &[u8], dir: KittyGrantDir) -> bool {
        if pw.is_empty() {
            return false;
        }
        let Some(idx) = self.entries.iter().position(|e| e.pw == pw) else {
            return false;
        };
        let allowed = match dir {
            KittyGrantDir::Read => self.entries[idx].read,
            KittyGrantDir::Write => self.entries[idx].write,
        };
        if self.entries[idx].one_time {
            self.entries.swap_remove(idx);
        }
        allowed
    }
}

/// Parameters for encoding a single Kitty OSC 5522 response packet.
#[derive(Debug, Clone, Copy)]
pub struct KittyResponsePacket<'a> {
    pub op: KittyClipboardOp,
    pub status: KittyClipboardStatus,
    pub primary: bool,
    pub id: &'a [u8],
    pub mime: Option<&'a [u8]>,
    pub pw: Option<&'a [u8]>,
    pub payload: &'a [u8],
    pub terminator: Terminator,
}

/// Parameters for encoding a full Kitty OSC 5522 read success response sequence.
#[derive(Debug, Clone, Copy)]
pub struct KittyReadSuccess<'a> {
    pub primary: bool,
    pub id: &'a [u8],
    pub pw: Option<&'a [u8]>,
    pub list: bool,
    pub available: &'a [Vec<u8>],
    pub contents: &'a [&'a OwnedClipboardContent],
    pub terminator: Terminator,
}

/// Encode a single OSC 5522 response packet into `out`.
pub fn encode_kitty_response(out: &mut Vec<u8>, pkt: &KittyResponsePacket<'_>) {
    out.extend_from_slice(b"\x1b]5522;type=");
    out.extend_from_slice(pkt.op.as_bytes());
    out.extend_from_slice(b":status=");
    out.extend_from_slice(pkt.status.as_bytes());
    if pkt.primary {
        out.extend_from_slice(b":loc=primary");
    }
    if !pkt.id.is_empty() {
        out.extend_from_slice(b":id=");
        out.extend_from_slice(pkt.id);
    }
    if let Some(m) = pkt.mime {
        out.extend_from_slice(b":mime=");
        base64_encode_into(m, out);
    }
    if let Some(p) = pkt.pw {
        out.extend_from_slice(b":pw=");
        base64_encode_into(p, out);
    }
    if !pkt.payload.is_empty() {
        out.push(b';');
        base64_encode_into(pkt.payload, out);
    }
    out.extend_from_slice(pkt.terminator.as_bytes());
}

/// Encode a full Kitty OSC 5522 read success response (OK, optional `.` listing, DATA chunks, DONE).
pub fn encode_kitty_read_success(out: &mut Vec<u8>, resp: &KittyReadSuccess<'_>) {
    encode_kitty_response(
        out,
        &KittyResponsePacket {
            op: KittyClipboardOp::Read,
            status: KittyClipboardStatus::Ok,
            primary: resp.primary,
            id: resp.id,
            mime: None,
            pw: resp.pw,
            payload: b"",
            terminator: resp.terminator,
        },
    );

    if resp.list {
        if resp.available.is_empty() {
            encode_kitty_response(
                out,
                &KittyResponsePacket {
                    op: KittyClipboardOp::Read,
                    status: KittyClipboardStatus::Data,
                    primary: false,
                    id: resp.id,
                    mime: Some(KITTY_TARGETS_MIME),
                    pw: resp.pw,
                    payload: b"",
                    terminator: resp.terminator,
                },
            );
        } else {
            let mut raw = Vec::new();
            for (i, mime) in resp.available.iter().enumerate() {
                let sep = usize::from(i > 0);
                if raw.len() + sep + mime.len() + 1 > KITTY_READ_CHUNK_SIZE {
                    break;
                }
                if i > 0 {
                    raw.push(b' ');
                }
                raw.extend_from_slice(mime);
            }
            raw.push(b'\n');
            encode_kitty_response(
                out,
                &KittyResponsePacket {
                    op: KittyClipboardOp::Read,
                    status: KittyClipboardStatus::Data,
                    primary: false,
                    id: resp.id,
                    mime: Some(KITTY_TARGETS_MIME),
                    pw: resp.pw,
                    payload: &raw,
                    terminator: resp.terminator,
                },
            );
        }
    }

    for content in resp.contents {
        for chunk in content.data.chunks(KITTY_READ_CHUNK_SIZE) {
            encode_kitty_response(
                out,
                &KittyResponsePacket {
                    op: KittyClipboardOp::Read,
                    status: KittyClipboardStatus::Data,
                    primary: false,
                    id: resp.id,
                    mime: Some(&content.mime),
                    pw: resp.pw,
                    payload: chunk,
                    terminator: resp.terminator,
                },
            );
        }
    }

    encode_kitty_response(
        out,
        &KittyResponsePacket {
            op: KittyClipboardOp::Read,
            status: KittyClipboardStatus::Done,
            primary: false,
            id: resp.id,
            mime: None,
            pw: resp.pw,
            payload: b"",
            terminator: resp.terminator,
        },
    );
}
