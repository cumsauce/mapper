//! Plugin tools placed in the editor: the toolbar, the Inspector, the World
//! tab and the File menu. A tool runs with its default settings as one
//! undoable edit; the map remembers the run so it can be updated later.
use super::*;
use mapper::plugin::{self, Place};
use mapper::shaping::{self, ShapeOp};

/// One enabled plugin: its tools and where it places them.
#[derive(Clone)]
pub struct Entry {
    plugin: String,
    tools: Vec<plugin::Tool>,
    at: plugin::Contributes,
}

impl Entry {
    fn tool(&self, id: &str) -> Option<&plugin::Tool> {
        self.tools.iter().find(|t| t.id == id)
    }
}

/// The plugins this map's project uses.
pub fn enabled(workspace: &mapper::workspace::Workspace) -> Vec<Entry> {
    let Ok(folder) = workspace.root() else {
        return Vec::new();
    };
    let (Ok((_, settings)), Ok(library)) = (plugin::project(folder), plugin::library()) else {
        return Vec::new();
    };
    let (installed, _) = plugin::installed(&library);
    settings
        .plugins
        .iter()
        .filter_map(|id| installed.get(id))
        .map(|manifest| Entry {
            plugin: manifest.id.clone(),
            tools: manifest.tools.clone(),
            at: manifest.placements(),
        })
        .collect()
}

fn action(entry: &Entry, tool: &str) -> Action {
    Action::Plugin(entry.plugin.clone(), tool.to_owned())
}

/// Sections of the Inspector (for an entity of `kind`) or the World tab: a
/// label and one button per tool.
pub fn buttons(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    place: Place,
    kind: Option<&str>,
) {
    for entry in &view.plugin_tools {
        let sections = match place {
            Place::Inspector => &entry.at.inspector,
            _ => &entry.at.world,
        };
        for section in sections.iter().filter(|s| {
            place != Place::Inspector
                || s.applies_to.is_empty()
                || kind.is_some_and(|k| s.applies_to.iter().any(|a| a == k))
        }) {
            let tools: Vec<_> = section.tools.iter().filter_map(|id| entry.tool(id)).collect();
            if tools.is_empty() && section.fields.is_empty() {
                continue;
            }
            text(parent, section.title.to_uppercase(), 11., ds::DIM);
            for field in &section.fields {
                let Some(tool) = entry.tool(&field.tool) else {
                    continue;
                };
                for param in tool
                    .params
                    .iter()
                    .filter(|p| field.param.as_ref().is_none_or(|n| n == &p.id))
                {
                    control(parent, theme, view, entry, tool, param);
                }
            }
            for tool in tools {
                button(parent, theme, tool.name.clone(), action(entry, &tool.id), false);
            }
        }
    }
}

/// The value a setting has now: what was set here, else its default.
pub fn current(view: &View, plugin: &str, tool: &plugin::Tool, param: &plugin::Param) -> serde_json::Value {
    view.plugin_args
        .get(&(plugin.to_owned(), tool.id.clone()))
        .and_then(|set| set.get(&param.id))
        .unwrap_or(&param.default)
        .clone()
}

/// A labelled control for one tool setting: a button that toggles a boolean
/// or steps through a choice, otherwise a text field committed with Enter.
fn control(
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
    let set = |value| Action::PluginSet(entry.plugin.clone(), tool.id.clone(), param.id.clone(), value);
    match param.kind {
        Boolean => {
            let on = value.as_bool().unwrap_or(false);
            button(parent, theme, if on { "On" } else { "Off" }, set(serde_json::Value::Bool(!on)), on);
        }
        Choice => {
            let at = param.options.iter().position(|o| value.as_str() == Some(o)).unwrap_or(0);
            let next = &param.options[(at + 1) % param.options.len()];
            let label = format!("{}  ▾", param.options[at]);
            button(parent, theme, label, set(serde_json::Value::String(next.clone())), false);
        }
        _ => {
            let shown = match &value {
                serde_json::Value::String(v) => v.clone(),
                serde_json::Value::Array(p) => {
                    p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", ")
                }
                v => v.to_string(),
            };
            parent.spawn((
                PluginField {
                    plugin: entry.plugin.clone(),
                    tool: tool.id.clone(),
                    param: param.clone(),
                },
                text_editor(),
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

/// Enter in a setting's field keeps the value, if it is valid.
pub fn commit_field(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    inputs: Query<(&PluginField, &EditableText)>,
    mut view: ResMut<View>,
) {
    let Some(focused) = focus.get() else { return };
    let Ok((field, input)) = inputs.get(focused) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    match field.param.parse(&input.value().to_string()) {
        Ok(value) => set(&mut view, &field.plugin, &field.tool, &field.param.id, value),
        Err(error) => view.status = error,
    }
    view.ui_generation = None;
}

/// Remember a setting for the next run of the tool.
pub fn set(view: &mut View, plugin: &str, tool: &str, param: &str, value: serde_json::Value) {
    view.plugin_args
        .entry((plugin.to_owned(), tool.to_owned()))
        .or_default()
        .insert(param.to_owned(), value);
    view.ui_generation = None;
}

/// Icon buttons under the tools, and a strip for each one a plugin names.
pub fn toolbar(column: &mut ChildSpawnerCommands, theme: &Theme, view: &View) {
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
                if item.subtools.is_empty() {
                    strip_button(strip, tool.name.clone(), ds::Icon::Part, action(entry, &tool.id), false);
                    continue;
                }
                flyout(strip, theme, view, entry, tool, &item.subtools);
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
                    strip_button(strip, tool.name.clone(), ds::Icon::Part, action(entry, &tool.id), false);
                }
            });
        }
    }
}

/// A button that opens the tool and its subtools to the right.
fn flyout(
    strip: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    entry: &Entry,
    tool: &plugin::Tool,
    subtools: &[String],
) {
    let key = (entry.plugin.clone(), tool.id.clone());
    let open = view.plugin_flyout.as_ref() == Some(&key);
    strip.spawn(Node::default()).with_children(|anchor| {
        strip_button(
            anchor,
            tool.name.clone(),
            ds::Icon::Part,
            Action::PluginFlyout(key.0, key.1),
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
            let choices = std::iter::once(&tool.id)
                .chain(subtools)
                .filter_map(|id| entry.tool(id))
                .map(|t| MenuEntry::new(&t.name, action(entry, &t.id)))
                .collect();
            menu_popup(anchor, theme, choices, px(0), px(32. + 10.), 156.);
        }
    });
}

/// File menu entries: label and action.
pub fn menu(view: &View) -> Vec<(String, Action)> {
    view.plugin_tools
        .iter()
        .flat_map(|e| {
            e.at.menus
                .iter()
                .filter(|m| m.menu == "file")
                .map(move |m| (m.label.clone(), action(e, &m.tool)))
        })
        .collect()
}

/// Run a tool with its defaults. Returns what to tell the person.
pub fn run(
    workspace: &mut mapper::workspace::Workspace,
    plugin: &str,
    tool: &str,
    set: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Result<String, String> {
    let (_, settings) = plugin::project(workspace.root()?)?;
    if !settings.plugins.contains(plugin) {
        return Err(format!("this project does not use plugin `{plugin}`"));
    }
    let library = plugin::library()?;
    let manifest = plugin::installed(&library)
        .0
        .remove(plugin)
        .ok_or_else(|| format!("plugin `{plugin}` is not installed"))?;
    let tool = manifest
        .tools
        .iter()
        .find(|t| t.id == tool)
        .ok_or_else(|| format!("plugin `{plugin}` has no tool `{tool}`"))?;
    let args: serde_json::Map<_, _> = tool
        .params
        .iter()
        .map(|p| {
            let value = set.and_then(|s| s.get(&p.id)).unwrap_or(&p.default);
            (p.id.clone(), value.clone())
        })
        .collect();
    let op = ShapeOp::Plugin {
        plugin: Some(plugin.into()),
        tool: Some(tool.id.clone()),
        args: args.into(),
        seed: None,
        run: None,
        overwrite: false,
    };
    let root = workspace.root().ok().map(PathBuf::from);
    let commands = shaping::apply_in(&workspace.editor.project, root.as_deref(), &[op])?;
    let description = format!("Ran {}", tool.name);
    workspace.edit("You".into(), description.clone(), commands)?;
    Ok(description)
}
