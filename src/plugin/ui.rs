//! What a plugin adds to an editor's UI, as data: tools (actions with typed
//! settings) and where they go (toolbar entries and flyouts, strips,
//! sections with setting and bound fields, menu entries). Nothing
//! here knows about maps; the editor draws it and runs the tools. This is the
//! part meant to move to slopkit once a second editor uses it.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

/// The menus a plugin may add entries to.
pub const MENUS: [&str; 2] = ["file", "view"];

/// Where a plugin puts its tools in the editor. Each entry names tools of the
/// manifest by id; a tool's own `place` is a shorthand for one entry here.
/// Everything is data, so nothing runs until a person uses it, and it all
/// goes away when the project stops using the plugin.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Contributes {
    /// Buttons in the tool column.
    #[serde(default)]
    pub toolbar: Vec<ToolbarEntry>,
    /// Named groups of tools, each its own strip in the tool column.
    #[serde(default)]
    pub strips: Vec<Strip>,
    /// Sections of the Inspector, for selections of some kinds.
    #[serde(default)]
    pub inspector: Vec<Section>,
    /// Sections of the World tab.
    #[serde(default)]
    pub world: Vec<Section>,
    /// Sections of the Assets tab.
    #[serde(default)]
    pub assets: Vec<Section>,
    /// Entries in the menus.
    #[serde(default)]
    pub menus: Vec<MenuItem>,
}

impl Contributes {
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    fn mentions(&self, tool: &str) -> bool {
        let is = |t: &String| t == tool;
        self.toolbar
            .iter()
            .any(|e| is(&e.tool) || e.subtools.iter().any(is))
            || self.strips.iter().any(|s| s.tools.iter().any(is))
            || self
                .inspector
                .iter()
                .chain(&self.world)
                .chain(&self.assets)
                .any(|s| s.tools.iter().any(is) || s.fields.iter().any(|f| is(&f.tool)))
            || self.menus.iter().any(|m| is(&m.tool))
    }
}

/// What a plugin puts in the editor: `contributes`, plus each tool it does
/// not name, placed by the tool's own `place`.
pub fn placements(tools: &[Tool], contributes: &Contributes) -> Contributes {
    let mut all = contributes.clone();
    let mut loose: BTreeMap<&str, Vec<&Tool>> = BTreeMap::new();
    for tool in tools.iter().filter(|t| !contributes.mentions(&t.id)) {
        let place = tool.place.unwrap_or_default();
        let name = match place {
            Place::Toolbar => "toolbar",
            Place::Inspector => "inspector",
            Place::World => "world",
            Place::Assets => "assets",
            Place::Menu => "menu",
        };
        loose.entry(name).or_default().push(tool);
    }
    let ids = |tools: &[&Tool]| tools.iter().map(|t| t.id.clone()).collect::<Vec<_>>();
    for (place, tools) in loose {
        match place {
            "toolbar" => all.toolbar.extend(tools.iter().map(|t| ToolbarEntry {
                tool: t.id.clone(),
                fields: Vec::new(),
                subtools: Vec::new(),
            })),
            "menu" => all.menus.extend(tools.iter().map(|t| MenuItem {
                menu: "file".into(),
                label: format!("{}…", t.name),
                tool: t.id.clone(),
            })),
            _ => {
                let section = Section {
                    id: "tools".into(),
                    title: "PLUGINS".into(),
                    applies_to: Vec::new(),
                    tools: ids(&tools),
                    fields: Vec::new(),
                    bound: Vec::new(),
                };
                if place == "inspector" {
                    all.inspector.push(section);
                } else if place == "assets" {
                    all.assets.push(section);
                } else {
                    all.world.push(section);
                }
            }
        }
    }
    all
}

/// One button in the tool column. `subtools` are tools a flyout under it
/// offers (one level).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ToolbarEntry {
    pub tool: String,
    /// Settings of the tool (by id) shown as controls in the button's flyout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub id: String,
    pub name: String,
    pub tools: Vec<String>,
    /// Its buttons pick their tool as the active tool, instead of running
    /// it: a click or drag in the view then runs it there.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pick: bool,
}

/// A titled group of tool buttons in the Inspector or the World tab.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Section {
    pub id: String,
    pub title: String,
    /// Entity kinds this section is for (Inspector only); empty means any.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub applies_to: Vec<String>,
    #[serde(default)]
    pub tools: Vec<String>,
    /// Controls for tool settings, shown above the buttons. A tool run from
    /// anywhere in the editor uses the values set here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<FieldRef>,
    /// Controls that edit the selected entity itself (Inspector only), each an
    /// ordinary edit of one value in its `kind`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bound: Vec<Bound>,
}

/// A control for one value of the selected entity's `kind`.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Bound {
    /// Where the value is in the kind: `facade.floors`.
    pub path: String,
    pub label: String,
    #[serde(rename = "type")]
    pub kind: ParamKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

impl Bound {
    /// The control as a setting, which parses and checks what is typed.
    pub fn param(&self) -> Param {
        Param {
            id: self.path.clone(),
            kind: self.kind,
            label: self.label.clone(),
            about: String::new(),
            default: Value::Null,
            optional: false,
            min: self.min,
            max: self.max,
            options: self.options.clone(),
        }
    }
}

/// One setting of a tool shown as a control; with no `param`, all of the
/// tool's settings.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct FieldRef {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
}

/// An entry in a menu that runs a tool.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    /// `file` or `view`.
    pub menu: String,
    pub label: String,
    pub tool: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Tool {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub about: String,
    /// A `.luau` file in the plugin folder. Give `script` or `op`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script: Option<String>,
    /// An op of this plugin the tool runs instead of a script (`city_fill`,
    /// or `city/city_fill`), as `shape_map` would with the tool's settings.
    /// Its settings are the op's `params_schema` properties (see
    /// [`params_from_schema`]), less `id` and `seed`, which the run fills.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub op: Option<String>,
    /// For an `op` tool: what its settings start at, over the schema's own
    /// `default`s.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub defaults: serde_json::Map<String, Value>,
    /// Its settings. An `op` tool's come from the op; leave them out.
    #[serde(default)]
    pub params: Vec<Param>,
    /// Where the editor offers the tool, when `contributes` does not place it:
    /// the World tab if left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Place>,
    /// Its button's icon: the name of an editor icon (`house`, `route`) or a
    /// PNG or SVG file in the plugin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
}

/// A part of the editor that can hold a plugin tool.
#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    Serialize,
    Deserialize,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The tool column on the left of the viewport.
    Toolbar,
    /// The Inspector, while something is selected.
    Inspector,
    /// The World tab.
    #[default]
    World,
    /// The Assets tab.
    Assets,
    /// The File menu.
    Menu,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ParamKind,
    pub label: String,
    /// What it does, shown as the control's tooltip.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub about: String,
    /// `null` for an `optional` setting left unset.
    pub default: Value,
    /// It may be unset (`null`): the tool's args then leave it out.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub optional: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max: Option<f64>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum ParamKind {
    Number,
    Integer,
    Boolean,
    String,
    Choice,
    /// `[x, z]` on the ground.
    Point,
}

impl Param {
    pub fn check(&self, value: &Value) -> Result<(), String> {
        if self.optional && value.is_null() {
            return Ok(());
        }
        let ranged =
            |n: f64| self.min.is_none_or(|min| n >= min) && self.max.is_none_or(|max| n <= max);
        let fits = match self.kind {
            ParamKind::Number => value.as_f64().is_some_and(ranged),
            ParamKind::Integer => value.as_f64().is_some_and(|n| n.fract() == 0. && ranged(n)),
            ParamKind::Boolean => value.is_boolean(),
            ParamKind::String => value.is_string(),
            ParamKind::Choice => value
                .as_str()
                .is_some_and(|s| self.options.iter().any(|o| o == s)),
            ParamKind::Point => value
                .as_array()
                .is_some_and(|p| p.len() == 2 && p.iter().all(Value::is_number)),
        };
        if fits {
            return Ok(());
        }
        let mut wanted = format!("{:?}", self.kind).to_lowercase();
        if !self.options.is_empty() {
            wanted = format!("one of {}", self.options.join(", "));
        }
        if self.min.is_some() || self.max.is_some() {
            let bound = |v: Option<f64>| v.map_or(String::new(), |v| v.to_string());
            wanted += &format!(" in {}..{}", bound(self.min), bound(self.max));
        }
        Err(format!("`{}` must be {wanted}, not {value}", self.id))
    }
}

impl Param {
    /// A value typed into a control, checked like any other.
    pub fn parse(&self, text: &str) -> Result<Value, String> {
        let text = text.trim();
        if self.optional && text.is_empty() {
            return Ok(Value::Null);
        }
        let number = |t: &str| {
            t.trim()
                .parse::<f64>()
                .map_err(|_| format!("`{}` needs a number", self.id))
        };
        let value = match self.kind {
            ParamKind::Number => serde_json::json!(number(text)?),
            ParamKind::Integer => serde_json::json!(number(text)?.round() as i64),
            ParamKind::Boolean => Value::Bool(matches!(text, "true" | "on" | "yes")),
            ParamKind::String | ParamKind::Choice => Value::String(text.to_owned()),
            ParamKind::Point => {
                let inner = text.trim_matches(|c| c == '[' || c == ']');
                let parts: Vec<_> = inner.split(',').collect();
                if parts.len() != 2 {
                    return Err(format!("`{}` needs x, z", self.id));
                }
                serde_json::json!([number(parts[0])?, number(parts[1])?])
            }
        };
        self.check(&value)?;
        Ok(value)
    }
}

/// Arguments an `op` tool's run fills itself when the op takes them: `id`
/// is the run's name, `seed` a draw from the run's seed.
pub const RUN_ARGS: [&str; 2] = ["id", "seed"];

/// The settings a JSON Schema object's properties make, in property order:
/// `number`/`integer` (with `minimum`/`maximum`), `boolean`, `string`, a
/// string `enum` (a choice) and an array of exactly 2 numbers (a point).
/// Other properties have no setting and are left out. `title` (else the
/// name) labels a setting, `description` is its `about`. A valid `default`
/// is kept; a required property without one starts at zero, the empty
/// string or the first option, and any other is `optional`, unset.
/// `null` in a `type` list or an `enum` is allowed and otherwise ignored.
pub fn params_from_schema(schema: &Value) -> Vec<Param> {
    let Some(properties) = schema.get("properties").and_then(Value::as_object) else {
        return Vec::new();
    };
    let required: BTreeSet<&str> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    properties
        .iter()
        .filter_map(|(id, property)| param_of(id, property, required.contains(id.as_str())))
        .collect()
}

fn param_of(id: &str, property: &Value, required: bool) -> Option<Param> {
    let types: Vec<&str> = match property.get("type") {
        Some(Value::String(t)) => vec![t.as_str()],
        Some(Value::Array(list)) => list.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    };
    let types: Vec<&str> = types.into_iter().filter(|t| *t != "null").collect();
    let number = |key: &str| property.get(key).and_then(Value::as_f64);
    let mut options = Vec::new();
    let kind = if let Some(values) = property.get("enum") {
        let values = values.as_array()?;
        if !values.iter().all(|v| v.is_string() || v.is_null())
            || types.iter().any(|t| *t != "string")
        {
            return None;
        }
        options = values
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        if options.is_empty() {
            return None;
        }
        ParamKind::Choice
    } else {
        match types.as_slice() {
            ["number"] => ParamKind::Number,
            ["integer"] => ParamKind::Integer,
            ["boolean"] => ParamKind::Boolean,
            ["string"] => ParamKind::String,
            ["array"] => {
                let items = property.get("items").and_then(|i| i.get("type"));
                let numeric = items.is_some_and(|t| t == "number" || t == "integer");
                if !(numeric && number("minItems") == Some(2.) && number("maxItems") == Some(2.)) {
                    return None;
                }
                ParamKind::Point
            }
            _ => return None,
        }
    };
    let ranged = matches!(kind, ParamKind::Number | ParamKind::Integer);
    let text = |key: &str| property.get(key).and_then(Value::as_str);
    let mut param = Param {
        id: id.to_owned(),
        kind,
        label: text("title").map_or_else(|| label_of(id), str::to_owned),
        about: text("description").unwrap_or_default().to_owned(),
        default: Value::Null,
        optional: false,
        min: number("minimum").filter(|_| ranged),
        max: number("maximum").filter(|_| ranged),
        options,
    };
    let given = property
        .get("default")
        .filter(|d| !d.is_null() && param.check(d).is_ok());
    match given {
        Some(default) => param.default = default.clone(),
        None if required => param.default = zero(&param),
        None => param.optional = true,
    }
    param.check(&param.default).is_ok().then_some(param)
}

/// Where a required setting with no default starts.
fn zero(param: &Param) -> Value {
    let low = param.min.unwrap_or(f64::MIN);
    let high = param.max.unwrap_or(f64::MAX);
    match param.kind {
        ParamKind::Number => serde_json::json!(0f64.clamp(low, high.max(low))),
        ParamKind::Integer => {
            serde_json::json!(0f64.clamp(low.ceil(), high.floor().max(low.ceil())) as i64)
        }
        ParamKind::Boolean => Value::Bool(false),
        ParamKind::String => Value::String(String::new()),
        ParamKind::Choice => Value::String(param.options[0].clone()),
        ParamKind::Point => serde_json::json!([0., 0.]),
    }
}

/// `water_level` → `Water level`.
fn label_of(id: &str) -> String {
    let words = id.replace(['_', '-'], " ");
    let mut chars = words.chars();
    chars
        .next()
        .map(|c| c.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

/// The plugin and name of the op an `op` tool of `plugin` runs: `fill` or
/// `<plugin>/fill` is its own plugin's, `<other>/fill` another's (one it
/// depends on, or any in use: the tool is checked when it runs).
pub fn op_of<'a>(op: &'a str, plugin: &'a str) -> (&'a str, &'a str) {
    op.split_once('/').unwrap_or((plugin, op))
}

/// Checks that each tool has a `script` or an `op`, not both, and gives each
/// `op` tool its settings from the op's `params_schema` (`schema_of` finds
/// an op of the plugin by id), with its `defaults` applied. Run it on a
/// manifest before checking its settings and `contributes`; running it again
/// changes nothing.
pub fn derive_params<'a>(
    plugin: &str,
    tools: &mut [Tool],
    schema_of: impl Fn(&str) -> Option<&'a Value>,
) -> Result<(), String> {
    for tool in tools {
        let at = |e: String| format!("tool `{}`: {e}", tool.id);
        let op = match (&tool.script, &tool.op) {
            (Some(_), None) if tool.defaults.is_empty() => continue,
            (Some(_), None) => return Err(at("`defaults` is for an `op` tool".into())),
            (None, Some(op)) => op.clone(),
            _ => return Err(at("give a `script` or an `op`".into())),
        };
        let (owner, name) = op_of(&op, plugin);
        if owner != plugin {
            // Another plugin's op: its settings are written out in `params`.
            continue;
        }
        let schema = schema_of(name).ok_or_else(|| at(format!("no op `{op}`")))?;
        let mut params: Vec<Param> = params_from_schema(schema)
            .into_iter()
            .filter(|p| !RUN_ARGS.contains(&p.id.as_str()))
            .collect();
        for (key, value) in &tool.defaults {
            let param = params
                .iter_mut()
                .find(|p| &p.id == key)
                .ok_or_else(|| at(format!("`defaults` names `{key}`, not a setting of `{op}`")))?;
            param
                .check(value)
                .map_err(|e| at(format!("defaults: {e}")))?;
            param.default = value.clone();
        }
        if !tool.params.is_empty() && tool.params != params {
            return Err(at(
                "an `op` tool's settings come from its op: leave out `params`".into(),
            ));
        }
        tool.params = params;
    }
    Ok(())
}

pub(crate) fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c))
}

/// Every name in `contributes` must be a tool of the plugin, ids must not
/// repeat, and a flyout is one level deep.
pub fn check(all_tools: &[Tool], c: &Contributes) -> Result<(), String> {
    let tools: BTreeSet<&str> = all_tools.iter().map(|t| t.id.as_str()).collect();
    let known = |at: &str, tool: &String| {
        if tools.contains(tool.as_str()) {
            Ok(())
        } else {
            Err(format!(
                "{at} names `{tool}`, which is not a tool of this plugin"
            ))
        }
    };
    let mut seen = BTreeSet::new();
    for entry in &c.toolbar {
        known("toolbar", &entry.tool)?;
        for field in &entry.fields {
            let has = all_tools
                .iter()
                .any(|t| t.id == entry.tool && t.params.iter().any(|p| &p.id == field));
            if !has {
                return Err(format!(
                    "toolbar field `{}.{field}` is not a setting",
                    entry.tool
                ));
            }
        }
        if !seen.insert(&entry.tool) {
            return Err(format!("toolbar offers `{}` twice", entry.tool));
        }
        for sub in &entry.subtools {
            known("subtools", sub)?;
            if sub == &entry.tool {
                return Err(format!("`{sub}` is a subtool of itself"));
            }
            if c.toolbar
                .iter()
                .any(|e| &e.tool == sub && !e.subtools.is_empty())
            {
                return Err(format!(
                    "subtool `{sub}` has subtools: a flyout is one level"
                ));
            }
        }
    }
    let mut ids = BTreeSet::new();
    for strip in &c.strips {
        if !plain_id(&strip.id) || !ids.insert(("strip", &strip.id)) {
            return Err(format!("strip id `{}` is invalid or repeated", strip.id));
        }
        for tool in &strip.tools {
            known("a strip", tool)?;
        }
    }
    for (place, sections) in [
        ("inspector", &c.inspector),
        ("world", &c.world),
        ("assets", &c.assets),
    ] {
        for section in sections {
            if !plain_id(&section.id) || !ids.insert((place, &section.id)) {
                return Err(format!(
                    "{place} section id `{}` is invalid or repeated",
                    section.id
                ));
            }
            for tool in &section.tools {
                known("a section", tool)?;
            }
            for field in &section.fields {
                known("a field", &field.tool)?;
                let tool = all_tools.iter().find(|t| t.id == field.tool);
                if let Some(param) = &field.param
                    && !tool.is_some_and(|t| t.params.iter().any(|p| &p.id == param))
                {
                    return Err(format!(
                        "field names `{}.{param}`, which is not a setting",
                        field.tool
                    ));
                }
            }
            for bound in &section.bound {
                let ok = !bound.path.is_empty()
                    && bound.path.split('.').all(|p| !p.is_empty())
                    && (bound.kind == ParamKind::Choice) != bound.options.is_empty();
                if !ok {
                    return Err(format!("bound field `{}` is invalid", bound.path));
                }
                if place != "inspector" {
                    return Err("bound fields belong in an inspector section".into());
                }
            }
        }
    }
    for item in &c.menus {
        if !MENUS.contains(&item.menu.as_str()) {
            return Err(format!(
                "menu `{}` is not one a plugin can extend (file, view)",
                item.menu
            ));
        }
        known("a menu entry", &item.tool)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "id": {"type": "string"},
                "seed": {"type": "integer", "minimum": 0},
                "district": {"enum": ["downtown", "midtown"], "description": "What fills it."},
                "count": {"type": "integer", "minimum": 2, "maximum": 9},
                "spacing": {"type": "number", "minimum": 40, "default": 90, "title": "Spacing (m)"},
                "level": {"type": ["boolean", "null"], "default": true},
                "lit": {"type": "number"},
                "shore": {"enum": ["quay", "beach", null]},
                "near": {"type": ["array", "null"], "items": {"type": "number"},
                         "minItems": 2, "maxItems": 2},
                "within": {"type": "array", "items": {"type": "number"},
                           "minItems": 4, "maxItems": 4},
                "lines": {"type": "array", "items": {"type": "integer"}},
                "style": {"type": "object"},
                "mixed": {"enum": ["a", 1]},
                "name": {"type": "string"}
            },
            "required": ["id", "district", "count"]
        })
    }

    fn find<'a>(params: &'a [Param], id: &str) -> &'a Param {
        params.iter().find(|p| p.id == id).unwrap()
    }

    #[test]
    fn schema_properties_become_settings() {
        let params = params_from_schema(&schema());
        let ids: Vec<&str> = params.iter().map(|p| p.id.as_str()).collect();
        // Arrays other than points, objects and mixed enums have no setting.
        for skipped in ["within", "lines", "style", "mixed"] {
            assert!(!ids.contains(&skipped), "{skipped}");
        }
        let district = find(&params, "district");
        assert_eq!(district.kind, ParamKind::Choice);
        assert_eq!(district.options, ["downtown", "midtown"]);
        assert_eq!(district.default, "downtown");
        assert_eq!(district.about, "What fills it.");
        assert!(!district.optional);
        let count = find(&params, "count");
        assert_eq!(count.kind, ParamKind::Integer);
        assert_eq!((count.min, count.max), (Some(2.), Some(9.)));
        assert_eq!(count.default, 2);
        let spacing = find(&params, "spacing");
        assert_eq!(spacing.kind, ParamKind::Number);
        assert_eq!(spacing.label, "Spacing (m)");
        assert_eq!(spacing.default, 90);
        assert_eq!(find(&params, "level").default, true);
        assert_eq!(find(&params, "id").default, "");
        let lit = find(&params, "lit");
        assert!(lit.optional && lit.default.is_null());
        assert!(lit.check(&Value::Null).is_ok());
        assert_eq!(lit.parse(" ").unwrap(), Value::Null);
        let shore = find(&params, "shore");
        assert_eq!(shore.options, ["quay", "beach"]);
        assert!(shore.optional);
        let near = find(&params, "near");
        assert_eq!(near.kind, ParamKind::Point);
        assert_eq!(near.label, "Near");
        assert_eq!(find(&params, "name").kind, ParamKind::String);
        assert!(params.iter().all(|p| p.check(&p.default).is_ok()));
        assert!(params_from_schema(&Value::Null).is_empty());
    }

    #[test]
    fn a_required_setting_with_no_default_is_not_optional() {
        let params = params_from_schema(&schema());
        assert!(find(&params, "count").check(&Value::Null).is_err());
    }

    fn tool(extra: Value) -> Tool {
        let mut fields = json!({"id": "t", "name": "T"});
        fields
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(fields).unwrap()
    }

    #[test]
    fn an_op_tool_takes_its_settings_from_the_op() {
        let schema = schema();
        let of = |op: &str| (op == "fill").then_some(&schema);
        let mut tools = [tool(
            json!({"op": "city/fill", "defaults": {"district": "midtown"}}),
        )];
        derive_params("city", &mut tools, of).unwrap();
        let params = tools[0].params.clone();
        // The run fills `id` and `seed`.
        assert!(params.iter().all(|p| !RUN_ARGS.contains(&p.id.as_str())));
        assert_eq!(find(&params, "district").default, "midtown");
        // Again changes nothing.
        derive_params("city", &mut tools, of).unwrap();
        assert_eq!(tools[0].params, params);
        let refused = |extra: Value| derive_params("city", &mut [tool(extra)], of).unwrap_err();
        // Another plugin's op is checked when the tool runs; its settings are written out.
        let mut foreign = [tool(json!({"op": "other/fill"}))];
        derive_params("city", &mut foreign, of).unwrap();
        assert!(foreign[0].params.is_empty());
        assert!(refused(json!({"op": "nope"})).contains("no op"));
        assert!(refused(json!({})).contains("`script` or an `op`"));
        assert!(refused(json!({"op": "fill", "script": "t.luau"})).contains("`script` or an `op`"));
        assert!(refused(json!({"op": "fill", "defaults": {"x": 1}})).contains("`x`"));
        assert!(refused(json!({"op": "fill", "defaults": {"count": 1}})).contains("count"));
        assert!(
            refused(json!({"script": "t.luau", "defaults": {"count": 3}})).contains("defaults")
        );
        let declared = json!({"op": "fill", "params": [
            {"id": "n", "type": "integer", "label": "N", "default": 1}]});
        assert!(refused(declared).contains("leave out `params`"));
        let mut script = [tool(json!({"script": "t.luau"}))];
        derive_params("city", &mut script, of).unwrap();
        assert!(script[0].params.is_empty());
    }
}
