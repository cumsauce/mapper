//! What plugins draw, as described UI: slopkit elements from a plugin's `ui`
//! script, or the same elements made from its `contributes`, so both take
//! one path. Elements speak in strings, which this module turns into the
//! editor's actions:
//!
//! - actions: `run:<tool>` runs a tool, `open:<tool>` opens or closes its
//!   flyout, `pick:<tool>` picks a mode's tool, `mode:<id>` (or `mode:`)
//!   chooses a mode;
//! - binds: `<tool>.<param>` is a tool setting, kept for its next run;
//!   `entity.<path>` is a value in the selected entity's kind, set as one
//!   undoable edit.
use super::plugins::*;
use super::*;
use mapper::plugin::{self, Place};
use slopkit::element::{ButtonVariant, Commit, Element, ElementEvent, ElementRoot, props};
use std::collections::BTreeMap;

/// The plugin a drawn element tree belongs to; its events are that plugin's.
#[derive(Component)]
pub struct PluginRoot(pub(super) String);

/// The editor's action for an element's action string.
pub fn action_of(plugin: &str, action: &str) -> Result<Action, String> {
    let owned = |s: &str| (plugin.to_owned(), s.to_owned());
    match action.split_once(':') {
        Some(("run", tool)) => Ok(Action::Plugin(plugin.into(), tool.into())),
        Some(("open", tool)) => Ok(Action::PluginFlyout(plugin.into(), tool.into())),
        Some(("pick", tool)) => Ok(Action::PluginPick(plugin.into(), tool.into())),
        Some(("mode", "")) => Ok(Action::PluginMode(None)),
        Some(("mode", mode)) => Ok(Action::PluginMode(Some(owned(mode)))),
        _ => Err(format!(
            "`{action}` is not an action (run:, open:, pick:, mode:)"
        )),
    }
}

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
    })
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
fn control(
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
    })
}

fn tool_button(entry: &Entry, tool: &plugin::Tool, action: String, on: bool) -> Element {
    Element::of(props::Tool {
        icon: entry.icon(tool),
        label: tool.name.clone(),
        action,
        on,
        menu: false,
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
        (Place::Inspector, Some(entity)) => Where::Inspector(entity),
        (Place::Inspector, None) => return Vec::new(),
        _ => Where::World,
    };
    let ctx = context(view, entry, selected.as_ref());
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

/// Draw what every plugin puts in a place, each tree under its own root.
pub fn spawn(
    parent: &mut ChildSpawnerCommands,
    view: &View,
    place: Place,
    entity: Option<&MapEntity>,
) {
    for entry in &view.plugin_tools {
        for element in described(view, entry, place, entity) {
            parent.spawn((PluginRoot(entry.plugin.clone()), ElementRoot(element)));
        }
    }
}

/// A tool setting changed in a control: kept for the tool's next run. A
/// toggle or a choice redraws; typed values do not, so typing goes on.
fn change_setting(
    view: &mut View,
    plugin: &str,
    bind: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    let (tool, id) = bind
        .rsplit_once('.')
        .ok_or_else(|| format!("`{bind}` is not a bind (<tool>.<param> or entity.<path>)"))?;
    let param = view
        .plugin_tools
        .iter()
        .find(|e| e.plugin == plugin)
        .and_then(|e| e.tool(tool))
        .and_then(|t| t.params.iter().find(|p| p.id == id))
        .cloned()
        .ok_or_else(|| format!("`{bind}` is not a setting of `{plugin}`"))?;
    let value = match value {
        serde_json::Value::String(text) => param.parse(text)?,
        other => {
            param.check(other)?;
            other.clone()
        }
    };
    if matches!(
        param.kind,
        plugin::ParamKind::Boolean | plugin::ParamKind::Choice
    ) {
        set(view, plugin, tool, id, value);
    } else {
        view.plugin_args
            .entry((plugin.to_owned(), tool.to_owned()))
            .or_default()
            .insert(id.to_owned(), value);
    }
    Ok(())
}

/// What plugin elements' buttons and fields do.
pub fn events(
    mut events: MessageReader<ElementEvent>,
    roots: Query<&PluginRoot>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
) {
    for event in events.read() {
        let result = match event {
            ElementEvent::Action { root, action } => {
                let Ok(PluginRoot(plugin)) = roots.get(*root) else {
                    continue;
                };
                let done = action_of(plugin, action)
                    .and_then(|a| run_action(&a, &session, network.as_deref(), &mut view));
                view.ui_generation = None;
                done
            }
            ElementEvent::Change { root, bind, value } => {
                let Ok(PluginRoot(plugin)) = roots.get(*root) else {
                    continue;
                };
                match bind.strip_prefix("entity.") {
                    Some(path) => match view.selected.clone() {
                        Some(id) => {
                            let bind = Action::PluginBind(id, path.to_owned(), value.clone());
                            run_action(&bind, &session, network.as_deref(), &mut view)
                        }
                        None => Ok(()),
                    },
                    None => change_setting(&mut view, plugin, bind, value),
                }
            }
        };
        if let Err(error) = result {
            view.status = error;
        }
    }
}

/// A kit piece's name shows on hover like any tool button's.
pub fn tips(
    mut commands: Commands,
    tips: Query<(Entity, &slopkit::element::Tip), Added<slopkit::element::Tip>>,
) {
    for (entity, tip) in &tips {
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
}
