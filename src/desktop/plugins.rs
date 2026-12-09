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
    let entry = |manifest: &plugin::Manifest| Entry {
        plugin: manifest.id.clone(),
        tools: manifest.tools.clone(),
        at: manifest.placements(),
    };
    // The built-in plugins are in every project, and place their tools the
    // same way as any other plugin.
    let mut all: Vec<Entry> = mapper::generate::builtin_plugins()
        .iter()
        .map(|b| entry(&b.manifest))
        .collect();
    let Ok(folder) = workspace.root() else {
        return all;
    };
    let (Ok((_, settings)), Ok(library)) = (plugin::project(folder), plugin::library()) else {
        return all;
    };
    let (installed, _) = plugin::installed(&library);
    all.extend(settings.plugins.iter().filter_map(|id| installed.get(id)).map(entry));
    all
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
    entity: Option<&MapEntity>,
) {
    let kind = entity.and_then(kind_name);
    for entry in &view.plugin_tools {
        let sections = match place {
            Place::Inspector => &entry.at.inspector,
            _ => &entry.at.world,
        };
        for section in sections.iter().filter(|s| {
            place != Place::Inspector
                || s.applies_to.is_empty()
                || kind.as_ref().is_some_and(|k| s.applies_to.iter().any(|a| a == k))
        }) {
            let tools: Vec<_> = section.tools.iter().filter_map(|id| entry.tool(id)).collect();
            let bound = entity.filter(|_| place == Place::Inspector).map(|_| &section.bound[..]).unwrap_or(&[]);
            if tools.is_empty() && section.fields.is_empty() && bound.is_empty() {
                continue;
            }
            text(parent, section.title.to_uppercase(), 11., ds::DIM);
            for field in bound {
                if let Some(entity) = entity {
                    bound_control(parent, theme, entity, field);
                }
            }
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

/// The `type` of an entity's kind as written in a map (a plugin kind is its
/// own name, not `custom`).
pub fn kind_name(entity: &MapEntity) -> Option<String> {
    serde_json::to_value(entity)
        .ok()?
        .get("kind")?
        .get("type")?
        .as_str()
        .map(str::to_owned)
}

/// The value at `path` (dotted) in the entity's kind.
fn at_path(entity: &MapEntity, path: &str) -> serde_json::Value {
    let Ok(whole) = serde_json::to_value(entity) else {
        return serde_json::Value::Null;
    };
    path.split('.')
        .try_fold(whole.get("kind").unwrap_or(&serde_json::Value::Null), |v, k| v.get(k))
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

/// A control that edits one value of the selected entity.
fn bound_control(parent: &mut ChildSpawnerCommands, theme: &Theme, entity: &MapEntity, field: &plugin::Bound) {
    use plugin::ParamKind::*;
    let value = at_path(entity, &field.path);
    let param = field.param();
    text(parent, &param.label, 12., theme.dim);
    let set = |value| Action::PluginBind(entity.id.clone(), field.path.clone(), value);
    match param.kind {
        Boolean => {
            let on = value.as_bool().unwrap_or(false);
            button(parent, theme, if on { "On" } else { "Off" }, set(serde_json::Value::Bool(!on)), on);
        }
        Choice => {
            let at = param.options.iter().position(|o| value.as_str() == Some(o)).unwrap_or(0);
            let next = &param.options[(at + 1) % param.options.len()];
            button(parent, theme, format!("{}  ▾", param.options[at]), set(serde_json::Value::String(next.clone())), false);
        }
        _ => {
            parent.spawn((
                BoundField {
                    entity: entity.id.clone(),
                    param: param.clone(),
                },
                text_editor(),
                EditableText::new(shown(&value)),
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

fn shown(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(p) => p.iter().map(|n| n.to_string()).collect::<Vec<_>>().join(", "),
        serde_json::Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// A text control for a value of an entity.
#[derive(Component)]
pub struct BoundField {
    entity: String,
    param: plugin::Param,
}

/// Enter in an entity field keeps the value, if it is valid.
pub fn commit_bound(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    inputs: Query<(&BoundField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some(focused) = focus.get() else { return };
    let Ok((field, input)) = inputs.get(focused) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let result = field.param.parse(&input.value().to_string()).and_then(|value| {
        let mut workspace = session.0.lock().map_err(|e| e.to_string())?;
        bind(&mut workspace, &field.entity, &field.param.id, value)
    });
    if let Err(error) = result {
        view.status = error;
    }
    view.ui_generation = None;
}

/// Set one value in an entity's kind as one undoable edit. The kind is read
/// back through the same checks as any entity, so a bad value is refused.
pub fn bind(
    workspace: &mut mapper::workspace::Workspace,
    id: &str,
    path: &str,
    value: serde_json::Value,
) -> Result<(), String> {
    let mut entity = workspace
        .editor
        .project
        .entities
        .get(id)
        .cloned()
        .ok_or_else(|| format!("`{id}` is gone"))?;
    let mut kind = serde_json::to_value(&entity).map_err(|e| e.to_string())?["kind"].take();
    let mut at = &mut kind;
    let keys: Vec<_> = path.split('.').collect();
    for key in &keys[..keys.len() - 1] {
        at = at
            .as_object_mut()
            .ok_or_else(|| format!("`{path}` is not in this entity"))?
            .entry(key.to_string())
            .or_insert_with(|| serde_json::json!({}));
    }
    at.as_object_mut()
        .ok_or_else(|| format!("`{path}` is not in this entity"))?
        .insert(keys[keys.len() - 1].to_owned(), value);
    entity.kind = mapper::EntityKind::from_value(kind).map_err(|e| e.to_string())?;
    let name = entity.name.clone();
    workspace.edit("You".into(), format!("Edited {name}"), vec![Command::Put { entity }])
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
    // In a plugin's mode the column holds the mode's tools alone.
    if let Some((plugin, mode)) = &view.plugin_mode {
        let found = view.plugin_tools.iter().find(|e| &e.plugin == plugin).and_then(|e| {
            e.at.modes.iter().find(|m| &m.id == mode).map(|m| (e, m))
        });
        if let Some((entry, mode)) = found {
            column.spawn(tool_menu()).with_children(|strip| {
                text(strip, mode.name.clone(), 10., ds::DIM);
                for tool in mode.tools.iter().filter_map(|id| entry.tool(id)) {
                    strip_button(strip, tool.name.clone(), ds::Icon::Part, action(entry, &tool.id), false);
                }
            });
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
                    strip_button(strip, tool.name.clone(), ds::Icon::Part, action(entry, &tool.id), false);
                    continue;
                }
                flyout(strip, theme, view, entry, tool, &item.subtools, &item.fields);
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
    fields: &[String],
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
            anchor
                .spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        top: px(0),
                        left: px(32. + 10.),
                        min_width: px(170),
                        padding: UiRect::all(px(6)),
                        row_gap: px(4),
                        border: UiRect::all(px(1)),
                        border_radius: BorderRadius::all(px(6)),
                        ..column()
                    },
                    BackgroundColor(ds::RAISE),
                    BorderColor::all(ds::FIELD),
                    ds::overlay_shadow(),
                    GlobalZIndex(10),
                ))
                .with_children(|popup| {
                    for id in std::iter::once(&tool.id).chain(subtools) {
                        if let Some(t) = entry.tool(id) {
                            button(popup, theme, t.name.clone(), action(entry, &t.id), false);
                        }
                    }
                    for param in tool.params.iter().filter(|p| fields.contains(&p.id)) {
                        control(popup, theme, view, entry, tool, param);
                    }
                });
        }
    });
}

/// The modes plugins add: label, plugin, mode.
pub fn modes(view: &View) -> Vec<(String, String, String)> {
    view.plugin_tools
        .iter()
        .flat_map(|e| e.at.modes.iter().map(move |m| (m.name.clone(), e.plugin.clone(), m.id.clone())))
        .collect()
}

/// The name of the chosen plugin mode.
pub fn mode_name(view: &View) -> Option<String> {
    let (plugin, mode) = view.plugin_mode.as_ref()?;
    modes(view).into_iter().find(|m| &m.1 == plugin && &m.2 == mode).map(|m| m.0)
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

/// Run a tool with its defaults. Returns what to tell the person.
pub fn run(
    workspace: &mut mapper::workspace::Workspace,
    plugin: &str,
    tool: &str,
    set: Option<&serde_json::Map<String, serde_json::Value>>,
) -> Result<String, String> {
    let shipped = mapper::generate::builtin_plugins()
        .iter()
        .find(|b| b.manifest.id == plugin)
        .map(|b| b.manifest.clone());
    let manifest = match shipped {
        Some(manifest) => manifest,
        None => {
            let (_, settings) = plugin::project(workspace.root()?)?;
            if !settings.plugins.contains(plugin) {
                return Err(format!("this project does not use plugin `{plugin}`"));
            }
            plugin::installed(&plugin::library()?)
                .0
                .remove(plugin)
                .ok_or_else(|| format!("plugin `{plugin}` is not installed"))?
        }
    };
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
