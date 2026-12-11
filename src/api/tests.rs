//! The declarations match what the sandboxes really offer, and the files
//! rendered from them are current.
use super::*;
use crate::{Project, generate::Generator};
use std::collections::BTreeSet;

/// The names the standard library puts in a fresh Luau state.
fn standard() -> String {
    let lua = mlua::Lua::new();
    let mut names: Vec<String> = lua
        .globals()
        .pairs::<String, mlua::Value>()
        .filter_map(|pair| pair.ok().map(|(k, _)| k))
        // Sandboxes replace `require` with their own.
        .filter(|k| k != "require")
        .map(|k| format!("{k:?}"))
        .collect();
    names.sort();
    names.join(", ")
}

/// Luau that lists every global the sandbox adds (`geo.area`, `noise`)
/// and appends `extra`, then raises the list as its error.
fn walker(extra: &str) -> String {
    format!(
        r#"
local base = {{}}
for _, name in {{ {std} }} do base[name] = true end
local found = {{}}
local function members(prefix, t)
  local any = false
  for k, v in t do
    if type(k) == "string" then
      any = true
      table.insert(found, prefix .. k)
    end
  end
  return any
end
local g = _G
local mt = getmetatable(g)
if type(mt) == "table" and type(mt.__index) == "table" then g = mt.__index end
for k, v in g do
  if not base[k] then
    if not (type(v) == "table" and members(k .. ".", v)) then table.insert(found, k) end
  end
end
{extra}
table.sort(found)
error("<<" .. table.concat(found, ",") .. ">>", 0)
"#,
        std = standard()
    )
}

fn listed(error: &str) -> BTreeSet<String> {
    let inner = error
        .split_once("<<")
        .and_then(|(_, rest)| rest.split_once(">>"))
        .map_or("", |(list, _)| list);
    inner
        .split(',')
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn declared(sandbox: &Sandbox, holders: bool) -> BTreeSet<String> {
    sandbox
        .items
        .iter()
        .filter(|i| holders || !i.name.starts_with(|c: char| c.is_uppercase()))
        .map(|i| i.name.to_owned())
        .collect()
}

fn same(what: &str, declared: BTreeSet<String>, found: BTreeSet<String>) {
    let missing: Vec<_> = found.difference(&declared).collect();
    let stale: Vec<_> = declared.difference(&found).collect();
    assert!(
        missing.is_empty() && stale.is_empty(),
        "{what}: not declared in src/api: {missing:?}; declared but not offered: {stale:?}"
    );
}

#[test]
fn script_globals_are_all_declared() {
    let mut project = Project::new("t");
    let methods: Vec<String> = script()
        .items
        .iter()
        .filter_map(|i| i.name.strip_prefix("Space:"))
        .map(|m| format!("{m:?}"))
        .collect();
    let extra = format!(
        r#"
local s = map.space()
for _, m in {{ {} }} do if s[m] ~= nil then table.insert(found, "Space:" .. m) end end
"#,
        methods.join(", ")
    );
    let error = crate::script::run(
        &mut project,
        &walker(&extra),
        &serde_json::json!({}),
        0,
        &Default::default(),
        Some("run-1"),
        &mut Default::default(),
    )
    .expect_err("the walker raises its list");
    same("script", declared(&script(), true), listed(&error));
}

#[test]
fn generator_globals_are_all_declared() {
    let sandbox = generator();
    let methods: Vec<String> = sandbox
        .items
        .iter()
        .filter_map(|i| i.name.strip_prefix("Draw:"))
        .map(|m| format!("{m:?}"))
        .collect();
    let extra = format!(
        r#"
for k, v in ctx do if type(k) == "string" then table.insert(found, "Ctx." .. k) end end
for k, v in ctx.out do if type(k) == "string" then table.insert(found, "Out." .. k) end end
local d = draw.new()
for _, m in {{ {} }} do if d[m] ~= nil then table.insert(found, "Draw:" .. m) end end
"#,
        methods.join(", ")
    );
    let generator = Generator {
        plugin: "probe".into(),
        kinds: vec!["probe".into()],
        entry: format!("return function(ctx)\n{}\nend", walker(&extra)),
        modules: Default::default(),
        per_entity: false,
        shards: false,
        docs: Default::default(),
        validator: None,
        kind_validators: Default::default(),
        exports: Vec::new(),
    };
    let error = match crate::generate::run(&Project::new("t"), &generator) {
        Err(error) => error,
        Ok(_) => panic!("the walker raises its list"),
    };
    same("generator", declared(&sandbox, true), listed(&error));
}

fn current(path: &str, text: &str) {
    if let Err(error) = reference::current(path, text) {
        panic!("{error}");
    }
}

#[test]
fn reference_is_current() {
    let sandboxes = sandboxes();
    current(
        "docs/reference/luau.md",
        &reference::luau_markdown(&sandboxes),
    );
    current(
        "docs/reference/plugin-json.md",
        &reference::plugin_markdown(),
    );
    for sandbox in &sandboxes {
        current(
            &format!("types/{}.d.luau", sandbox.id),
            &reference::definitions(sandbox),
        );
    }
}

#[test]
fn schemas_become_luau_types() {
    use serde_json::json;
    let schema = json!({
        "type": "object",
        "required": ["id"],
        "properties": {
            "id": {"type": "string", "description": "Stable."},
            "floors": {"type": ["integer", "null"]},
            "roof": {"enum": ["gable", "hip"]},
            "at": {"type": "array", "items": {"type": "number"}},
            "kind": {"$ref": "#/$defs/Kind"}
        },
        "$defs": {"Kind": {"oneOf": [
            {"type": "object", "properties": {"type": {"const": "a"}}, "required": ["type"]},
            {"type": "object", "properties": {"type": {"const": "b"}}, "required": ["type"]}
        ]}}
    });
    assert_eq!(
        luau_type::inline(&schema),
        "{ at: {number}?, floors: number?, id: string, kind: Kind?, roof: (\"gable\" | \"hip\")? }"
    );
    let mut types = luau_type::Types::default();
    types.add("Thing", &schema);
    let kind = &types.named["Kind"].1;
    assert!(
        kind.contains("type: \"a\"") && kind.contains(" | "),
        "{kind}"
    );
    assert!(
        types.named["Thing"]
            .1
            .contains("\t--- Stable.\n\tid: string,")
    );
}
