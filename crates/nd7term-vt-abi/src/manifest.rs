//! Runtime `libghostty-vt` 1.1.0 ABI type manifest JSON.
//!
//! Derived from Ghostty's `src/terminal/c/abi/aarch64-macos.json` and
//! `src/terminal/c/abi/x86_64-linux-gnu.json` at tag `vt-1.1.0`
//! (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES`.

use core::ffi::c_char;

#[cfg(all(target_arch = "aarch64", target_os = "macos"))]
static MANIFEST_BYTES: &[u8] = include_bytes!("manifest/aarch64-macos.json");

#[cfg(not(all(target_arch = "aarch64", target_os = "macos")))]
static MANIFEST_BYTES: &[u8] = include_bytes!("manifest/x86_64-linux-gnu.json");

/// Return a pointer to the NUL-terminated JSON ABI manifest for this target.
pub fn manifest_cstr() -> *const c_char {
    MANIFEST_BYTES.as_ptr().cast::<c_char>()
}
