//! The book's own gates: the harness that re-runs its examples, and the chapters
//! against the files they quote.
//!
//! `docs/book/examples/verify.sh` re-runs every example against its expectation
//! file, and `just ci` runs it. What it cannot see is the chapter: a fence that
//! stopped quoting its example, a table that lagged the catalog, a link to a
//! heading that was renamed. Those are compared here, by reading the files at
//! test time — the `design_doc.rs` precedent: a test that quotes a file can drift
//! from it, a test that reads it cannot.

use std::path::Path;
use std::process::Command;

mod common;

use common::{bin_path, workspace_root};

/// `verify.sh` runs each example from the example's own directory, so a
/// `PRAXIS` written relative to where the script was started must still name
/// the binary once it is there.
///
/// `just book-verify` passes an absolute path, which is why CI never saw this:
/// `PRAXIS=target/debug/praxis ./docs/book/examples/verify.sh` exited 127 on
/// every example. The binary is named relative to its own grandparent, so the
/// path is relative wherever the target directory is.
#[test]
fn verify_sh_runs_with_a_relative_praxis() {
    let bin = bin_path();
    let profile = bin.parent().expect("the binary is in a profile directory");
    let start = profile
        .parent()
        .expect("the profile is in a target directory");
    let relative = Path::new(profile.file_name().expect("a profile name")).join("praxis");

    let script = workspace_root().join("docs/book/examples/verify.sh");
    let out = Command::new("bash")
        .arg(&script)
        // The smallest directory with a success, an input and a crash session.
        .arg("intro")
        .env("PRAXIS", &relative)
        .current_dir(start)
        .output()
        .expect("bash runs verify.sh");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains(" ok, 0 failed"),
        "verify.sh with PRAXIS={} from {} must pass, got:\n{stdout}{}",
        relative.display(),
        start.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}
