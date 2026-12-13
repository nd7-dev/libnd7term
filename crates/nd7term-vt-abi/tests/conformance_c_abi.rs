//! C ABI conformance test suite translated from Ghostty's `src/terminal/c/*.zig`
//! at tag `vt-1.1.0` (commit `58deb5fb92503433c9da25047f9e7932b0ef1a2c`, MIT).
//! See `THIRD_PARTY_NOTICES` and `docs/DECISIONS.md` (ADR-0002, ADR-0003).

#![deny(unsafe_op_in_unsafe_fn)]
#![warn(clippy::undocumented_unsafe_blocks)]

use std::path::PathBuf;

#[path = "../../../tests/conformance/ratchet.rs"]
mod ratchet;

#[path = "conformance_c_abi/ffi.rs"]
mod ffi;
#[path = "conformance_c_abi/foundation.rs"]
mod foundation;
#[path = "conformance_c_abi/input_color_sys.rs"]
mod input_color_sys;
#[path = "conformance_c_abi/post_t6.rs"]
mod post_t6;
#[path = "conformance_c_abi/terminal_c.rs"]
mod terminal_c;
#[path = "conformance_c_abi/vt_api.rs"]
mod vt_api;

#[test]
fn c_abi_conformance_ratchet() {
    // Force linking `nd7term_vt_abi` so all 211 `#[no_mangle]` symbols resolve.
    assert_eq!(nd7term_vt_abi::TARGET_ABI_VERSION, "1.1.0");

    let expected = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../tests/conformance/expected_failures.txt");

    let mut cases = Vec::new();
    cases.extend(foundation::cases());
    cases.extend(vt_api::cases());
    cases.extend(input_color_sys::cases());
    cases.extend(post_t6::cases());
    cases.extend(terminal_c::cases());

    ratchet::run_suite("c_abi::", &expected, &cases);
}
