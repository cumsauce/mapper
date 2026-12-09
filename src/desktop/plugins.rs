//! Plugin tools placed in the editor: the toolbar, the Inspector, the World
//! tab and the File menu. A tool runs with its default settings as one
//! undoable edit; the map remembers the run so it can be updated later.
use super::*;
use mapper::plugin::{self, Place};
use mapper::shaping::{self, ShapeOp};

#[derive(Clone)]
pub struct Entry {
    plugin: String,
    tool: plugin::Tool,
}

/// The tools of the plugins this map's project uses.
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
        .flat_map(|manifest| {
            manifest.tools.iter().map(|tool| Entry {
                plugin: manifest.id.clone(),
                tool: tool.clone(),
            })
        })
        .collect()
}

fn placed(view: &View, place: Place) -> impl Iterator<Item = &Entry> {
    view.plugin_tools
        .iter()
        .filter(move |e| e.tool.place == place)
}

fn action(entry: &Entry) -> Action {
    Action::Plugin(entry.plugin.clone(), entry.tool.id.clone())
}

/// A labelled group of buttons, one per tool placed here.
pub fn buttons(parent: &mut ChildSpawnerCommands, theme: &Theme, view: &View, place: Place) {
    let entries: Vec<_> = placed(view, place).collect();
    if entries.is_empty() {
        return;
    }
    text(parent, "PLUGINS", 11., ds::DIM);
    for entry in entries {
        button(parent, theme, entry.tool.name.clone(), action(entry), false);
    }
}

/// Icon buttons under the tools.
pub fn toolbar(column: &mut ChildSpawnerCommands, view: &View) {
    let entries: Vec<_> = placed(view, Place::Toolbar).collect();
    if entries.is_empty() {
        return;
    }
    column.spawn(tool_menu()).with_children(|strip| {
        for entry in entries {
            strip_button(
                strip,
                entry.tool.name.clone(),
                ds::Icon::Part,
                action(entry),
                false,
            );
        }
    });
}

/// File menu entries: label and action.
pub fn menu(view: &View) -> Vec<(String, Action)> {
    placed(view, Place::Menu)
        .map(|entry| (format!("{}…", entry.tool.name), action(entry)))
        .collect()
}

/// Run a tool with its defaults. Returns what to tell the person.
pub fn run(
    workspace: &mut mapper::workspace::Workspace,
    plugin: &str,
    tool: &str,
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
        .map(|p| (p.id.clone(), p.default.clone()))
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
