//! Plugin tools placed in the editor: the toolbar, the Inspector, the World
//! tab and the File menu. A tool runs with its default settings as one
//! undoable edit; the map remembers the run so it can be updated later.
pub use super::plugin_ui::*;
use super::*;
use mapper::plugin;
use mapper::shaping::{self, ShapeOp};

/// The plugins this map's project uses.
pub fn enabled(workspace: &mapper::workspace::Workspace) -> Vec<Entry> {
    // The built-in plugins are in every project, and place their tools the
    // same way as any other plugin.
    let mut all: Vec<Entry> = mapper::generate::builtin_plugins()
        .iter()
        .map(|b| {
            entry(&b.manifest, None, |file| {
                b.files.get(file).cloned().map(plugin_icon::Source::Svg)
            })
        })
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
            .map(|m| {
                entry(m, Some(&library), |file| {
                    Some(plugin_icon::Source::File(library.join(&m.id).join(file)))
                })
            }),
    );
    all
}

/// A plugin as the editor draws it. With a `ui` script, the script places
/// everything; `contributes` is not used.
fn entry(
    manifest: &plugin::Manifest,
    library: Option<&Path>,
    image: impl Fn(&str) -> Option<plugin_icon::Source>,
) -> Entry {
    let ui = plugin::ui_script(library, &manifest.id)
        .ok()
        .flatten()
        .map(|(source, modules)| UiScript { source, modules });
    let at = match &ui {
        Some(_) => plugin::Contributes::default(),
        None => manifest.placements(),
    };
    let icons = manifest
        .tools
        .iter()
        .filter_map(|t| t.icon.as_deref())
        .chain(manifest.icon.as_deref())
        .filter(|i| is_image(i))
        .filter_map(|file| Some((format!("{}/{file}", manifest.id), image(file)?)))
        .collect();
    let tab_icon = match &manifest.icon {
        Some(icon) if is_image(icon) => format!("{}/{icon}", manifest.id),
        Some(icon) => icon.clone(),
        None => "part".into(),
    };
    Entry {
        plugin: manifest.id.clone(),
        name: manifest.name.clone(),
        tab_icon,
        tools: manifest.tools.clone(),
        at,
        ui,
        icons,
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
pub fn at_path(entity: &MapEntity, path: &str) -> serde_json::Value {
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
    let selection = crate::selection::chosen(view);
    run(workspace, &plugin, &tool, Some(&set), &selection)
}

/// Run a tool with its defaults. Returns what to tell the person.
pub fn run(
    workspace: &mut mapper::workspace::Workspace,
    plugin: &str,
    tool: &str,
    set: Option<&serde_json::Map<String, serde_json::Value>>,
    // What the person has selected, which the tool reads as `selection`.
    selection: &[String],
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
        selection: selection.to_vec(),
    };
    let root = workspace.root().ok().map(PathBuf::from);
    let shaped = shaping::apply_in(&workspace.editor.project, root.as_deref(), &[op])?;
    let description = format!("Ran {}", tool.name);
    match shaped.world {
        Some(world) => workspace.change_world("You".into(), world, shaped.commands)?,
        None => workspace.edit("You".into(), description.clone(), shaped.commands)?,
    }
    Ok(description)
}
