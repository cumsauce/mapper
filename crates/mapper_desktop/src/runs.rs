//! The Inspector's "Run" section for a `plugin_run` entity: its settings and
//! Update, Detach and Remove. Each button is one undoable edit.
use super::*;
use mapper::plugin;
use mapper::shaping::{self, ShapeOp};

/// Settings being edited for one run, and a refused edit waiting for Overwrite.
#[derive(Default)]
pub struct State {
    /// The run the edits belong to; edits of another run are ignored.
    run: String,
    edited: serde_json::Map<String, serde_json::Value>,
    refused: Option<Refused>,
}

#[derive(Clone, Copy, PartialEq)]
enum Refused {
    Update,
    Remove,
}

/// What a button in the section does.
#[derive(Clone)]
pub enum Op {
    Update(bool),
    Detach,
    Remove(bool),
}

impl State {
    fn edits(&self, run: &str) -> Option<&serde_json::Map<String, serde_json::Value>> {
        (self.run == run).then_some(&self.edited)
    }
}

fn manifest(root: Option<&Path>, id: &str) -> Option<plugin::Manifest> {
    if let Some(shipped) = mapper::generate::builtin_plugins()
        .iter()
        .find(|b| b.manifest.id == id)
    {
        return Some(shipped.manifest.clone());
    }
    let (_, settings) = plugin::project(root?).ok()?;
    if !settings.plugins.contains(id) {
        return None;
    }
    let library = plugin::library().ok()?;
    plugin::installed(&library).0.remove(id)
}

/// The Run group for a `plugin_run` entity: its name, plugin and tool, how
/// much it made, a control per setting (`run.<param>`) if its plugin is
/// enabled, and which edit was refused (`update`, `remove`), if one was.
pub fn model(view: &View, root: Option<&Path>, entity: &mapper::Entity) -> serde_json::Value {
    let EntityKind::PluginRun {
        plugin: plugin_id,
        tool: tool_id,
        args,
        made,
        ..
    } = &entity.kind
    else {
        return serde_json::Value::Null;
    };
    let run = &entity.name;
    let tool = manifest(root, plugin_id.as_str())
        .and_then(|m| m.tools.into_iter().find(|t| t.id == *tool_id));
    let controls = tool.map(|tool| {
        let edits = view.runs.edits(run);
        tool.params
            .iter()
            .map(|param| {
                let value = edits
                    .and_then(|e| e.get(&param.id))
                    .or_else(|| args.get(&param.id))
                    .unwrap_or(&param.default);
                plugin_view::control(
                    value,
                    param,
                    format!("run.{}", param.id),
                    slopkit::element::Commit::Typing,
                )
            })
            .collect::<Vec<_>>()
    });
    serde_json::json!({
        "name": run,
        "plugin": plugin_id,
        "tool": tool_id,
        "made": made.len(),
        "controls": controls,
        "refused": match view.runs.refused {
            Some(Refused::Update) => Some("update"),
            Some(Refused::Remove) => Some("remove"),
            None => None,
        },
    })
}

/// A setting of the selected run, kept for its Update. Text is read as the
/// setting's type, and kept only when it is valid.
pub fn set_param(
    workspace: &mapper::workspace::Workspace,
    view: &mut View,
    id: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    let project = &workspace.editor.project;
    let Some(entity) = view.selected.as_deref().and_then(|s| owner(project, s)) else {
        return Ok(());
    };
    let EntityKind::PluginRun { plugin, tool, .. } = &entity.kind else {
        return Ok(());
    };
    let root = workspace.root().ok();
    let param = manifest(root, plugin)
        .and_then(|m| m.tools.into_iter().find(|t| t.id == *tool))
        .and_then(|t| t.params.into_iter().find(|p| p.id == id))
        .ok_or_else(|| format!("`{id}` is not a setting of this run"))?;
    let value = match value {
        serde_json::Value::String(text) => param.parse(text)?,
        other => {
            param.check(other)?;
            other.clone()
        }
    };
    let run = entity.name.clone();
    set(&mut view.runs, &run, id, value);
    Ok(())
}

fn set(state: &mut State, run: &str, param: &str, value: serde_json::Value) {
    if state.run != run {
        *state = State {
            run: run.to_owned(),
            ..State::default()
        };
    }
    state.edited.insert(param.to_owned(), value);
}

/// Do what a button asks on the selected run. Returns what to tell the person.
/// The run the selection is, or the run that made it.
pub fn owner<'a>(project: &'a mapper::Project, selected: &str) -> Option<&'a mapper::Entity> {
    let entity = project.entities.get(selected)?;
    if matches!(entity.kind, EntityKind::PluginRun { .. }) {
        return Some(entity);
    }
    project.entities.values().find(|e| match &e.kind {
        EntityKind::PluginRun { made, .. } => made.contains_key(selected),
        _ => false,
    })
}

pub fn act(
    workspace: &mut mapper::workspace::Workspace,
    state: &mut State,
    selected: Option<&str>,
    op: &Op,
) -> Result<String, String> {
    let entity = selected
        .and_then(|id| owner(&workspace.editor.project, id))
        .ok_or("select a plugin run, or something one made")?;
    let EntityKind::PluginRun { .. } = &entity.kind else {
        return Err("select a plugin run".into());
    };
    let run = entity.name.clone();
    let (shape, what, refuse) = match op {
        Op::Update(overwrite) => {
            let args = state.edits(&run).cloned().unwrap_or_default();
            let op = ShapeOp::Plugin {
                plugin: None,
                tool: None,
                args: args.into(),
                seed: None,
                run: Some(run.clone()),
                overwrite: *overwrite,
                selection: Vec::new(),
            };
            (op, "Updated", Refused::Update)
        }
        Op::Detach => (
            ShapeOp::PluginDetach { run: run.clone() },
            "Detached",
            Refused::Update,
        ),
        Op::Remove(overwrite) => (
            ShapeOp::PluginRemove {
                run: run.clone(),
                overwrite: *overwrite,
            },
            "Removed",
            Refused::Remove,
        ),
    };
    let root = workspace.root().ok().map(PathBuf::from);
    let result = shaping::apply_in(&workspace.editor.project, root.as_deref(), &[shape]).and_then(
        |shaped| {
            let description = format!("{what} {run}");
            match shaped.world {
                Some(world) => workspace.change_world("You".into(), world, shaped.commands)?,
                None => workspace.edit("You".into(), description.clone(), shaped.commands)?,
            }
            Ok(description)
        },
    );
    match &result {
        Ok(_) => *state = State::default(),
        Err(error) => {
            state.refused = error.contains("by hand").then_some(refuse);
            if state.run != run {
                state.run = run;
                state.edited.clear();
            }
        }
    }
    result
}
