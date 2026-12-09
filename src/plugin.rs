//! Plugins: folders of Luau tools with a manifest. They are installed once for
//! the user and enabled per project, so a project can name plugins but never
//! bring code with it. See `docs/plugins.md`.
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Component, Path, PathBuf},
};

pub const MANIFEST: &str = "plugin.json";
pub const PROJECT_FILE: &str = "mapper.project.json";
/// All of a plugin's sources together.
const SIZE: u64 = 4 << 20;
/// The largest icon a plugin may ship.
pub const ICON_SIZE: u64 = 256 << 10;
/// The registration format this build reads.
pub const API: u32 = 1;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Manifest {
    /// Names the install folder and is what projects record.
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub about: String,
    /// The registration format (`contributes`) the plugin is written for.
    #[serde(default = "api")]
    pub api: u32,
    /// A PNG or SVG file in the plugin folder, shown in Settings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default)]
    pub tools: Vec<Tool>,
    /// Where the editor offers the tools: buttons, strips, sections, menus.
    #[serde(default, skip_serializing_if = "Contributes::is_empty")]
    pub contributes: Contributes,
    /// Scripts that build the entity kinds this plugin defines.
    #[serde(default)]
    pub generators: Vec<GeneratorDecl>,
    /// Shaping ops this plugin adds, run with `shape_map` like core ones.
    #[serde(default)]
    pub ops: Vec<OpDecl>,
    /// Read-only reports on the map in this plugin's terms, run with
    /// `plugin_report`.
    #[serde(default)]
    pub reports: Vec<ReportDecl>,
}

fn api() -> u32 {
    API
}

/// Where a plugin puts its tools in the editor. Each entry names tools of the
/// manifest by id; a tool's own `place` is a shorthand for one entry here.
/// Everything is data, so nothing runs until a person uses it, and it all
/// goes away when the project stops using the plugin.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq)]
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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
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
        self.toolbar.iter().any(|e| is(&e.tool) || e.subtools.iter().any(is))
            || self.strips.iter().any(|s| s.tools.iter().any(is))
            || self
                .inspector
                .iter()
                .chain(&self.world)
                .any(|s| s.tools.iter().any(is) || s.fields.iter().any(|f| is(&f.tool)))
            || self.menus.iter().any(|m| is(&m.tool))
            || self.modes.iter().any(|m| m.tools.iter().any(is))
    }
}

impl Manifest {
    /// What the plugin puts in the editor: `contributes`, plus each tool it
    /// does not name, placed by the tool's own `place`.
    pub fn placements(&self) -> Contributes {
        let mut all = self.contributes.clone();
        let mut loose: BTreeMap<&str, Vec<&Tool>> = BTreeMap::new();
        for tool in self.tools.iter().filter(|t| !self.contributes.mentions(&t.id)) {
            let place = tool.place.unwrap_or_default();
            let name = match place {
                Place::Toolbar => "toolbar",
                Place::Inspector => "inspector",
                Place::World => "world",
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
                    } else {
                        all.world.push(section);
                    }
                }
            }
        }
        all
    }
}

/// One button in the tool column. `subtools` are tools a flyout under it
/// offers (one level).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ToolbarEntry {
    pub tool: String,
    /// Settings of the tool (by id) shown as controls in the button's flyout.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub subtools: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Strip {
    pub id: String,
    pub name: String,
    pub tools: Vec<String>,
}

/// A titled group of tool buttons in the Inspector or the World tab.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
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
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct FieldRef {
    pub tool: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub param: Option<String>,
}

/// An entry in a menu that runs a tool.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct MenuItem {
    /// `file` or `view`.
    pub menu: String,
    pub label: String,
    pub tool: String,
}

/// A report written in Luau: `script` returns `function(args)`, which reads
/// the map through `map` and the generators' results through `generated`,
/// and returns a table.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReportDecl {
    /// Its name, as `report` in `plugin_report`.
    pub id: String,
    /// A `.luau` file in the plugin folder.
    pub script: String,
    /// What it tells, for `describe_op`.
    #[serde(default)]
    pub about: String,
}

/// A shaping op written in Luau: `{"op": id, ...args}` runs `script`, which
/// returns `function(args)` and edits the map through `map`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpDecl {
    /// The op's name, as `op` in `shape_map`. Core ops keep theirs.
    pub id: String,
    /// A `.luau` file in the plugin folder returning `function(args)`.
    pub script: String,
    /// What it does, for `describe_op`.
    #[serde(default)]
    pub about: String,
    /// A JSON Schema object for its arguments, used by `describe_op`, the
    /// `shape_map` schema and to check calls.
    #[serde(default)]
    pub params_schema: Value,
}

/// A script that builds entities of some kinds; see `docs/generators.md`.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GeneratorDecl {
    /// A `.luau` file in the plugin folder returning `function(ctx)`.
    pub script: String,
    /// The `type` values it builds.
    pub kinds: Vec<String>,
    /// Each entity builds on its own, so it runs (and is cached) per entity.
    #[serde(default)]
    pub per_entity: bool,
    /// What each kind is, for `describe_op`, checks and export.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub kind_docs: BTreeMap<String, KindDoc>,
    /// A `.luau` file returning `function(kind, data)`, which returns what is
    /// wrong with an entity's data or nil. It runs after the kind's schema,
    /// for what a schema cannot say, sandboxed and with no map access.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub validate: Option<String>,
    /// Files export writes from the named results the generator publishes
    /// with `ctx.out.data`.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exports: Vec<ExportDecl>,
}

/// A file of generated data that export writes beside the map.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ExportDecl {
    /// The file's name after the map's: `lanes.json` becomes `city.lanes.json`.
    pub file: String,
    /// The results it holds, each a key of the JSON object written. A missing
    /// one is an empty list. Nothing is written when the first is empty.
    pub data: Vec<String>,
}

/// What a plugin says about one of its entity kinds.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KindDoc {
    /// What it is and how to use it, for `describe_op`.
    #[serde(default)]
    pub about: String,
    /// A JSON Schema object for the entity's fields (all but `type`). Every
    /// entity written is checked against it, and the `default` of each field
    /// left out is filled in when an entity is read.
    #[serde(default)]
    pub schema: Value,
    /// The fields of an example entity, for `describe_op`.
    #[serde(default)]
    pub example: Value,
    /// Solid in a game without colliders of its own: export adds what it
    /// builds to the collision mesh.
    #[serde(default)]
    pub solid: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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
}

/// A part of the editor that can hold a plugin tool.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// The tool column on the left of the viewport.
    Toolbar,
    /// The Inspector, while something is selected.
    Inspector,
    /// The World tab.
    #[default]
    World,
    /// The File menu.
    Menu,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq)]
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
    fn check(&self, value: &Value) -> Result<(), String> {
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

fn plain_id(id: &str) -> bool {
    !id.is_empty()
        && !id.starts_with('.')
        && id.len() <= 64
        && id
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-_.".contains(c))
}

/// Whether `script` is a `.luau` file inside `folder`.
fn script_in(folder: &Path, script: &str) -> bool {
    let script = Path::new(script);
    script
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        && script.extension().is_some_and(|e| e == "luau")
        && folder.join(script).is_file()
}

/// Reads and checks the plugin in `folder`.
pub fn read(folder: &Path) -> Result<Manifest, String> {
    let at = folder.join(MANIFEST);
    let text = std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    let manifest: Manifest =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", at.display()))?;
    if !plain_id(&manifest.id) {
        return Err("a plugin id is lowercase letters, digits, `-`, `_` and `.`".into());
    }
    if manifest.api != API {
        return Err(format!("this Mapper reads plugin api {API}, not {}", manifest.api));
    }
    if let Some(icon) = &manifest.icon {
        check_icon(folder, icon)?;
    }
    let mut ops = BTreeSet::new();
    for op in &manifest.ops {
        if !plain_id(&op.id) || op.id.contains(['-', '.']) || !ops.insert(&op.id) {
            return Err(format!("op id `{}` is invalid or repeated", op.id));
        }
        if crate::shaping::is_core(&op.id) {
            return Err(format!("op `{}` is a core op", op.id));
        }
        if !script_in(folder, &op.script) {
            return Err(format!("op `{}`: no script `{}`", op.id, op.script));
        }
        if !(op.params_schema.is_null() || op.params_schema.is_object()) {
            return Err(format!("op `{}`: params_schema is an object", op.id));
        }
    }
    for generator in &manifest.generators {
        if !script_in(folder, &generator.script) {
            return Err(format!("generator: no script `{}`", generator.script));
        }
        if let Some(script) = generator
            .validate
            .as_ref()
            .filter(|s| !script_in(folder, s))
        {
            return Err(format!("generator: no validate script `{script}`"));
        }
        if let Some(kind) = generator
            .kind_docs
            .keys()
            .find(|k| !generator.kinds.contains(k))
        {
            return Err(format!("kind_docs names `{kind}`, which is not in kinds"));
        }
        for (kind, doc) in &generator.kind_docs {
            if !(doc.schema.is_null() || doc.schema.is_object()) {
                return Err(format!("kind `{kind}`: schema is an object"));
            }
        }
    }
    let mut tools = BTreeSet::new();
    for tool in &manifest.tools {
        if !plain_id(&tool.id) || !tools.insert(&tool.id) {
            return Err(format!("tool id `{}` is invalid or repeated", tool.id));
        }
        if !script_in(folder, &tool.script) {
            return Err(format!("tool `{}`: no script `{}`", tool.id, tool.script));
        }
        let mut params = BTreeSet::new();
        for param in &tool.params {
            if !params.insert(&param.id) {
                return Err(format!("tool `{}` repeats `{}`", tool.id, param.id));
            }
            if (param.kind == ParamKind::Choice) == param.options.is_empty() {
                return Err(format!("`{}`: only a choice has options", param.id));
            }
            param
                .check(&param.default)
                .map_err(|e| format!("tool `{}` default: {e}", tool.id))?;
        }
    }
    check_contributes(&manifest)?;
    Ok(manifest)
}

/// Whether `name` is an image a plugin may ship as its icon.
fn image_ext(name: &Path) -> bool {
    name.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("png") || e.eq_ignore_ascii_case("svg"))
}

fn check_icon(folder: &Path, icon: &str) -> Result<(), String> {
    let path = Path::new(icon);
    if !path
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
        || !image_ext(path)
    {
        return Err(format!("icon `{icon}` is a .png or .svg file in the plugin"));
    }
    let meta = std::fs::metadata(folder.join(path))
        .ok()
        .filter(|m| m.is_file())
        .ok_or_else(|| format!("no icon file `{icon}`"))?;
    if meta.len() > ICON_SIZE {
        return Err(format!("icon `{icon}` is over {} KB", ICON_SIZE >> 10));
    }
    Ok(())
}

/// Every name in `contributes` must be a tool of the plugin, ids must not
/// repeat, and a flyout is one level deep.
fn check_contributes(manifest: &Manifest) -> Result<(), String> {
    let c = &manifest.contributes;
    let tools: BTreeSet<&str> = manifest.tools.iter().map(|t| t.id.as_str()).collect();
    let known = |at: &str, tool: &String| {
        if tools.contains(tool.as_str()) {
            Ok(())
        } else {
            Err(format!("{at} names `{tool}`, which is not a tool of this plugin"))
        }
    };
    let mut seen = BTreeSet::new();
    for entry in &c.toolbar {
        known("toolbar", &entry.tool)?;
        for field in &entry.fields {
            let has = manifest
                .tools
                .iter()
                .any(|t| t.id == entry.tool && t.params.iter().any(|p| &p.id == field));
            if !has {
                return Err(format!("toolbar field `{}.{field}` is not a setting", entry.tool));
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
            if c.toolbar.iter().any(|e| &e.tool == sub && !e.subtools.is_empty()) {
                return Err(format!("subtool `{sub}` has subtools: a flyout is one level"));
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
    for (place, sections) in [("inspector", &c.inspector), ("world", &c.world)] {
        for section in sections {
            if !plain_id(&section.id) || !ids.insert((place, &section.id)) {
                return Err(format!("{place} section id `{}` is invalid or repeated", section.id));
            }
            for tool in &section.tools {
                known("a section", tool)?;
            }
            for field in &section.fields {
                known("a field", &field.tool)?;
                let tool = manifest.tools.iter().find(|t| t.id == field.tool);
                if let Some(param) = &field.param
                    && !tool.is_some_and(|t| t.params.iter().any(|p| &p.id == param))
                {
                    return Err(format!("field names `{}.{param}`, which is not a setting", field.tool));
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
        if !matches!(item.menu.as_str(), "file" | "view") {
            return Err(format!("menu `{}` is not one a plugin can extend (file, view)", item.menu));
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

/// Where this user's plugins are installed.
pub fn library() -> Result<PathBuf, String> {
    let set = |name| std::env::var_os(name).filter(|v| !v.is_empty());
    let data = set("FRIENDSLOP_DATA_DIR")
        .map(PathBuf::from)
        .or_else(|| {
            let data = if cfg!(target_os = "macos") {
                "Library/Application Support"
            } else {
                ".local/share"
            };
            set("HOME").map(|home| PathBuf::from(home).join(data))
        })
        .ok_or("no home directory to keep plugins in")?;
    Ok(data.join("friendslop/mapper/plugins"))
}

/// Installed plugins by id, and why any folder was left out.
pub fn installed(library: &Path) -> (BTreeMap<String, Manifest>, Vec<String>) {
    let mut found = BTreeMap::new();
    let mut problems = Vec::new();
    for entry in std::fs::read_dir(library).into_iter().flatten().flatten() {
        let path = entry.path();
        if !path.is_dir() || entry.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        match read(&path) {
            Ok(manifest) if entry.file_name() == manifest.id.as_str() => {
                found.insert(manifest.id.clone(), manifest);
            }
            Ok(manifest) => problems.push(format!(
                "{} holds plugin `{}`; reinstall it",
                path.display(),
                manifest.id
            )),
            Err(error) => problems.push(error),
        }
    }
    (found, problems)
}

/// Copies the manifest, scripts, data files and small images. Links and other
/// files are left behind.
fn copy(from: &Path, to: &Path, room: &mut u64) -> Result<(), String> {
    let fail = |e: std::io::Error| format!("{}: {e}", from.display());
    std::fs::create_dir_all(to).map_err(fail)?;
    for entry in std::fs::read_dir(from).map_err(fail)? {
        let entry = entry.map_err(fail)?;
        let kind = entry.file_type().map_err(fail)?;
        let path = entry.path();
        let name = entry.file_name();
        if name.to_string_lossy().starts_with('.') {
            continue;
        }
        if kind.is_dir() {
            copy(&path, &to.join(&name), room)?;
        } else if kind.is_file()
            && (name == MANIFEST
                || path.extension().is_some_and(|e| e == "luau" || e == "json")
                || (image_ext(&path) && entry.metadata().map_err(fail)?.len() <= ICON_SIZE))
        {
            let size = entry.metadata().map_err(fail)?.len();
            *room = room
                .checked_sub(size)
                .ok_or("a plugin's sources are limited to 4 MB")?;
            std::fs::copy(&path, to.join(&name)).map_err(fail)?;
        }
    }
    Ok(())
}

/// Unpacks a plugin's `.zip` into a fresh folder in `library`. Only the
/// manifest and `.luau` files are read, and nothing leaves the folder.
fn unpack(library: &Path, zip: &Path) -> Result<PathBuf, String> {
    let file = std::fs::File::open(zip).map_err(|e| format!("{}: {e}", zip.display()))?;
    let mut archive = zip::ZipArchive::new(file).map_err(|e| format!("not a zip file: {e}"))?;
    let out = library.join(format!(".unzip.{}", uuid::Uuid::new_v4()));
    let mut room = SIZE;
    let result = (|| {
        for index in 0..archive.len() {
            let mut entry = archive.by_index(index).map_err(|e| e.to_string())?;
            // `enclosed_name` refuses absolute paths and `..`.
            let Some(path) = entry.enclosed_name() else {
                continue;
            };
            let hidden = path
                .components()
                .any(|c| c.as_os_str().to_string_lossy().starts_with('.'));
            let wanted = path
                .file_name()
                .is_some_and(|n| n == MANIFEST || Path::new(n).extension().is_some_and(|e| e == "json"))
                || path.extension().is_some_and(|e| e == "luau")
                || (image_ext(&path) && entry.size() <= ICON_SIZE);
            if entry.is_dir() || hidden || !wanted || path.to_string_lossy().starts_with("__MACOSX")
            {
                continue;
            }
            room = room
                .checked_sub(entry.size())
                .ok_or("a plugin's sources are limited to 4 MB")?;
            let to = out.join(&path);
            std::fs::create_dir_all(to.parent().unwrap_or(&out)).map_err(|e| e.to_string())?;
            let mut file = std::fs::File::create(&to).map_err(|e| e.to_string())?;
            std::io::copy(&mut std::io::Read::take(&mut entry, SIZE), &mut file)
                .map_err(|e| e.to_string())?;
        }
        // The plugin is at the top, or alone in one folder.
        if out.join(MANIFEST).is_file() {
            return Ok(out.clone());
        }
        let mut folders = std::fs::read_dir(&out)
            .map_err(|e| e.to_string())?
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.join(MANIFEST).is_file());
        match (folders.next(), folders.next()) {
            (Some(folder), None) => Ok(folder),
            _ => Err("the zip needs one plugin.json, at its top or in one folder".into()),
        }
    })();
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&out);
    }
    result
}

/// Installs the plugin in `from` (a folder, or a `.zip` of one), replacing an
/// earlier install of its id.
pub fn install(library: &Path, from: &Path) -> Result<Manifest, String> {
    if from.is_file() {
        let folder = unpack(library, from)?;
        let result = install(library, &folder);
        let unzipped = folder
            .ancestors()
            .find(|dir| dir.parent() == Some(library))
            .unwrap_or(&folder);
        let _ = std::fs::remove_dir_all(unzipped);
        return result;
    }
    let manifest = read(from)?;
    let staging = library.join(format!(".{}.{}", manifest.id, uuid::Uuid::new_v4()));
    let result = copy(from, &staging, &mut { SIZE }).and_then(|()| {
        read(&staging)?;
        let target = library.join(&manifest.id);
        if target.exists() {
            std::fs::remove_dir_all(&target).map_err(|e| e.to_string())?;
        }
        std::fs::rename(&staging, &target).map_err(|e| e.to_string())
    });
    if result.is_err() {
        let _ = std::fs::remove_dir_all(&staging);
    }
    result.map(|()| manifest)
}

pub fn remove(library: &Path, id: &str) -> Result<(), String> {
    if !plain_id(id) || !library.join(id).is_dir() {
        return Err(format!("plugin `{id}` is not installed"));
    }
    // Kept in a hidden folder so a removal can be undone with `restore`.
    let trash = library.join(TRASH);
    std::fs::create_dir_all(&trash).map_err(|e| e.to_string())?;
    let _ = std::fs::remove_dir_all(trash.join(id));
    std::fs::rename(library.join(id), trash.join(id)).map_err(|e| e.to_string())
}

/// The JSON files at the top of each plugin enabled in the project holding
/// `folder` (all but the manifest), each an object, merged by file name and
/// then by key with later plugins winning. A plugin's natives read their data
/// this way: the built-in `city` plugin keeps road presets in `roads.json`.
/// Files that do not parse as objects are left out.
pub fn data_files(folder: Option<&Path>) -> BTreeMap<String, serde_json::Map<String, Value>> {
    let mut found: BTreeMap<String, serde_json::Map<String, Value>> = BTreeMap::new();
    let (Some(folder), Ok(library)) = (folder, library()) else {
        return found;
    };
    let Ok((_, settings)) = project(folder) else {
        return found;
    };
    for id in settings.plugins.iter().filter(|id| plain_id(id)) {
        let Ok(entries) = std::fs::read_dir(library.join(id)) else {
            continue;
        };
        let mut files: Vec<_> = entries.flatten().map(|e| e.path()).collect();
        files.sort();
        for path in files {
            let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == MANIFEST || path.extension().is_none_or(|e| e != "json") {
                continue;
            }
            let Some(Value::Object(set)) = std::fs::read_to_string(&path)
                .ok()
                .and_then(|text| serde_json::from_str(&text).ok())
            else {
                continue;
            };
            found.entry(name.to_owned()).or_default().extend(set);
        }
    }
    found
}

thread_local! {
    /// Plugin data files scoped to the running operation; see [`with_data`].
    static DATA: std::cell::RefCell<BTreeMap<String, serde_json::Map<String, Value>>> = Default::default();
}

/// Runs `work` with the data files of the plugins enabled in the project
/// holding `folder` readable through [`data_file`].
pub fn with_data<T>(folder: Option<&Path>, work: impl FnOnce() -> T) -> T {
    let before = DATA.with(|d| d.replace(data_files(folder)));
    let result = work();
    DATA.with(|d| *d.borrow_mut() = before);
    result
}

/// Runs `work` with `files` as the plugin data (for tests).
pub fn with_data_files<T>(
    files: BTreeMap<String, serde_json::Map<String, Value>>,
    work: impl FnOnce() -> T,
) -> T {
    let before = DATA.with(|d| d.replace(files));
    let result = work();
    DATA.with(|d| *d.borrow_mut() = before);
    result
}

/// The merged object of the plugin data file `name` scoped by [`with_data`]
/// (empty outside one).
pub fn data_file(name: &str) -> serde_json::Map<String, Value> {
    DATA.with(|d| d.borrow().get(name).cloned().unwrap_or_default())
}

/// Where removed plugins wait; `installed` ignores it.
const TRASH: &str = ".removed";

/// Bring back a plugin that `remove` took away.
pub fn restore(library: &Path, id: &str) -> Result<(), String> {
    let kept = library.join(TRASH).join(id);
    if !plain_id(id) || !kept.is_dir() || library.join(id).exists() {
        return Err(format!("plugin `{id}` cannot be restored"));
    }
    std::fs::rename(kept, library.join(id)).map_err(|e| e.to_string())
}

/// What a project folder says about itself. Maps in it and below share this.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub name: String,
    /// Ids of the plugins this project uses.
    #[serde(default)]
    pub plugins: BTreeSet<String>,
    /// Kept so that a newer Mapper's settings survive an older one.
    #[serde(flatten)]
    pub other: BTreeMap<String, Value>,
}

/// The project a map's folder belongs to: the nearest folder at or above it
/// with a project file, or else the folder itself.
pub fn project(folder: &Path) -> Result<(PathBuf, Settings), String> {
    let Some(root) = folder
        .ancestors()
        .find(|dir| dir.join(PROJECT_FILE).is_file())
    else {
        return Ok((folder.to_owned(), Settings::default()));
    };
    let at = root.join(PROJECT_FILE);
    let text = std::fs::read_to_string(&at).map_err(|e| format!("{}: {e}", at.display()))?;
    let settings = serde_json::from_str(&text).map_err(|e| format!("{}: {e}", at.display()))?;
    Ok((root.to_owned(), settings))
}

/// Turns a plugin on or off for the project that `folder` belongs to.
pub fn enable(library: &Path, folder: &Path, id: &str, on: bool) -> Result<Settings, String> {
    let (_, mut settings) = project(folder)?;
    if on {
        if !installed(library).0.contains_key(id) {
            return Err(format!("plugin `{id}` is not installed"));
        }
        settings.plugins.insert(id.to_owned());
    } else {
        settings.plugins.remove(id);
    }
    save(folder, settings)
}

/// Writes the project settings for the project that `folder` belongs to.
pub fn save(folder: &Path, mut settings: Settings) -> Result<Settings, String> {
    let (root, _) = project(folder)?;
    if settings.name.is_empty() {
        settings.name = root
            .file_name()
            .map_or_else(Default::default, |n| n.to_string_lossy().into_owned());
    }
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(root.join(PROJECT_FILE), text + "\n").map_err(|e| e.to_string())?;
    Ok(settings)
}

/// A tool ready to run.
pub struct Call {
    pub source: String,
    pub modules: BTreeMap<String, String>,
    pub args: Value,
}

/// Resolves a tool the project has enabled and fills in its parameters.
pub fn call(
    library: &Path,
    folder: &Path,
    plugin: &str,
    tool: &str,
    args: &Value,
) -> Result<Call, String> {
    if let Some(shipped) = crate::generate::builtin_plugins()
        .iter()
        .find(|b| b.manifest.id == plugin)
    {
        let (found, filled) = fill_args(&shipped.manifest, tool, args)?;
        let file = |path: &str| {
            shipped
                .files
                .get(path)
                .cloned()
                .ok_or_else(|| format!("built-in plugin `{plugin}` has no `{path}`"))
        };
        let modules = shipped
            .files
            .iter()
            .filter_map(|(name, text)| {
                let module = name.strip_prefix("lib/")?.strip_suffix(".luau")?;
                (!module.contains('/')).then(|| (module.to_owned(), text.clone()))
            })
            .collect();
        return Ok(Call {
            source: file(&found.script)?,
            modules,
            args: filled,
        });
    }
    if !project(folder)?.1.plugins.contains(plugin) {
        return Err(format!("plugin `{plugin}` is not enabled for this project"));
    }
    if !plain_id(plugin) {
        return Err(format!("`{plugin}` is not a plugin id"));
    }
    let home = library.join(plugin);
    if !home.is_dir() {
        return Err(format!("plugin `{plugin}` is enabled but not installed"));
    }
    let manifest = read(&home)?;
    let (found, filled) = fill_args(&manifest, tool, args)?;
    Ok(Call {
        source: load(&home.join(&found.script))?,
        modules: modules(&home)?,
        args: filled,
    })
}

/// The tool and its checked settings, with defaults for those not given.
fn fill_args<'a>(manifest: &'a Manifest, tool: &str, args: &Value) -> Result<(&'a Tool, Value), String> {
    let plugin = &manifest.id;
    let found = manifest
        .tools
        .iter()
        .find(|t| t.id == tool)
        .ok_or_else(|| format!("plugin `{plugin}` has no tool `{tool}`"))?;
    let given = match args {
        Value::Null => Default::default(),
        Value::Object(map) => map.clone(),
        _ => return Err("`args` is an object".into()),
    };
    if let Some(unknown) = given
        .keys()
        .find(|k| !found.params.iter().any(|p| &p.id == *k))
    {
        return Err(format!("tool `{tool}` has no parameter `{unknown}`"));
    }
    let mut filled = serde_json::Map::new();
    for param in &found.params {
        let value = given.get(&param.id).unwrap_or(&param.default);
        param.check(value)?;
        filled.insert(param.id.clone(), value.clone());
    }
    Ok((found, Value::Object(filled)))
}

fn load(path: &Path) -> Result<String, String> {
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

/// The modules `require` reaches: `lib/*.luau` of the plugin in `home`.
fn modules(home: &Path) -> Result<BTreeMap<String, String>, String> {
    let mut modules = BTreeMap::new();
    for entry in std::fs::read_dir(home.join("lib"))
        .into_iter()
        .flatten()
        .flatten()
    {
        let path = entry.path();
        if let (Some(name), true) = (
            path.file_stem(),
            path.extension().is_some_and(|e| e == "luau"),
        ) {
            modules.insert(name.to_string_lossy().into_owned(), load(&path)?);
        }
    }
    Ok(modules)
}

/// An op ready to run: its declaration, entry script and modules.
#[derive(Clone, Debug)]
pub struct PluginOp {
    pub plugin: String,
    pub decl: OpDecl,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

/// A report ready to run: its declaration, entry script and modules.
#[derive(Clone, Debug)]
pub struct PluginReport {
    pub plugin: String,
    pub decl: ReportDecl,
    pub source: String,
    pub modules: BTreeMap<String, String>,
}

/// The ops of the plugins the project holding `folder` enables, installed
/// in `library`. Plugins that cannot be read are left out.
pub fn enabled_ops(library: &Path, folder: &Path) -> Vec<PluginOp> {
    let Ok((_, settings)) = project(folder) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for id in settings.plugins.iter().filter(|id| plain_id(id)) {
        let home = library.join(id);
        let Ok(manifest) = read(&home) else { continue };
        for decl in manifest.ops {
            let (Ok(source), Ok(modules)) = (load(&home.join(&decl.script)), modules(&home)) else {
                continue;
            };
            found.push(PluginOp {
                plugin: id.clone(),
                decl,
                source,
                modules,
            });
        }
    }
    found
}

pub mod run;
pub mod schema;

#[cfg(test)]
mod tests;
