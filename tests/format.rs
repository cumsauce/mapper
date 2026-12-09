//! The code stays `cargo fmt`-clean, so formatting a file you changed never
//! reformats someone else's lines.
use std::process::Command;

#[test]
fn code_is_formatted() {
    let Ok(output) = Command::new(env!("CARGO"))
        .args(["fmt", "--all", "--check", "--", "-l"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
    else {
        eprintln!("cargo fmt is not available; skipping");
        return;
    };
    assert!(
        output.status.success(),
        "run `cargo fmt --all`; unformatted:\n{}",
        String::from_utf8_lossy(&output.stdout)
    );
}
