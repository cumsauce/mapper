//! What plugins draw, as described UI: slopkit elements from a plugin's `ui`
//! script, or the same elements made from its `contributes`, so both take
//! one path. Elements speak in strings, which this module turns into the
//! editor's actions:
//!
//! - actions: `run:<tool>` runs a tool, `open:<tool>` opens or closes its
//!   flyout, `pick:<tool>` picks a mode's tool, `mode:<id>` (or `mode:`)
//!   chooses a mode; `toggle:<flag>` flips a flag the UI keeps;
//!   `world:atmosphere:<planet>`, `world:no_atmosphere` and `world:sun`
//!   change the map's sky;
//! - binds: `<tool>.<param>` is a tool setting, kept for its next run;
//!   `entity.<path>` is a value in the selected entity's kind, set as one
//!   undoable edit; `world.<path>` is a world setting, previewed while a
//!   slider or colour is dragged and kept when it is let go.
//!
//! The editor's own panels are described the same way, by scripts under
//! `ui/` that own nothing but their flags (see [`editor`]). Drawing and
//! redrawing the trees is `described`; their events are `ui_events`.
use super::plugins::*;
use super::*;
use mapper::plugin::{self, Place};
use slopkit::element::{ButtonVariant, Commit, Element, props};
use std::collections::BTreeMap;

/// The plugin a drawn element tree belongs to; its events are that plugin's.
#[derive(Component)]
pub struct PluginRoot(pub(super) String);

/// The editor's action for an element's action string.
pub fn action_of(plugin: &str, action: &str) -> Result<Action, String> {
    let owned = |s: &str| (plugin.to_owned(), s.to_owned());
    match action.split_once(':') {
        Some(("toggle", flag)) => Ok(Action::UiFlag(plugin.into(), flag.into())),
        Some(("editor", name)) => super::editor_ui::action(name),
        Some(("world", "sun")) => Ok(Action::AddSun),
        Some(("world", "no_atmosphere")) => Ok(Action::RemoveAtmosphere),
        Some(("world", sky)) if sky.starts_with("atmosphere:") => {
            let planet = sky.trim_start_matches("atmosphere:");
            serde_json::from_value(serde_json::Value::String(planet.into()))
                .map(Action::AddAtmosphere)
                .map_err(|_| format!("`{planet}` is not a planet"))
        }
        Some(("run", tool)) => Ok(Action::Plugin(plugin.into(), tool.into())),
        Some(("open", tool)) => Ok(Action::PluginFlyout(plugin.into(), tool.into())),
        Some(("pick", tool)) => Ok(Action::PluginPick(plugin.into(), tool.into())),
        Some(("mode", "")) => Ok(Action::PluginMode(None)),
        Some(("mode", mode)) => Ok(Action::PluginMode(Some(owned(mode)))),
        _ => Err(format!(
            "`{action}` is not an action (run:, open:, pick:, mode:, toggle:, world:, editor:)"
        )),
    }
}

/// The fields of `ctx` only the editor's own places get, each its own one.
#[cfg_attr(not(test), allow(dead_code))]
pub const EDITOR_ONLY: &[&str] = &[
    "UiCtx.scene",
    "UiCtx.settings",
    "UiCtx.header",
    "UiCtx.footer",
    "UiCtx.viewbar",
    "UiCtx.tools",
    "UiCtx.people",
    "UiCtx.tabs",
];

#[cfg_attr(not(test), allow(dead_code))] // Read by the reference tests.
/// The fields of [`context`] as a `ui` script sees them (see [`mapper::api`]).
pub const CTX: &[mapper::api::Luau] = &[
    mapper::api::luau("UiCtx.plugin", "string", "The plugin's id."),
    mapper::api::luau(
        "UiCtx.params",
        "{[string]: {[string]: any}}",
        "Every tool setting's value now, by tool and setting.",
    ),
    mapper::api::luau(
        "UiCtx.icons",
        "{[string]: string}",
        "Each tool's icon name, by tool.",
    ),
    mapper::api::luau("UiCtx.open", "string?", "The tool whose flyout is open."),
    mapper::api::luau("UiCtx.active", "string?", "The mode tool picked."),
    mapper::api::luau(
        "UiCtx.mode",
        "string?",
        "The plugin's mode, while one is chosen.",
    ),
    mapper::api::luau("UiCtx.selected", "Entity?", "The selected entity."),
    mapper::api::luau(
        "UiCtx.world",
        "World",
        "The map's world settings, with any preset the map has not changed filled in (the air and sun of its planet). `world.<path>` binds set them.",
    ),
    mapper::api::luau(
        "UiCtx.sunlit",
        "boolean",
        "Whether the map has a sun (a directional light).",
    ),
    mapper::api::luau(
        "UiCtx.inspector",
        "any",
        "What the Inspector shows: `state` (`none`, `one`, `many`, `draft`) and its groups (see `crates/mapper_desktop/src/editor_ui.rs`).",
    ),
    mapper::api::luau(
        "UiCtx.assets",
        "{ search: string, files: { string }, saved: boolean }",
        "The Assets tab: the search typed, the project's model files matching it, and whether the map is saved in a project.",
    ),
    mapper::api::luau(
        "UiCtx.scene",
        "any",
        "The Scene outline (the editor's own): `groups` (sorted; `name`, `open`, `selected` when every member is, `objects`) and ungrouped `objects`, each `{ id, name, hidden, selected, group, open, cuts }`.",
    ),
    mapper::api::luau(
        "UiCtx.settings",
        "any",
        "The Settings dialog while it is open (the editor's own): its page, the project's name and folder, and the installed plugins.",
    ),
    mapper::api::luau(
        "UiCtx.header",
        "any",
        "The title bar (the editor's own): the project title, its menus and the people editing.",
    ),
    mapper::api::luau(
        "UiCtx.footer",
        "{ hint: string, brush: string, status: string }",
        "The status bar (the editor's own): the camera hint, the brush being drawn and the latest status.",
    ),
    mapper::api::luau(
        "UiCtx.viewbar",
        "any",
        "The bar over the viewport (the editor's own): the mode and its choices, snapping and shading.",
    ),
    mapper::api::luau(
        "UiCtx.tools",
        "any",
        "The tool strips (the editor's own): the object tools and the chosen tool's options.",
    ),
    mapper::api::luau(
        "UiCtx.people",
        "any",
        "Under the Inspector (the editor's own): the people editing and their suggested edits.",
    ),
    mapper::api::luau(
        "UiCtx.tabs",
        "{ tab: string }",
        "The sidebar's tab row (the editor's own): the open tab.",
    ),
    mapper::api::luau(
        "UiCtx.flags",
        "{[string]: boolean}",
        "The UI's own flags that are on (`toggle:<flag>` flips one): a group that is open.",
    ),
    mapper::api::luau(
        "UiCtx.setting",
        "(bind: string) -> Element",
        "The usual control of a tool setting, by bind (`<tool>.<param>`).",
    ),
];

/// What a `ui` script sees: the plugin's settings, its open flyout, its
/// picked tool and mode, and the selection.
pub fn context(
    view: &View,
    entry: &Entry,
    selected: Option<&serde_json::Value>,
    facts: &Facts,
) -> serde_json::Value {
    let ours = |key: &Option<(String, String)>| {
        key.as_ref()
            .filter(|(p, _)| p == &entry.plugin)
            .map(|(_, id)| id.clone())
    };
    let params: serde_json::Map<_, _> = entry
        .tools
        .iter()
        .map(|tool| {
            let values: serde_json::Map<_, _> = tool
                .params
                .iter()
                .map(|p| (p.id.clone(), current(view, &entry.plugin, tool, p)))
                .collect();
            (tool.id.clone(), values.into())
        })
        .collect();
    let icons: serde_json::Map<_, _> = entry
        .tools
        .iter()
        .map(|t| (t.id.clone(), entry.icon(t).into()))
        .collect();
    serde_json::json!({
        "plugin": entry.plugin,
        "params": params,
        "icons": icons,
        "open": ours(&view.plugin_flyout),
        "active": ours(&view.plugin_active),
        "mode": ours(&view.plugin_mode),
        "selected": selected,
        "world": facts.world,
        "sunlit": facts.sunlit,
        "inspector": facts.inspector,
        "assets": facts.assets,
        "flags": view
            .ui_flags
            .iter()
            .filter(|(owner, _)| owner == &entry.plugin)
            .map(|(_, flag)| (flag.clone(), true.into()))
            .collect::<serde_json::Map<_, _>>(),
    })
}

/// What described UI knows of the map besides its plugin's own state.
#[derive(Clone, Default)]
pub struct Facts {
    /// The world being shown ([`effective`]).
    pub world: serde_json::Value,
    pub sunlit: bool,
    /// What the Inspector shows ([`super::editor_ui::inspector`]).
    pub inspector: serde_json::Value,
    /// The Assets tab: `search`, and the project's model files matching it.
    pub assets: serde_json::Value,
}

impl Facts {
    /// `host`: this editor may open linked Modeler sources (not a guest).
    pub fn of(
        project: &mapper::Project,
        root: Option<&std::path::Path>,
        view: &View,
        host: bool,
    ) -> Self {
        let world = view.world_preview.as_ref().unwrap_or(&project.world);
        Facts {
            world: effective(world),
            sunlit: has_sun(project),
            inspector: super::editor_ui::inspector(view, project, root, host),
            // Only while the tab shows: it walks the project folder.
            assets: if view.tab == SidebarTab::Assets {
                super::editor_ui::assets(view, root)
            } else {
                serde_json::Value::Null
            },
        }
    }
}

/// A world as panels show it: the air and sun of its planet filled in where
/// the map keeps none of its own.
pub fn effective(world: &mapper::World) -> serde_json::Value {
    let mut world = world.clone();
    if let Some(atmosphere) = &mut world.atmosphere {
        let planet = atmosphere.planet;
        atmosphere
            .air
            .get_or_insert_with(|| mapper::Air::preset(planet));
        atmosphere
            .sun
            .get_or_insert_with(|| mapper::SunPath::preset(planet));
    }
    serde_json::to_value(world).unwrap_or_default()
}

/// `world` with the value at `path` (`atmosphere.sun.orbit_deg`) set. A
/// group the map keeps none of is first filled in as [`effective`] shows it,
/// so editing one value of a preset keeps the rest.
pub fn set_world(
    world: &mapper::World,
    path: &str,
    value: serde_json::Value,
) -> Result<mapper::World, String> {
    let missing = || format!("`world.{path}` is not a world setting");
    let shown = effective(world);
    let mut json = serde_json::to_value(world).map_err(|e| e.to_string())?;
    let keys: Vec<&str> = path.split('.').collect();
    let (last, groups) = keys.split_last().ok_or_else(missing)?;
    let (mut at, mut full) = (&mut json, &shown);
    for key in groups {
        full = full.get(key).ok_or_else(missing)?;
        let slot = at
            .as_object_mut()
            .ok_or_else(missing)?
            .entry(*key)
            .or_insert(serde_json::Value::Null);
        if slot.is_null() {
            if full.is_null() {
                return Err(missing());
            }
            *slot = full.clone();
        }
        at = slot;
    }
    if full.get(last).is_none() {
        return Err(missing());
    }
    at.as_object_mut()
        .ok_or_else(missing)?
        .insert((*last).to_owned(), value);
    serde_json::from_value(json).map_err(|e| format!("world.{path}: {e}"))
}

/// The editor's own described panels, as an entry owning only its script.
pub fn editor() -> &'static Entry {
    static EDITOR: std::sync::LazyLock<Entry> = std::sync::LazyLock::new(|| Entry {
        plugin: "editor".into(),
        tools: Vec::new(),
        at: Default::default(),
        ui: Some(UiScript {
            source: include_str!("ui/editor.luau").into(),
            modules: [
                ("world", include_str!("ui/world.luau")),
                ("inspector", include_str!("ui/inspector.luau")),
                ("assets", include_str!("ui/assets.luau")),
                ("scene", include_str!("ui/scene.luau")),
                ("settings", include_str!("ui/settings.luau")),
                ("header", include_str!("ui/header.luau")),
                ("footer", include_str!("ui/footer.luau")),
                ("viewbar", include_str!("ui/viewbar.luau")),
                ("tools", include_str!("ui/tools.luau")),
                ("people", include_str!("ui/people.luau")),
                ("tabs", include_str!("ui/tabs.luau")),
            ]
            .map(|(name, source)| (name.to_owned(), source.to_owned()))
            .into(),
        }),
        icons: Vec::new(),
    });
    &EDITOR
}

/// The editor's entry, then every enabled plugin's.
pub(super) fn entries(view: &View) -> impl Iterator<Item = &Entry> {
    std::iter::once(editor()).chain(&view.plugin_tools)
}

/// The control of every tool setting, by bind (`<tool>.<param>`).
pub fn settings(view: &View, entry: &Entry) -> BTreeMap<String, Element> {
    let mut all = BTreeMap::new();
    for tool in &entry.tools {
        for param in &tool.params {
            let bind = format!("{}.{}", tool.id, param.id);
            let value = current(view, &entry.plugin, tool, param);
            all.insert(bind.clone(), control(&value, param, bind, Commit::Typing));
        }
    }
    all
}

/// The control for one value of a setting's type.
pub(super) fn control(
    value: &serde_json::Value,
    param: &plugin::Param,
    bind: String,
    commit: Commit,
) -> Element {
    use plugin::ParamKind::*;
    let label = param.label.clone();
    match param.kind {
        Number | Integer => Element::of(props::Number {
            label,
            bind,
            value: value.as_f64().unwrap_or_default(),
            min: param.min,
            max: param.max,
            unit: None,
            commit,
        }),
        Boolean => Element::of(props::Toggle {
            label,
            bind,
            value: value.as_bool().unwrap_or(false),
        }),
        Choice => Element::of(props::Choice {
            label,
            bind,
            value: value
                .as_str()
                .or(param.options.first().map(std::string::String::as_str))
                .unwrap_or_default()
                .to_owned(),
            options: param.options.clone(),
            labels: None,
        }),
        String | Point => Element::of(props::Text {
            label,
            bind,
            value: shown(value),
            commit,
        }),
    }
}

fn run_button(label: &str, tool: &str, variant: ButtonVariant) -> Element {
    Element::of(props::Button {
        label: label.into(),
        action: format!("run:{tool}"),
        variant,
        ..Default::default()
    })
}

fn tool_button(entry: &Entry, tool: &plugin::Tool, action: String, on: bool) -> Element {
    Element::of(props::Tool {
        icon: entry.icon(tool),
        label: tool.name.clone(),
        action,
        on,
        ..Default::default()
    })
}

/// A tool's flyout: its name over its subtools, its settings, and a button
/// that runs it.
pub fn flyout(
    view: &View,
    entry: &Entry,
    tool: &plugin::Tool,
    item: &plugin::ToolbarEntry,
) -> Element {
    let all = settings(view, entry);
    let mut items: Vec<Element> = item
        .subtools
        .iter()
        .filter_map(|id| entry.tool(id))
        .map(|t| run_button(&t.name, &t.id, ButtonVariant::Menu))
        .collect();
    items.extend(
        item.fields
            .iter()
            .filter_map(|f| all.get(&format!("{}.{f}", tool.id)).cloned()),
    );
    items.push(run_button("Run", &tool.id, ButtonVariant::Button));
    Element::of(props::Popover {
        title: Some(tool.name.clone()),
        icon: Some(entry.icon(tool)),
    })
    .children(items)
}

/// The tool column from `contributes`: the toolbar's buttons and flyouts and
/// the named strips, or in one of the plugin's modes, its tools to pick.
fn toolbar_of(view: &View, entry: &Entry) -> Vec<Element> {
    let open =
        |id: &str| view.plugin_flyout.as_ref() == Some(&(entry.plugin.clone(), id.to_owned()));
    if let Some((plugin, mode)) = &view.plugin_mode {
        let Some(mode) = entry
            .at
            .modes
            .iter()
            .find(|m| plugin == &entry.plugin && &m.id == mode)
        else {
            return Vec::new();
        };
        let active =
            |id: &str| view.plugin_active.as_ref() == Some(&(plugin.clone(), id.to_owned()));
        let strip = Element::of(props::Strip {
            label: Some(mode.name.clone()),
        })
        .children(
            mode.tools
                .iter()
                .filter_map(|id| entry.tool(id))
                .map(|t| tool_button(entry, t, format!("pick:{}", t.id), active(&t.id))),
        );
        let mut all = vec![strip];
        if let Some(tool) = view
            .plugin_active
            .as_ref()
            .filter(|(p, _)| p == plugin)
            .and_then(|(_, id)| entry.tool(id))
        {
            let points = tool
                .params
                .iter()
                .filter(|p| p.kind == plugin::ParamKind::Point)
                .count();
            let hint = match points {
                0 => "Click in the view to run it",
                1 => "Click where it goes",
                _ => "Click, or drag from start to end",
            };
            all.push(Element::of(props::Hint {
                text: format!("{}: {hint}", tool.name),
            }));
        }
        return all;
    }
    let mut all = Vec::new();
    let buttons: Vec<Element> = entry
        .at
        .toolbar
        .iter()
        .filter_map(|item| Some((item, entry.tool(&item.tool)?)))
        .map(|(item, tool)| {
            if item.subtools.is_empty() && item.fields.is_empty() {
                return tool_button(entry, tool, format!("run:{}", tool.id), false);
            }
            let mut button = tool_button(entry, tool, format!("open:{}", tool.id), open(&tool.id));
            button.props.insert("menu".into(), true.into());
            if open(&tool.id) {
                button = button.child(flyout(view, entry, tool, item));
            }
            button
        })
        .collect();
    if !buttons.is_empty() {
        all.push(Element::of(props::Strip { label: None }).children(buttons));
    }
    for strip in &entry.at.strips {
        let tools: Vec<_> = strip
            .tools
            .iter()
            .filter_map(|id| entry.tool(id))
            .map(|t| tool_button(entry, t, format!("run:{}", t.id), false))
            .collect();
        if !tools.is_empty() {
            all.push(
                Element::of(props::Strip {
                    label: Some(strip.name.clone()),
                })
                .children(tools),
            );
        }
    }
    all
}

/// Sections of the Inspector (for `entity`) or the World tab from
/// `contributes`: bound fields, settings, then buttons.
fn sections_of(
    view: &View,
    entry: &Entry,
    place: Place,
    entity: Option<&MapEntity>,
) -> Vec<Element> {
    let kind = entity.and_then(plugins::kind_name);
    let sections = match place {
        Place::Inspector => &entry.at.inspector,
        Place::Assets => &entry.at.assets,
        _ => &entry.at.world,
    };
    let all = settings(view, entry);
    let mut made = Vec::new();
    for section in sections.iter().filter(|s| {
        place != Place::Inspector
            || s.applies_to.is_empty()
            || kind
                .as_ref()
                .is_some_and(|k| s.applies_to.iter().any(|a| a == k))
    }) {
        let mut items = Vec::new();
        if let Some(entity) = entity.filter(|_| place == Place::Inspector) {
            for bound in &section.bound {
                let value = plugins::at_path(entity, &bound.path);
                let bind = format!("entity.{}", bound.path);
                items.push(control(&value, &bound.param(), bind, Commit::Enter));
            }
        }
        for field in &section.fields {
            let Some(tool) = entry.tool(&field.tool) else {
                continue;
            };
            items.extend(
                tool.params
                    .iter()
                    .filter(|p| field.param.as_ref().is_none_or(|n| n == &p.id))
                    .filter_map(|p| all.get(&format!("{}.{}", tool.id, p.id)).cloned()),
            );
        }
        items.extend(
            section
                .tools
                .iter()
                .filter_map(|id| entry.tool(id))
                .map(|t| run_button(&t.name, &t.id, ButtonVariant::Button)),
        );
        if !items.is_empty() {
            made.push(
                Element::of(props::Section {
                    title: section.title.clone(),
                    meta: None,
                })
                .children(items),
            );
        }
    }
    made
}

/// What a plugin puts in a place: from its script, or its `contributes`. A
/// script that fails shows its error there instead.
pub fn described(
    view: &View,
    entry: &Entry,
    place: Place,
    entity: Option<&MapEntity>,
    facts: &Facts,
) -> Vec<Element> {
    let Some(script) = &entry.ui else {
        return match place {
            Place::Toolbar => toolbar_of(view, entry),
            _ => sections_of(view, entry, place, entity),
        };
    };
    let selected = entity.and_then(|e| serde_json::to_value(e).ok());
    let at = match (place, &selected) {
        (Place::Toolbar, _) => Where::Toolbar,
        (Place::Inspector, Some(entity)) => Where::Inspector(Some(entity)),
        // The editor's own Inspector also says what to do with nothing chosen.
        (Place::Inspector, None) if entry.plugin == "editor" => Where::Inspector(None),
        (Place::Inspector, None) => return Vec::new(),
        (Place::Assets, _) => Where::Assets,
        _ => Where::World,
    };
    let ctx = context(view, entry, selected.as_ref(), facts);
    match script.place(at, &ctx, &settings(view, entry)) {
        Ok(mut made) => {
            made.iter_mut().for_each(|e| own_icons(&entry.plugin, e));
            made
        }
        Err(error) => vec![Element::of(props::Note {
            text: format!("{}: {error}", entry.plugin),
        })],
    }
}

/// An image a script names as an icon is one of its plugin's files.
fn own_icons(plugin: &str, element: &mut Element) {
    if let Some(serde_json::Value::String(icon)) = element.props.get_mut("icon")
        && is_image(icon)
        && !icon.starts_with(&format!("{plugin}/"))
    {
        *icon = format!("{plugin}/{icon}");
    }
    element
        .children
        .iter_mut()
        .for_each(|c| own_icons(plugin, c));
}

/// A kit piece's name shows on hover like any tool button's.
pub fn tips(
    mut commands: Commands,
    tips: Query<(Entity, &slopkit::element::Tip), Added<slopkit::element::Tip>>,
) {
    for (entity, tip) in tips.iter().filter(|(_, tip)| !tip.0.is_empty()) {
        commands.entity(entity).insert(Tooltip::new(tip.0.clone()));
    }
}

/// The images plugin tools use as icons, ready for elements to name.
pub fn icons(
    view: Res<View>,
    mut named: ResMut<slopkit::element::ImageIcons>,
    mut images: ResMut<Assets<Image>>,
) {
    if !view.is_changed() {
        return;
    }
    for entry in &view.plugin_tools {
        for (name, source) in &entry.icons {
            if named.0.contains_key(name) {
                continue;
            }
            if let Some(image) = plugin_icon::decode(source, 32) {
                named.0.insert(name.clone(), images.add(image));
            }
        }
    }
    // The Settings dialog lists installed plugins, enabled or not.
    if let Some(state) = &view.settings {
        for (name, source) in super::settings::icons(state) {
            if named.0.contains_key(&name) {
                continue;
            }
            if let Some(image) = plugin_icon::decode(&source, 32) {
                named.0.insert(name, images.add(image));
            }
        }
    }
}
