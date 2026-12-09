//! Unit tests written in Luau: every file in `tests/luau/` returns a table of
//! named functions that `assert`, run in the plugin sandbox with the city
//! plugin's modules, over an empty map.
use crate::{Project, generate::builtin_reports};
use serde_json::json;

#[test]
fn luau_unit_tests_pass() {
    let modules = &builtin_reports()[0].modules;
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/luau");
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "luau"))
        .collect();
    files.sort();
    assert!(!files.is_empty());
    let mut failed = Vec::new();
    let mut ran = 0;
    for file in files {
        let suite = std::fs::read_to_string(&file).unwrap();
        let source = format!(
            r#"local suite = (function() {suite}
end)()
return function()
    local failed, ran = {{}}, 0
    for name, test in suite do
        ran += 1
        local ok, err = pcall(test)
        if not ok then
            table.insert(failed, name .. ": " .. tostring(err))
        end
    end
    return {{ failed = failed, ran = ran }}
end"#
        );
        let name = file.file_stem().unwrap().to_string_lossy().into_owned();
        let result = crate::script::run_report(&Project::new("t"), &source, modules, &json!({}))
            .unwrap_or_else(|e| panic!("{name}: {e}"));
        ran += result["ran"].as_u64().unwrap_or(0);
        for line in result["failed"].as_array().into_iter().flatten() {
            failed.push(format!("{name}: {}", line.as_str().unwrap_or("?")));
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {ran} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
