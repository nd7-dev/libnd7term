//! Expected-failures conformance ratchet runner (ADR-0002).
//!
//! Shared by `nd7term` and `nd7term-vt-abi` conformance test binaries via `#[path]`.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::Path;

/// A single translated Ghostty conformance test case.
pub struct Case {
    pub id: &'static str,
    pub run: fn(),
}

/// Load expected failure IDs for `suite_prefix` (e.g. `"c_abi::"` or `"t0::"`)
/// from `expected_failures.txt`.
pub fn load_expected_failures(path: &Path, suite_prefix: &str) -> BTreeSet<String> {
    let raw = std::fs::read_to_string(path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()));
    let mut set = BTreeSet::new();
    for (lineno, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        if !trimmed.starts_with(suite_prefix) {
            continue;
        }
        assert!(
            set.insert(trimmed.to_string()),
            "duplicate expected_failures.txt entry at line {}: {trimmed}",
            lineno + 1
        );
    }
    set
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "<non-string panic>".to_string()
    }
}

/// Execute every registered case against `expected_failures.txt`, enforcing:
/// - zero unexpected failures (no regressions),
/// - zero unexpected passes (strict monotonic ratchet),
/// - zero stale expected-failure entries.
pub fn run_suite(suite_prefix: &str, expected_file: &Path, cases: &[Case]) {
    let expected = load_expected_failures(expected_file, suite_prefix);

    let mut seen = BTreeSet::new();
    for c in cases {
        assert!(
            c.id.starts_with(suite_prefix),
            "case id `{}` must start with `{suite_prefix}`",
            c.id
        );
        assert!(
            seen.insert(c.id),
            "duplicate conformance case id registered: `{}`",
            c.id
        );
    }

    let mut passed = 0usize;
    let mut expected_failed = 0usize;
    let mut unexpected_failures: BTreeMap<&str, String> = BTreeMap::new();
    let mut unexpected_passes: Vec<&str> = Vec::new();

    // Suppress panic backtrace noise for expected failures while capturing messages.
    let prev_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));

    for c in cases {
        let res = catch_unwind(AssertUnwindSafe(c.run));
        let is_xfail = expected.contains(c.id);
        match (res, is_xfail) {
            (Ok(()), false) => passed += 1,
            (Err(_), true) => expected_failed += 1,
            (Ok(()), true) => unexpected_passes.push(c.id),
            (Err(payload), false) => {
                unexpected_failures.insert(c.id, panic_message(payload));
            }
        }
    }

    std::panic::set_hook(prev_hook);

    let stale: Vec<&String> = expected
        .iter()
        .filter(|id| !seen.contains(id.as_str()))
        .collect();

    eprintln!(
        "conformance[{suite_prefix}]: {passed} passed, {expected_failed} xfail, {} unexpected-fail, {} xpass, {} stale (total {})",
        unexpected_failures.len(),
        unexpected_passes.len(),
        stale.len(),
        cases.len()
    );

    let mut errors = Vec::new();
    if !unexpected_failures.is_empty() {
        errors.push(format!(
            "UNEXPECTED FAILURES ({}):\n{}",
            unexpected_failures.len(),
            unexpected_failures
                .iter()
                .map(|(id, msg)| format!("  - {id}: {msg}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    if !unexpected_passes.is_empty() {
        errors.push(format!(
            "UNEXPECTED PASSES — remove from expected_failures.txt to ratchet down ({}):\n{}",
            unexpected_passes.len(),
            unexpected_passes
                .iter()
                .map(|id| format!("  - {id}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }
    if !stale.is_empty() {
        errors.push(format!(
            "STALE ENTRIES in expected_failures.txt ({}):\n{}",
            stale.len(),
            stale
                .iter()
                .map(|id| format!("  - {id}"))
                .collect::<Vec<_>>()
                .join("\n")
        ));
    }

    assert!(errors.is_empty(), "\n{}", errors.join("\n\n"));
}
