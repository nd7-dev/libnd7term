//! Per-column tabstop bitset.
//!
//! Translated from Ghostty's `src/terminal/Tabstops.zig`
//! (pinned reference: tag `vt-1.1.0`, commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

/// Default horizontal tabstop interval (8 columns).
pub const DEFAULT_INTERVAL: usize = 8;

const PREALLOC_COLS: usize = 512;
const PREALLOC_BYTES: usize = PREALLOC_COLS / 8;

/// Compact bitset tracking horizontal tabstop columns.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tabstops {
    cols: usize,
    prealloc: [u8; PREALLOC_BYTES],
    dynamic: Vec<u8>,
}

impl Tabstops {
    /// Create a tabstop set sized for `cols` columns initialized with stops every `interval` columns.
    pub fn new(cols: usize, interval: usize) -> Self {
        let mut t = Self {
            cols: 0,
            prealloc: [0; PREALLOC_BYTES],
            dynamic: Vec::new(),
        };
        t.resize(cols);
        t.reset(interval);
        t
    }

    #[inline]
    pub fn cols(&self) -> usize {
        self.cols
    }

    /// Maximum column capacity currently backed without allocating.
    #[inline]
    pub fn capacity(&self) -> usize {
        (PREALLOC_BYTES + self.dynamic.len()) * 8
    }

    /// Resize the tracked column count, preserving existing stops and zeroing newly added bytes.
    pub fn resize(&mut self, cols: usize) {
        if cols <= PREALLOC_COLS {
            self.cols = cols;
            return;
        }
        let dyn_bytes = (cols - PREALLOC_COLS).div_ceil(8);
        if dyn_bytes > self.dynamic.len() {
            self.dynamic.resize(dyn_bytes, 0);
        }
        self.cols = cols;
    }

    /// Set a tabstop at 0-indexed `col`. Out-of-capacity columns are ignored.
    #[inline]
    pub fn set(&mut self, col: usize) {
        let byte = col / 8;
        let mask = 1u8 << (col % 8);
        if byte < PREALLOC_BYTES {
            self.prealloc[byte] |= mask;
        } else if let Some(slot) = self.dynamic.get_mut(byte - PREALLOC_BYTES) {
            *slot |= mask;
        }
    }

    /// Clear a tabstop at 0-indexed `col`.
    #[inline]
    pub fn unset(&mut self, col: usize) {
        let byte = col / 8;
        let mask = 1u8 << (col % 8);
        if byte < PREALLOC_BYTES {
            self.prealloc[byte] &= !mask;
        } else if let Some(slot) = self.dynamic.get_mut(byte - PREALLOC_BYTES) {
            *slot &= !mask;
        }
    }

    /// Return `true` if a tabstop is set at 0-indexed `col`.
    #[inline]
    pub fn get(&self, col: usize) -> bool {
        let byte = col / 8;
        let mask = 1u8 << (col % 8);
        let unit = if byte < PREALLOC_BYTES {
            self.prealloc[byte]
        } else {
            self.dynamic
                .get(byte - PREALLOC_BYTES)
                .copied()
                .unwrap_or(0)
        };
        (unit & mask) != 0
    }

    /// Clear all tabstops, then (if `interval > 0`) set stops at `interval, 2*interval, ... < cols - 1`
    /// (matching Ghostty `Tabstops.reset`).
    pub fn reset(&mut self, interval: usize) {
        self.prealloc.fill(0);
        self.dynamic.fill(0);
        if interval == 0 || self.cols <= 1 {
            return;
        }
        let mut i = interval;
        while i < self.cols - 1 {
            self.set(i);
            i += interval;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn basic_set_unset_and_reset() {
        let mut t = Tabstops::new(80, DEFAULT_INTERVAL);
        assert!(!t.get(0));
        assert!(t.get(8));
        assert!(t.get(72));
        assert!(!t.get(79));

        t.unset(8);
        assert!(!t.get(8));
        // Unsetting a cleared bit is a no-op, not a toggle.
        t.unset(8);
        assert!(!t.get(8));

        t.set(5);
        assert!(t.get(5));
        t.reset(0);
        assert!(!t.get(5));
        assert!(!t.get(16));
    }

    #[test]
    fn dynamic_growth_beyond_prealloc() {
        let mut t = Tabstops::new(80, 0);
        let cap = t.capacity();
        t.resize(cap + 5);
        assert_eq!(t.capacity(), cap + 8);
        t.set(cap + 4);
        assert!(t.get(cap + 4));
        assert!(!t.get(cap + 3));
        t.resize(cap + 9);
        assert!(t.get(cap + 4));
        assert!(!t.get(cap + 8));
    }
}
