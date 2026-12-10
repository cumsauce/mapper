//! What a plugin adds to an editor's UI, as data: tools (actions with typed
//! settings) and where they go (toolbar entries and flyouts, strips,
//! sections with setting and bound fields, menu entries, modes). Nothing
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
    /// Edit modes: a choice in the mode menu that swaps the tool column for
    /// the mode's own tools.
    #[serde(default)]
    pub modes: Vec<Mode>,
}

/// A mode of its own. While it is chosen the core tools (move, brush, add
/// entity) are off and the tool column holds `tools`; the Inspector keeps
/// its sections.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Mode {
    pub id: String,
    pub name: String,
    pub tools: Vec<String>,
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
            || self.modes.iter().any(|m| m.tools.iter().any(is))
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
            default: Value::Null,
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
    /// A `.luau` file in the plugin folder.
    pub script: String,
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

#[derive(Clone, Debug, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct Param {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: ParamKind,
    pub label: String,
    pub default: Value,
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
    for mode in &c.modes {
        if !plain_id(&mode.id) || !ids.insert(("mode", &mode.id)) {
            return Err(format!("mode id `{}` is invalid or repeated", mode.id));
        }
        for tool in &mode.tools {
            known("a mode", tool)?;
        }
    }
    Ok(())
}
