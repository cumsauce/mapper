//! Plugin tools in the editor's chrome: the tool column (buttons, flyouts,
//! strips), modes, menu entries and tool setting fields. It reads only the
//! editor's view state and the plugin schema (`mapper::plugin::ui`), never
//! the map; `plugins.rs` is the map's side (entity sections, bound fields,
//! running tools). This is the part meant to move to slopkit with the schema.
use super::*;
use mapper::plugin;
use slopkit::element::{Element, ElementEvent, ElementRoot};

/// One enabled plugin: its tools and where it places them.
#[derive(Clone)]
pub struct Entry {
    pub(super) plugin: String,
    pub(super) tools: Vec<plugin::Tool>,
    pub(super) at: plugin::Contributes,
}

impl Entry {
    pub(super) fn tool(&self, id: &str) -> Option<&plugin::Tool> {
        self.tools.iter().find(|t| t.id == id)
    }
}

pub fn action(entry: &Entry, tool: &str) -> Action {
    Action::Plugin(entry.plugin.clone(), tool.to_owned())
}

pub fn shown(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(p) => p
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// The value a setting has now: what was set here, else its default.
pub fn current(
    view: &View,
    plugin: &str,
    tool: &plugin::Tool,
    param: &plugin::Param,
) -> serde_json::Value {
    view.plugin_args
        .get(&(plugin.to_owned(), tool.id.clone()))
        .and_then(|set| set.get(&param.id))
        .unwrap_or(&param.default)
        .clone()
}

/// A labelled control for one tool setting: a button that toggles a boolean
/// or steps through a choice, otherwise a text field committed with Enter.
pub fn control(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    entry: &Entry,
    tool: &plugin::Tool,
    param: &plugin::Param,
) {
    use plugin::ParamKind::*;
    let value = current(view, &entry.plugin, tool, param);
    text(parent, &param.label, 12., theme.dim);
    let set = |value| {
        Action::PluginSet(
            entry.plugin.clone(),
            tool.id.clone(),
            param.id.clone(),
            value,
        )
    };
    match param.kind {
        Boolean => {
            let on = value.as_bool().unwrap_or(false);
            button(
                parent,
                theme,
                if on { "On" } else { "Off" },
                set(serde_json::Value::Bool(!on)),
                on,
            );
        }
        Choice => {
            let at = param
                .options
                .iter()
                .position(|o| value.as_str() == Some(o))
                .unwrap_or(0);
            let next = &param.options[(at + 1) % param.options.len()];
            let label = format!("{}  ▾", param.options[at]);
            button(
                parent,
                theme,
                label,
                set(serde_json::Value::String(next.clone())),
                false,
            );
        }
        _ => {
            let shown = match &value {
                serde_json::Value::String(v) => v.clone(),
                serde_json::Value::Array(p) => p
                    .iter()
                    .map(|n| n.to_string())
                    .collect::<Vec<_>>()
                    .join(", "),
                v => v.to_string(),
            };
            parent.spawn((
                PluginField {
                    plugin: entry.plugin.clone(),
                    tool: tool.id.clone(),
                    param: param.clone(),
                },
                ds::text_field(),
                EditableText::new(shown),
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(theme.fg),
                Node {
                    min_height: px(theme.row),
                    width: percent(100),
                    padding: UiRect::all(px(5)),
                    ..default()
                },
                BackgroundColor(theme.field),
            ));
        }
    }
}

/// A text control of a plugin tool setting.
#[derive(Component)]
pub struct PluginField {
    plugin: String,
    tool: String,
    param: plugin::Param,
}

/// A setting's field keeps its value as it is typed, whenever it is valid
/// (nothing is rebuilt, so typing is not interrupted).
pub fn commit_field(
    inputs: Query<(&PluginField, &EditableText), Changed<EditableText>>,
    mut view: ResMut<View>,
) {
    for (field, input) in &inputs {
        let Ok(value) = field.param.parse(&input.value().to_string()) else {
            continue;
        };
        let key = (field.plugin.clone(), field.tool.clone());
        if view
            .plugin_args
            .get(&key)
            .and_then(|a| a.get(&field.param.id))
            != Some(&value)
        {
            view.plugin_args
                .entry(key)
                .or_default()
                .insert(field.param.id.clone(), value);
        }
    }
}

/// Remember a setting for the next run of the tool (a click on a control,
/// which redraws it).
pub fn set(view: &mut View, plugin: &str, tool: &str, param: &str, value: serde_json::Value) {
    view.plugin_args
        .entry((plugin.to_owned(), tool.to_owned()))
        .or_default()
        .insert(param.to_owned(), value);
    view.ui_generation = None;
}

/// Icon buttons under the tools, and a strip for each one a plugin names.
pub fn toolbar(column: &mut ChildSpawnerCommands, view: &View) {
    // In a plugin's mode the column holds the mode's tools alone.
    if let Some((plugin, mode)) = &view.plugin_mode {
        let found = view
            .plugin_tools
            .iter()
            .find(|e| &e.plugin == plugin)
            .and_then(|e| e.at.modes.iter().find(|m| &m.id == mode).map(|m| (e, m)));
        if let Some((entry, mode)) = found {
            // A mode's tools are picked, then used in the viewport: a click
            // runs the picked tool there, a drag runs it from one point to
            // another.
            column.spawn(tool_menu()).with_children(|strip| {
                text(strip, mode.name.clone(), 10., ds::DIM);
                for tool in mode.tools.iter().filter_map(|id| entry.tool(id)) {
                    let key = (entry.plugin.clone(), tool.id.clone());
                    let on = view.plugin_active.as_ref() == Some(&key);
                    strip_button(
                        strip,
                        tool.name.clone(),
                        ds::Icon::Part,
                        Action::PluginPick(key.0, key.1),
                        on,
                    );
                }
            });
            if let Some((_, id)) = &view.plugin_active
                && let Some(tool) = entry.tool(id)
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
                text(column, format!("{}: {hint}", tool.name), 11., ds::DIM);
            }
        }
        return;
    }
    let toolbar: Vec<_> = view
        .plugin_tools
        .iter()
        .flat_map(|e| e.at.toolbar.iter().map(move |t| (e, t)))
        .collect();
    if !toolbar.is_empty() {
        column.spawn(tool_menu()).with_children(|strip| {
            for (entry, item) in toolbar {
                let Some(tool) = entry.tool(&item.tool) else {
                    continue;
                };
                if item.subtools.is_empty() && item.fields.is_empty() {
                    strip_button(
                        strip,
                        tool.name.clone(),
                        ds::Icon::Part,
                        action(entry, &tool.id),
                        false,
                    );
                    continue;
                }
                flyout(strip, view, entry, tool, &item.subtools, &item.fields);
            }
        });
    }
    for entry in &view.plugin_tools {
        for named in &entry.at.strips {
            let tools: Vec<_> = named.tools.iter().filter_map(|id| entry.tool(id)).collect();
            if tools.is_empty() {
                continue;
            }
            column.spawn(tool_menu()).with_children(|strip| {
                text(strip, named.name.clone(), 10., ds::DIM);
                for tool in tools {
                    strip_button(
                        strip,
                        tool.name.clone(),
                        ds::Icon::Part,
                        action(entry, &tool.id),
                        false,
                    );
                }
            });
        }
    }
}

/// A button that opens the tool and its subtools to the right.
pub fn flyout(
    strip: &mut ChildSpawnerCommands,
    view: &View,
    entry: &Entry,
    tool: &plugin::Tool,
    subtools: &[String],
    fields: &[String],
) {
    let key = (entry.plugin.clone(), tool.id.clone());
    let open = view.plugin_flyout.as_ref() == Some(&key);
    strip.spawn(Node::default()).with_children(|anchor| {
        strip_button(
            anchor,
            tool.name.clone(),
            ds::Icon::Part,
            Action::PluginFlyout(key.0.clone(), key.1.clone()),
            open,
        );
        anchor
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(0),
                    bottom: px(0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|corner| {
                corner.spawn((PendingIcon(ds::Icon::Corner), Pickable::IGNORE));
            });
        if open {
            anchor.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    top: px(0),
                    left: px(32. + 10.),
                    ..default()
                },
                GlobalZIndex(10),
                FlyoutRoot(key),
                ElementRoot(flyout_element(view, entry, tool, subtools, fields)),
            ));
        }
    });
}

/// The plugin tool a flyout belongs to: plugin and tool ids.
#[derive(Component)]
pub struct FlyoutRoot(pub(super) (String, String));

/// A tool's flyout as described UI: its name over its subtools, its
/// settings, and a button that runs it.
pub fn flyout_element(
    view: &View,
    entry: &Entry,
    tool: &plugin::Tool,
    subtools: &[String],
    fields: &[String],
) -> Element {
    use slopkit::element::{ButtonVariant, props};
    let mut items: Vec<Element> = subtools
        .iter()
        .filter_map(|id| entry.tool(id))
        .map(|t| {
            Element::of(props::Button {
                label: t.name.clone(),
                action: t.id.clone(),
                variant: ButtonVariant::Menu,
            })
        })
        .collect();
    for param in tool.params.iter().filter(|p| fields.contains(&p.id)) {
        items.push(setting(&current(view, &entry.plugin, tool, param), param));
    }
    items.push(Element::of(props::Button {
        label: "Run".into(),
        action: tool.id.clone(),
        variant: ButtonVariant::Button,
    }));
    Element::of(props::Popover {
        title: Some(tool.name.clone()),
        icon: Some("part".into()),
    })
    .children(items)
}

/// The control for one tool setting.
fn setting(value: &serde_json::Value, param: &plugin::Param) -> Element {
    use plugin::ParamKind::*;
    use slopkit::element::props;
    let (label, bind) = (param.label.clone(), param.id.clone());
    match param.kind {
        Number | Integer => Element::of(props::Number {
            label,
            bind,
            value: value.as_f64().unwrap_or_default(),
            min: param.min,
            max: param.max,
            unit: None,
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
        }),
    }
}

/// What a flyout's buttons and fields do: a button runs its tool; a setting
/// is kept for the next run. Typed values change nothing on screen, so the
/// field being typed in is left alone; a toggle or a choice redraws.
pub fn flyout_events(
    mut events: MessageReader<ElementEvent>,
    roots: Query<&FlyoutRoot>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
) {
    for event in events.read() {
        match event {
            ElementEvent::Action { root, action } => {
                let Ok(FlyoutRoot((plugin, _))) = roots.get(*root) else {
                    continue;
                };
                let run = Action::Plugin(plugin.clone(), action.clone());
                if let Err(error) = run_action(&run, &session, network.as_deref(), &mut view) {
                    view.status = error;
                }
                view.ui_generation = None;
            }
            ElementEvent::Change { root, bind, value } => {
                let Ok(FlyoutRoot((plugin, tool))) = roots.get(*root) else {
                    continue;
                };
                let param = view
                    .plugin_tools
                    .iter()
                    .find(|e| &e.plugin == plugin)
                    .and_then(|e| e.tool(tool))
                    .and_then(|t| t.params.iter().find(|p| &p.id == bind))
                    .cloned();
                let Some(param) = param else {
                    continue;
                };
                let typed = match value {
                    serde_json::Value::String(text) => text.clone(),
                    other => other.to_string(),
                };
                let Ok(value) = param.parse(&typed) else {
                    continue;
                };
                if matches!(
                    param.kind,
                    plugin::ParamKind::Boolean | plugin::ParamKind::Choice
                ) {
                    set(&mut view, plugin, tool, bind, value);
                } else {
                    view.plugin_args
                        .entry((plugin.clone(), tool.clone()))
                        .or_default()
                        .insert(bind.clone(), value);
                }
            }
        }
    }
}

/// The modes plugins add: label, plugin, mode.
pub fn modes(view: &View) -> Vec<(String, String, String)> {
    view.plugin_tools
        .iter()
        .flat_map(|e| {
            e.at.modes
                .iter()
                .map(move |m| (m.name.clone(), e.plugin.clone(), m.id.clone()))
        })
        .collect()
}

/// The name of the chosen plugin mode.
pub fn mode_name(view: &View) -> Option<String> {
    let (plugin, mode) = view.plugin_mode.as_ref()?;
    modes(view)
        .into_iter()
        .find(|m| &m.1 == plugin && &m.2 == mode)
        .map(|m| m.0)
}

/// Menu entries: label and action.
pub fn menu(view: &View, which: &str) -> Vec<(String, Action)> {
    view.plugin_tools
        .iter()
        .flat_map(|e| {
            e.at.menus
                .iter()
                .filter(|m| m.menu == which)
                .map(move |m| (m.label.clone(), action(e, &m.tool)))
        })
        .collect()
}
