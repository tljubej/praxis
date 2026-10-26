//! The repository's Python tools' own tests, run by `cargo test`.
//!
//! A tool's tests that only run when someone remembers to run them are a gate
//! nobody passes through. `benchmarks/test_ab.py` checks `ab.py`'s quiescence
//! gate, which decides whether a performance number may be quoted at all, so it
//! runs here with everything else.

use std::process::Command;

mod common;

/// **Handover 34 item 7.** `ab.py` asks its load ceiling of the load the sweep
/// did not generate, so a sweep's own runs cannot void it, and somebody else's
/// load still does.
#[test]
fn the_benchmark_harness_gate_asks_the_ceiling_of_other_load() {
    let script = common::workspace_root().join("benchmarks/test_ab.py");
    // `-I`: the interpreter neither reads the environment's `PYTHONPATH` nor
    // puts the script's directory first, so the test imports the `ab.py` it
    // names and nothing a shell left lying around.
    let out = Command::new("python3")
        .arg("-I")
        .arg(&script)
        .output()
        .expect("python3 runs");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{}:\n{stderr}", script.display());
    assert!(stderr.contains("\nOK"), "{stderr}");
}
