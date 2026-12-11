//! Runs a plugin's own tests. Each file in a plugin's `tests/` folder returns
//! a table of named functions; each runs on a fresh, empty map in the plugin
//! op sandbox (`map.*`, `generated.*`, `require` of the plugin's `lib`) and
//! passes unless it raises an error. Nothing here knows what a plugin makes.
use crate::{
    Project,
    plugin::registry::{self, Active},
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

/// One test that failed: `file: name: message`.
#[derive(Debug, Clone)]
pub struct Failure {
    pub file: String,
    pub name: String,
    pub message: String,
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}: {}", self.file, self.name, self.message)
    }
}

/// What a run of tests found.
#[derive(Debug, Default)]
pub struct Outcome {
    pub ran: usize,
    pub failed: Vec<Failure>,
}

/// Lines the wrapper puts before a test file, taken off error line numbers.
const PREAMBLE: usize = 1;

fn wrap(source: &str, call: &str) -> String {
    format!("local suite = (function()\n{source}\nend)()\n{call}")
}

/// The names of the tests a file holds, sorted.
pub fn names(source: &str, modules: &BTreeMap<String, String>) -> Result<Vec<String>, String> {
    let lister = wrap(
        source,
        "return function()\n local out = {}\n for name in suite do table.insert(out, name) end\n table.sort(out)\n return { names = out }\nend",
    );
    let found = crate::script::run_report(
        &Project::new("test"),
        &lister,
        modules,
        &serde_json::json!({}),
    )?;
    Ok(found["names"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect())
}

/// Runs the test `name` of `source` on a fresh map.
pub fn run_one(source: &str, name: &str, modules: &BTreeMap<String, String>) -> Result<(), String> {
    let op = wrap(
        source,
        "return function(args)\n local test = suite[args.name]\n test()\nend",
    );
    let mut project = Project::new("test");
    let mut touched = BTreeSet::new();
    crate::script::run_test(
        &mut project,
        &op,
        modules,
        &serde_json::json!({ "name": name }),
        &mut touched,
    )
    .map_err(|e| renumber(&e))
}

/// Error positions `[string "op"]:N:` given as lines of the test file.
fn renumber(message: &str) -> String {
    let mut out = String::new();
    let mut rest = message;
    while let Some(at) = rest.find("[string \"op\"]:") {
        out.push_str(&rest[..at]);
        let after = &rest[at + "[string \"op\"]:".len()..];
        let digits: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        match digits.parse::<usize>() {
            Ok(line) => {
                out.push_str(&format!("line {}", line.saturating_sub(PREAMBLE)));
                rest = &after[digits.len()..];
            }
            Err(_) => {
                out.push_str("[string \"op\"]:");
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

/// Runs every test of `files` (`(file name, source)`), keeping those whose
/// `file/name` contains `only` when given, with `plugins` in use (or the
/// process's). Files run side by side, each on its own thread; the tests of
/// a file run in order.
pub fn run(
    files: &[(String, String)],
    modules: &BTreeMap<String, String>,
    plugins: Option<Arc<Active>>,
    only: Option<&str>,
) -> Outcome {
    let plugins = plugins.unwrap_or_else(registry::active);
    let parts: Vec<Outcome> = std::thread::scope(|scope| {
        let running: Vec<_> = files
            .iter()
            .map(|(file, source)| {
                let plugins = plugins.clone();
                scope.spawn(move || {
                    registry::with_active(plugins, || run_file(file, source, modules, only))
                })
            })
            .collect();
        running
            .into_iter()
            .map(|t| t.join().expect("a test file's thread panicked"))
            .collect()
    });
    let mut outcome = Outcome::default();
    for part in parts {
        outcome.ran += part.ran;
        outcome.failed.extend(part.failed);
    }
    outcome
}

fn run_file(
    file: &str,
    source: &str,
    modules: &BTreeMap<String, String>,
    only: Option<&str>,
) -> Outcome {
    let mut outcome = Outcome::default();
    let tests = match names(source, modules) {
        Ok(tests) => tests,
        Err(message) => {
            // A file that does not load fails only when it is asked for.
            if only.is_none_or(|o| file.contains(o)) {
                outcome.ran += 1;
                outcome.failed.push(Failure {
                    file: file.to_owned(),
                    name: "(loading)".into(),
                    message: renumber(&message),
                });
            }
            return outcome;
        }
    };
    for name in tests {
        if only.is_some_and(|o| !format!("{file}/{name}").contains(o)) {
            continue;
        }
        outcome.ran += 1;
        let started = std::time::Instant::now();
        let result = run_one(source, &name, modules);
        let took = started.elapsed();
        if took.as_secs() >= 5 {
            eprintln!(
                "slow plugin test {file}/{name}: {:.1} s",
                took.as_secs_f32()
            );
        }
        if let Err(message) = result {
            outcome.failed.push(Failure {
                file: file.to_owned(),
                name,
                message,
            });
        }
    }
    outcome
}

/// Runs the tests in `tests` (a plugin's `tests/` folder) of `plugin`, with
/// `active` in use, keeping those whose `file/name` contains `only` when
/// given. Tests `require` the plugin's modules, its dependencies' as
/// `@dep/...`, and the helpers of `tests/lib/` as `test/<name>`.
pub fn test_plugin(
    plugin: Arc<registry::Plugin>,
    tests: &std::path::Path,
    active: Arc<Active>,
    only: Option<&str>,
) -> Outcome {
    let files = read_folder(tests);
    if files.is_empty() {
        return Outcome::default();
    }
    let modules = with_helpers(&active.modules(plugin.id()), tests);
    run(&files, &modules, Some(active), only)
}

/// A plugin's modules with its test helpers added: each `tests/lib/x.luau`
/// is `require("test/x")`.
pub fn with_helpers(
    modules: &BTreeMap<String, String>,
    tests: &std::path::Path,
) -> BTreeMap<String, String> {
    let mut all = modules.clone();
    for (name, source) in read_folder(&tests.join("lib")) {
        all.insert(format!("test/{name}"), source);
    }
    all
}

/// The `.luau` files of a folder, sorted, as `(file stem, source)`.
pub fn read_folder(dir: &std::path::Path) -> Vec<(String, String)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|e| e == "luau"))
        .collect();
    files.sort();
    files
        .into_iter()
        .filter_map(|p| {
            let source = std::fs::read_to_string(&p).ok()?;
            Some((p.file_stem()?.to_string_lossy().into_owned(), source))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every preinstalled plugin's `tests/` pass. `MAPPER_TEST=text` runs only
    /// the tests whose `file/name` contains it.
    #[test]
    fn preinstalled_plugin_tests_pass() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("builtin");
        let only = std::env::var("MAPPER_TEST").ok();
        let mut ran = 0;
        let mut failed = Vec::new();
        for plugin in crate::plugin::registry::preinstalled() {
            let tests = root.join(plugin.id()).join("tests");
            // Only the plugin and what it depends on are in use, whatever
            // the process has open.
            let alone = Arc::new(Active::for_test(plugin.clone()));
            let outcome = test_plugin(plugin.clone(), &tests, alone, only.as_deref());
            ran += outcome.ran;
            failed.extend(
                outcome
                    .failed
                    .iter()
                    .map(|f| format!("{}: {f}", plugin.id())),
            );
        }
        assert!(ran > 0, "no test matches MAPPER_TEST={only:?}");
        eprintln!("{ran} plugin tests ran");
        assert!(
            failed.is_empty(),
            "{} of {ran} failed:\n{}",
            failed.len(),
            failed.join("\n")
        );
    }

    #[test]
    fn a_failing_test_names_its_line() {
        let modules = BTreeMap::new();
        let files = vec![(
            "t".to_owned(),
            "return {\n ok = function() end,\n bad = function()\n  assert(false, \"no\")\n end,\n}"
                .to_owned(),
        )];
        let outcome = run(&files, &modules, None, None);
        assert_eq!(outcome.ran, 2);
        assert_eq!(outcome.failed.len(), 1);
        let f = &outcome.failed[0];
        assert_eq!(f.name, "bad");
        assert!(f.message.contains("line 4"), "{}", f.message);
    }

    #[test]
    fn tests_see_what_they_build() {
        let modules = BTreeMap::new();
        let files = vec![(
            "t".to_owned(),
            r#"return {
 builds = function()
  map.put({ id = "b", name = "B", revision = 0,
    transform = { translation = {0, 0, 0}, rotation = {0, 0, 0}, scale = {1, 1, 1} },
    kind = { type = "brush", operation = "add", size = {2, 2, 2} } })
  local meshes = generated.meshes({ entity = "b" })
  assert(#meshes == 1, "one mesh, not " .. #meshes)
  assert(#meshes[1].indices > 0)
 end,
}"#
            .to_owned(),
        )];
        let outcome = run(&files, &modules, None, None);
        assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    }
}
