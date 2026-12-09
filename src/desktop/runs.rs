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
    Set(String, serde_json::Value),
    Update(bool),
    Detach,
    Remove(bool),
}

/// A text control of a run's setting.
#[derive(Component)]
pub struct RunField {
    run: String,
    param: plugin::Param,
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

fn shown(value: &serde_json::Value) -> String {
    match value {
        serde_json::Value::String(v) => v.clone(),
        serde_json::Value::Array(p) => p
            .iter()
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join(", "),
        v => v.to_string(),
    }
}

/// The "Run" section, for a selected `plugin_run` entity.
pub fn section(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    root: Option<&Path>,
    entity: &mapper::Entity,
) {
    let EntityKind::PluginRun {
        plugin: plugin_id,
        tool: tool_id,
        args,
        made,
        ..
    } = &entity.kind
    else {
        return;
    };
    let run = &entity.name;
    parent.spawn(ds::divider(false));
    text(parent, "RUN", 11., ds::DIM);
    text(
        parent,
        format!("{run}: {plugin_id} / {tool_id}  ({} made)", made.len()),
        12.,
        theme.dim,
    );
    let tool = manifest(root, plugin_id.as_str())
        .and_then(|m| m.tools.into_iter().find(|t| t.id == *tool_id));
    match tool {
        None => text(
            parent,
            "This plugin or tool is not enabled in this project.",
            12.,
            theme.dim,
        ),
        Some(tool) => {
            let edits = view.runs.edits(run);
            for param in &tool.params {
                let value = edits
                    .and_then(|e| e.get(&param.id))
                    .or_else(|| args.get(&param.id))
                    .unwrap_or(&param.default)
                    .clone();
                control(parent, theme, run, param, &value);
            }
            button(
                parent,
                theme,
                "Update",
                Action::Run(Op::Update(false)),
                false,
            );
        }
    }
    if view.runs.refused == Some(Refused::Update) {
        button(
            parent,
            theme,
            "Overwrite",
            Action::Run(Op::Update(true)),
            false,
        );
    }
    button(parent, theme, "Detach", Action::Run(Op::Detach), false);
    button(
        parent,
        theme,
        "Remove",
        Action::Run(Op::Remove(false)),
        false,
    );
    if view.runs.refused == Some(Refused::Remove) {
        button(
            parent,
            theme,
            "Overwrite and remove",
            Action::Run(Op::Remove(true)),
            false,
        );
    }
}

fn control(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    run: &str,
    param: &plugin::Param,
    value: &serde_json::Value,
) {
    use plugin::ParamKind::*;
    text(parent, &param.label, 12., theme.dim);
    let set = |v| Action::Run(Op::Set(param.id.clone(), v));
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
        Choice if !param.options.is_empty() => {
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
            parent.spawn((
                RunField {
                    run: run.to_owned(),
                    param: param.clone(),
                },
                ds::text_field(),
                EditableText::new(shown(value)),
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

/// A setting's field keeps its value as it is typed, whenever it is valid,
/// so Update never misses a field still being edited.
pub fn commit_field(
    inputs: Query<(&RunField, &EditableText), Changed<EditableText>>,
    mut view: ResMut<View>,
) {
    for (field, input) in &inputs {
        let Ok(value) = field.param.parse(&input.value().to_string()) else {
            continue;
        };
        if view
            .runs
            .edits(&field.run)
            .and_then(|e| e.get(&field.param.id))
            != Some(&value)
        {
            set(&mut view.runs, &field.run, &field.param.id, value);
        }
    }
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
        Op::Set(param, value) => {
            set(state, &run, param, value.clone());
            return Ok(String::new());
        }
        Op::Update(overwrite) => {
            let args = state.edits(&run).cloned().unwrap_or_default();
            let op = ShapeOp::Plugin {
                plugin: None,
                tool: None,
                args: args.into(),
                seed: None,
                run: Some(run.clone()),
                overwrite: *overwrite,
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
        |commands| {
            let description = format!("{what} {run}");
            workspace.edit("You".into(), description.clone(), commands)?;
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
