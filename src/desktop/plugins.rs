//! Plugin tools placed in the editor: the toolbar, the Inspector, the World
//! tab and the File menu. A tool runs with its default settings as one
//! undoable edit; the map remembers the run so it can be updated later.
pub use super::plugin_ui::*;
use super::*;
use mapper::plugin::{self, Place};
use mapper::shaping::{self, ShapeOp};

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
    all.extend(
        settings
            .plugins
            .iter()
            .filter_map(|id| installed.get(id))
            .map(entry),
    );
    all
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
                || kind
                    .as_ref()
                    .is_some_and(|k| s.applies_to.iter().any(|a| a == k))
        }) {
            let tools: Vec<_> = section
                .tools
                .iter()
                .filter_map(|id| entry.tool(id))
                .collect();
            let bound = entity
                .filter(|_| place == Place::Inspector)
                .map(|_| &section.bound[..])
                .unwrap_or(&[]);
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
                button(
                    parent,
                    theme,
                    tool.name.clone(),
                    action(entry, &tool.id),
                    false,
                );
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
        .try_fold(
            whole.get("kind").unwrap_or(&serde_json::Value::Null),
            |v, k| v.get(k),
        )
        .cloned()
        .unwrap_or(serde_json::Value::Null)
}

/// A control that edits one value of the selected entity.
fn bound_control(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    entity: &MapEntity,
    field: &plugin::Bound,
) {
    use plugin::ParamKind::*;
    let value = at_path(entity, &field.path);
    let param = field.param();
    text(parent, &param.label, 12., theme.dim);
    let set = |value| Action::PluginBind(entity.id.clone(), field.path.clone(), value);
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
            button(
                parent,
                theme,
                format!("{}  ▾", param.options[at]),
                set(serde_json::Value::String(next.clone())),
                false,
            );
        }
        _ => {
            parent.spawn((
                BoundField {
                    entity: entity.id.clone(),
                    param: param.clone(),
                },
                ds::text_field(),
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

/// A text control for a value of an entity.
#[derive(Component)]
pub struct BoundField {
    entity: String,
    param: plugin::Param,
}

/// An entity field keeps its value on Enter, and when focus leaves it (each
/// is one edit, so not on every keystroke).
pub fn commit_bound(
    keys: Res<ButtonInput<KeyCode>>,
    focus: Res<InputFocus>,
    inputs: Query<(&BoundField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut before: Local<Option<Entity>>,
) {
    let now = focus.get();
    let left = before.filter(|b| Some(*b) != now);
    *before = now.filter(|f| inputs.contains(*f));
    let enter = keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]);
    let Some(target) = left.or(now.filter(|_| enter)) else {
        return;
    };
    let Ok((field, input)) = inputs.get(target) else {
        return;
    };
    // Unchanged text is not an edit.
    let same = session.0.lock().is_ok_and(|w| {
        w.editor
            .project
            .entities
            .get(&field.entity)
            .is_some_and(|e| {
                field.param.parse(&input.value().to_string()).ok().as_ref()
                    == Some(&at_path(e, &field.param.id))
            })
    });
    if same {
        return;
    }
    let result = field
        .param
        .parse(&input.value().to_string())
        .and_then(|value| {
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
    workspace.edit(
        "You".into(),
        format!("Edited {name}"),
        vec![Command::Put { entity }],
    )
}

/// Run the picked tool of a plugin mode at a click or along a drag on the
/// ground: its first `point` setting is where the press was, its second (if
/// it has one) where the release was, after a drag.
pub fn run_at(
    workspace: &mut mapper::workspace::Workspace,
    view: &View,
    start: Vec3,
    end: Vec3,
) -> Result<String, String> {
    let (plugin, tool) = view.plugin_active.clone().ok_or("pick a tool")?;
    let entry = view
        .plugin_tools
        .iter()
        .find(|e| e.plugin == plugin)
        .ok_or("the plugin is gone")?;
    let found = entry.tool(&tool).ok_or("the tool is gone")?;
    let mut set = view
        .plugin_args
        .get(&(plugin.clone(), tool.clone()))
        .cloned()
        .unwrap_or_default();
    let mut points = found
        .params
        .iter()
        .filter(|p| p.kind == plugin::ParamKind::Point);
    let at = |p: Vec3| serde_json::json!([p.x, p.z]);
    if let Some(first) = points.next() {
        set.insert(first.id.clone(), at(start));
    }
    if let Some(second) = points.next() {
        let dragged = start.distance(end) > 0.5;
        set.insert(second.id.clone(), at(if dragged { end } else { start }));
    }
    run(workspace, &plugin, &tool, Some(&set))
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
