//! Core's own Luau unit tests: every file in `tests/luau/` tests natives
//! (`geo`, `curve`, `grid`, ...) with no plugin's modules, through the same
//! runner as plugins' tests.
use std::collections::BTreeMap;

#[test]
fn luau_unit_tests_pass() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/luau");
    let files = crate::testing::read_folder(&dir);
    assert!(!files.is_empty());
    let outcome = crate::testing::run(&files, &BTreeMap::new(), None, None);
    let failed: Vec<String> = outcome.failed.iter().map(ToString::to_string).collect();
    assert!(
        failed.is_empty(),
        "{} of {} failed:\n{}",
        failed.len(),
        outcome.ran,
        failed.join("\n")
    );
}
