//! Keeps the guides honest: operations shown in them must still parse, and
//! plugin ops must be ones the built-in plugins declare, with fitting arguments.
use mapper::shaping;
use std::path::Path;

/// Each `{"op": ...}` object written out in full in a document.
fn operations(text: &str) -> Vec<&str> {
    text.match_indices("{\"op\":")
        .filter_map(|(start, _)| {
            let mut depth = 0;
            for (i, c) in text[start..].char_indices() {
                match c {
                    '{' => depth += 1,
                    '}' => depth -= 1,
                    _ => {}
                }
                if depth == 0 {
                    return Some(&text[start..=start + i]);
                }
            }
            None
        })
        // Elided examples are not meant to run.
        .filter(|op| !op.contains("..."))
        .collect()
}

#[test]
fn operations_in_the_guides_parse() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut seen = 0;
    for entry in std::fs::read_dir(root.join("docs")).unwrap() {
        let path = entry.unwrap().path();
        // The history records how things used to be; `reference/` is generated.
        if path.ends_with("history.md") || path.is_dir() {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap();
        for op in operations(&text) {
            let parsed = serde_json::from_str::<shaping::ShapeOp>(op)
                .unwrap_or_else(|e| panic!("{}: {e}\n{op}", path.display()));
            // Plugin ops must exist and fit their declared arguments.
            shaping::check_op(&parsed).unwrap_or_else(|e| panic!("{}: {e}\n{op}", path.display()));
            seen += 1;
        }
    }
    assert!(seen > 10, "only {seen} examples found");
}
