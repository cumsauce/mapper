//! What described UI's buttons and fields do: an element event becomes the
//! editor's action, an editor panel's bind, a world value (previewed while
//! dragged, kept when let go) or a plugin tool's setting.
use super::plugin_view::{PluginRoot, action_of, set_world};
use super::plugins::*;
use super::*;
use mapper::plugin;
use slopkit::element::ElementEvent;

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
/// Runs on the main thread: an action may open a native file dialog, which
/// on macOS deadlocks when opened from a worker thread.
pub fn events(
    _main_thread: bevy::ecs::system::NonSendMarker,
    mut events: MessageReader<ElementEvent>,
    roots: Query<&PluginRoot>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut view: ResMut<View>,
    mut commands: Commands,
) {
    for event in events.read() {
        let result = match event {
            ElementEvent::Action { root, action } => {
                let Ok(PluginRoot(plugin)) = roots.get(*root) else {
                    continue;
                };
                let action = action_of(plugin, action);
                // Choosing, folding and hiding change what panels show, not
                // which panels there are: they are described again in place,
                // so the window neither flashes nor pays for a rebuild.
                let in_place = matches!(
                    action,
                    Ok(Action::Select(_)
                        | Action::SelectGroup(_)
                        | Action::ToggleOutline(_)
                        | Action::ToggleObject(_))
                );
                let done = action.and_then(|a| {
                    perform(&a, &session, network.as_deref(), &mut view, &mut commands)
                });
                if in_place && done.is_ok() {
                    view.redescribe = true;
                } else {
                    view.ui_generation = None;
                }
                done
            }
            ElementEvent::Drop { root, drag, drop } => {
                if !matches!(roots.get(*root), Ok(PluginRoot(owner)) if owner == "editor") {
                    continue;
                }
                super::scene_ui::drop(&session, &mut view, drag, drop)
            }
            ElementEvent::Preview { bind, value, .. } => match bind.strip_prefix("world.") {
                Some(path) => preview_world(&session, &mut view, path, value),
                None => Ok(()),
            },
            ElementEvent::Change { root, bind, value } => {
                let Ok(PluginRoot(plugin)) = roots.get(*root) else {
                    continue;
                };
                let editor = (plugin == "editor")
                    .then(|| super::editor_ui::change(&session, &mut view, bind, value))
                    .flatten();
                if let Some(done) = editor {
                    done
                } else if let Some(path) = bind.strip_prefix("world.") {
                    keep_world(&session, &mut view, path, value)
                } else {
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
            }
        };
        if let Err(error) = result {
            view.status = error;
        }
    }
}

/// A dragged world value: shown at once, kept when let go.
fn preview_world(
    session: &Session,
    view: &mut View,
    path: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    let base = match &view.world_preview {
        Some(world) => world.clone(),
        None => session
            .0
            .lock()
            .map_err(|_| "the map is busy")?
            .editor
            .project
            .world
            .clone(),
    };
    view.world_preview = Some(set_world(&base, path, value.clone())?);
    view.redescribe = true;
    Ok(())
}

/// A world value set as one undoable edit. The panels are described again
/// in place rather than rebuilt, so a colour's open sliders stay open.
fn keep_world(
    session: &Session,
    view: &mut View,
    path: &str,
    value: &serde_json::Value,
) -> Result<(), String> {
    view.world_preview = None;
    view.redescribe = true;
    let mut workspace = session.0.lock().map_err(|_| "the map is busy")?;
    let world = set_world(&workspace.editor.project.world, path, value.clone())?;
    if world == workspace.editor.project.world {
        return Ok(());
    }
    let current = view.ui_generation == Some(workspace.generation);
    workspace.set_world("You".into(), world)?;
    if current {
        view.ui_generation = Some(workspace.generation);
    }
    Ok(())
}
