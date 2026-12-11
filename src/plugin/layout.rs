//! A plugin's manifest, put together from its files. `plugin.json` holds
//! what the plugin is; each kind and op may have files of its own:
//!
//! - `kinds/<kind>.json`: the kind's doc (schema, example, solid, far,
//!   links), `kinds/<kind>.md` its `about`, `kinds/<kind>.luau` its validator;
//! - `ops/<id>.json`: `{params_schema, script?}` (script defaults to
//!   `ops/<id>.luau`), `ops/<id>.md` its `about`.
//!
//! Anywhere in these files `{"$ref": "schemas/x.json#/a/b"}` stands for that
//! part of another file of the plugin (the pointer may be left out), with
//! the other keys beside `$ref` laid over it. A plugin may still declare
//! everything inline in `plugin.json`; what it declares there wins.
use super::{MANIFEST, Manifest};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// How deep `$ref`s may nest before it is taken for a loop.
const DEPTH: usize = 32;

/// The manifest of a plugin with these files (by path inside it).
pub fn assemble(files: &BTreeMap<String, String>) -> Result<Manifest, String> {
    let text = files
        .get(MANIFEST)
        .ok_or_else(|| format!("no `{MANIFEST}`"))?;
    let mut manifest: Value = serde_json::from_str(text).map_err(|e| e.to_string())?;
    let top = manifest
        .as_object_mut()
        .ok_or_else(|| format!("`{MANIFEST}` is not an object"))?;
    kinds(files, top)?;
    ops(files, top)?;
    let mut manifest = Value::Object(top.clone());
    resolve(files, &mut manifest, 0)?;
    let mut manifest: Manifest = serde_json::from_value(manifest).map_err(|e| e.to_string())?;
    let ops = manifest.ops.clone();
    super::ui::derive_params(&manifest.id, &mut manifest.tools, |op| {
        ops.iter().find(|o| o.id == op).map(|o| &o.params_schema)
    })?;
    Ok(manifest)
}

/// A JSON file of the plugin, if it has one.
fn json(files: &BTreeMap<String, String>, path: &str) -> Result<Option<Value>, String> {
    files
        .get(path)
        .map(|text| serde_json::from_str(text).map_err(|e| format!("{path}: {e}")))
        .transpose()
}

/// A text file of the plugin without its last line break, if it has one.
fn text(files: &BTreeMap<String, String>, path: &str) -> Option<String> {
    files.get(path).map(|t| {
        t.strip_suffix("\r\n")
            .or_else(|| t.strip_suffix('\n'))
            .unwrap_or(t)
            .to_owned()
    })
}

/// Fills each generator's `kind_docs` from `kinds/`.
fn kinds(files: &BTreeMap<String, String>, top: &mut Map<String, Value>) -> Result<(), String> {
    let Some(Value::Array(generators)) = top.get_mut("generators") else {
        return Ok(());
    };
    for generator in generators.iter_mut().filter_map(Value::as_object_mut) {
        let kinds: Vec<String> = generator
            .get("kinds")
            .and_then(Value::as_array)
            .map(|k| {
                k.iter()
                    .filter_map(|k| k.as_str().map(str::to_owned))
                    .collect()
            })
            .unwrap_or_default();
        let docs = generator
            .entry("kind_docs")
            .or_insert_with(|| Value::Object(Map::new()));
        let Some(docs) = docs.as_object_mut() else {
            continue;
        };
        for kind in kinds {
            if docs.contains_key(&kind) {
                continue;
            }
            let found = json(files, &format!("kinds/{kind}.json"))?;
            let about = text(files, &format!("kinds/{kind}.md"));
            let validate = format!("kinds/{kind}.luau");
            let validate = files.contains_key(&validate).then_some(validate);
            if found.is_none() && about.is_none() && validate.is_none() {
                continue;
            }
            let mut doc = match found {
                Some(Value::Object(doc)) => doc,
                None => Map::new(),
                Some(_) => return Err(format!("kinds/{kind}.json is not an object")),
            };
            if let Some(about) = about {
                doc.entry("about").or_insert(Value::String(about));
            }
            if let Some(validate) = validate {
                doc.entry("validate").or_insert(Value::String(validate));
            }
            docs.insert(kind, Value::Object(doc));
        }
    }
    Ok(())
}

/// Adds the ops of `ops/*.json` that `plugin.json` does not declare, by
/// file name.
fn ops(files: &BTreeMap<String, String>, top: &mut Map<String, Value>) -> Result<(), String> {
    let declared: Vec<String> = top
        .get("ops")
        .and_then(Value::as_array)
        .map(|ops| {
            ops.iter()
                .filter_map(|o| o.get("id").and_then(Value::as_str).map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    let mut found = Vec::new();
    for path in files.keys() {
        let Some(id) = path
            .strip_prefix("ops/")
            .and_then(|p| p.strip_suffix(".json"))
            .filter(|id| !id.contains('/'))
        else {
            continue;
        };
        if declared.iter().any(|d| d == id) {
            continue;
        }
        let mut op = match json(files, path)? {
            Some(Value::Object(op)) => op,
            _ => return Err(format!("{path} is not an object")),
        };
        op.insert("id".into(), Value::String(id.to_owned()));
        op.entry("script")
            .or_insert_with(|| Value::String(format!("ops/{id}.luau")));
        if let Some(about) = text(files, &format!("ops/{id}.md")) {
            op.entry("about").or_insert(Value::String(about));
        }
        found.push(Value::Object(op));
    }
    if !found.is_empty() {
        let ops = top.entry("ops").or_insert_with(|| Value::Array(Vec::new()));
        match ops {
            Value::Array(list) => list.extend(found),
            _ => return Err("`ops` is not a list".into()),
        }
    }
    Ok(())
}

/// Replaces every `$ref` under `value` with what it names.
fn resolve(
    files: &BTreeMap<String, String>,
    value: &mut Value,
    depth: usize,
) -> Result<(), String> {
    match value {
        Value::Object(map) => {
            if let Some(Value::String(target)) = map.get("$ref").cloned() {
                let target = target.as_str();
                if depth >= DEPTH {
                    return Err(format!("`$ref` `{target}` nests too deep: is it a loop?"));
                }
                let mut found = lookup(files, target)?;
                resolve(files, &mut found, depth + 1)?;
                map.remove("$ref");
                // The keys beside `$ref` win over the referenced object's.
                if let Value::Object(base) = &mut found {
                    for (key, mut over) in std::mem::take(map) {
                        resolve(files, &mut over, depth)?;
                        base.insert(key, over);
                    }
                } else if !map.is_empty() {
                    return Err(format!("`$ref` `{target}` is not an object to add keys to"));
                }
                *value = found;
                return Ok(());
            }
            for item in map.values_mut() {
                resolve(files, item, depth)?;
            }
        }
        Value::Array(list) => {
            for item in list {
                resolve(files, item, depth)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// The value a `$ref` names: `file.json` or `file.json#/json/pointer`.
fn lookup(files: &BTreeMap<String, String>, target: &str) -> Result<Value, String> {
    let (path, pointer) = target.split_once('#').unwrap_or((target, ""));
    let whole = json(files, path)?.ok_or_else(|| format!("`$ref`: no file `{path}`"))?;
    if pointer.is_empty() {
        return Ok(whole);
    }
    whole
        .pointer(pointer)
        .cloned()
        .ok_or_else(|| format!("`$ref`: `{path}` has nothing at `{pointer}`"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn files(list: &[(&str, &str)]) -> BTreeMap<String, String> {
        list.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    #[test]
    fn kinds_and_ops_come_from_their_own_files() {
        let found = assemble(&files(&[
            (
                "plugin.json",
                r#"{"id": "p", "name": "P", "version": "1",
                    "generators": [{"script": "g.luau", "kinds": ["tree"]}]}"#,
            ),
            (
                "kinds/tree.json",
                r#"{"schema": {"type": "object"}, "solid": true}"#,
            ),
            ("kinds/tree.md", "A tree.\n"),
            ("kinds/tree.luau", "return function(data) end"),
            ("ops/grow.json", r#"{"params_schema": {"type": "object"}}"#),
            ("ops/grow.md", "Grows."),
        ]))
        .unwrap();
        let doc = &found.generators[0].kind_docs["tree"];
        assert_eq!(doc.about, "A tree.");
        assert!(doc.solid);
        assert_eq!(doc.validate.as_deref(), Some("kinds/tree.luau"));
        assert_eq!(found.ops[0].id, "grow");
        assert_eq!(found.ops[0].script, "ops/grow.luau");
        assert_eq!(found.ops[0].about, "Grows.");
    }

    #[test]
    fn a_ref_takes_the_part_it_names_and_the_keys_beside_it_win() {
        let found = assemble(&files(&[
            (
                "plugin.json",
                r#"{"id": "p", "name": "P", "version": "1",
                    "generators": [{"script": "g.luau", "kinds": ["tree"]}]}"#,
            ),
            (
                "kinds/tree.json",
                r##"{"schema": {"type": "object", "properties": {
                    "species": {"$ref": "schemas/plants.json#/species", "description": "Which."}}}}"##,
            ),
            (
                "schemas/plants.json",
                r#"{"species": {"type": "string", "description": "Any.", "default": {"$ref": "schemas/default.json"}}}"#,
            ),
            ("schemas/default.json", r#""oak""#),
        ]))
        .unwrap();
        let species = &found.generators[0].kind_docs["tree"].schema["properties"]["species"];
        assert_eq!(species["type"], "string");
        assert_eq!(species["description"], "Which.");
        assert_eq!(species["default"], "oak");
    }

    #[test]
    fn a_ref_loop_is_refused() {
        let found = assemble(&files(&[
            (
                "plugin.json",
                r#"{"id": "p", "name": "P", "version": "1", "about": {"$ref": "a.json"}}"#,
            ),
            ("a.json", r#"{"$ref": "a.json"}"#),
        ]));
        assert!(found.is_err_and(|e| e.contains("loop")));
    }

    #[test]
    fn what_plugin_json_declares_wins() {
        let found = assemble(&files(&[
            (
                "plugin.json",
                r#"{"id": "p", "name": "P", "version": "1",
                    "ops": [{"id": "grow", "script": "x.luau", "about": "Inline."}]}"#,
            ),
            ("ops/grow.json", r#"{"params_schema": {}}"#),
        ]))
        .unwrap();
        assert_eq!(found.ops.len(), 1);
        assert_eq!(found.ops[0].about, "Inline.");
    }
}
