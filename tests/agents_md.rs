//! AGENTS.md is a short briefing; reference prose belongs in docs/.

#[test]
fn agents_md_stays_small() {
    let n = include_str!("../AGENTS.md").len();
    assert!(
        n <= 6 * 1024,
        "AGENTS.md is {n} bytes; move reference prose into docs/"
    );
}
