//! The editor's own panels as described UI. Their scripts (`ui/*.luau`) read
//! plain data this module makes (`ctx.inspector`), and their binds and
//! `editor:` actions come back here:
//!
//! - `selected.<path>`: a value anywhere in the selected entity
//!   (`transform.translation.0`, `name`, `kind.size.2`), one undoable edit;
//!   moving a parent carries its children; a plugin kind's field left out
//!   is added (see [`super::kind_fields`]);
//! - `component.<component>.<field>`: a component field of the selection, or
//!   of the entity about to be placed;
//! - `skin.face`, `skin.material`, `skin.tile`, `skin.offset.<0|1>`,
//!   `skin.rotation`: the chosen face's material and its mapping;
//! - `cut_target.<id>`: whether the selected cut carves that solid;
//! - `run.<param>`: a setting of the selected plugin run, kept for Update;
//! - `assets.search`: what the Assets tab lists;
//! - actions `editor:edit_in_modeler`, `editor:link_source`,
//!   `editor:assign_model`, `editor:reset_face`, `editor:run:<update |
//!   overwrite | detach | remove | remove_overwrite>`, `editor:import`,
//!   `editor:place:<file>` (an asset to place).
use super::*;
use serde_json::{Value, json};

/// The Inspector's data: what is selected, and every group it shows.
pub fn inspector(view: &View, project: &mapper::Project, root: Option<&Path>, host: bool) -> Value {
    let definitions = project.definitions.as_ref();
    if let Some(draft) = view
        .pending_entity
        .as_ref()
        .filter(|e| !e.components.is_empty())
    {
        return json!({
            "state": "draft",
            "entity": draft,
            "model": model(draft),
            "components": components(draft, definitions),
        });
    }
    let chosen = selection::chosen(view).len();
    if chosen > 1 {
        return json!({ "state": "many", "count": chosen });
    }
    let Some(entity) = view
        .selected
        .as_ref()
        .and_then(|id| project.entities.get(id))
    else {
        return json!({ "state": "none" });
    };
    let (stem, modeler) = match &entity.kind {
        EntityKind::LinkedProp { asset, source, .. } => (
            asset
                .file_stem()
                .map(|s| s.to_string_lossy().replace(['-', '_'], " ")),
            host.then_some(if source.is_some() { "edit" } else { "link" }),
        ),
        _ => (None, None),
    };
    json!({
        "state": "one",
        "entity": entity,
        "stem": stem,
        "modeler": modeler,
        "model": model(entity),
        "material": materials::model(view, entity, root),
        "cut": cuts::model(project, entity),
        "components": components(entity, definitions),
        "run": runs::owner(project, &entity.id).map(|run| runs::model(view, root, run)),
        "kind": kind_fields::model(entity),
    })
}

/// The Assets tab's data: the search and the model files matching it.
pub fn assets(view: &View, root: Option<&Path>) -> Value {
    let files: Vec<String> = root
        .map(|root| outline::project_assets(root, &view.asset_search))
        .unwrap_or_default()
        .iter()
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    json!({ "search": view.asset_search, "files": files, "saved": root.is_some() })
}

/// The model a marker or linked prop shows, `{ name }` (none chosen: null).
fn model(entity: &MapEntity) -> Value {
    match &entity.kind {
        EntityKind::LinkedProp { asset, .. } => {
            json!({ "name": asset.file_stem().map(|s| s.to_string_lossy()) })
        }
        EntityKind::Marker { .. } => json!({ "name": null }),
        _ => Value::Null,
    }
}

/// Each component with its fields: `{ name, fields = { {field, label, type,
/// value} } }`; a value is a boolean for `bool`, else its text.
fn components(entity: &MapEntity, definitions: Option<&mapper::definitions::Definitions>) -> Value {
    let Some(definitions) = definitions else {
        return json!([]);
    };
    let mut all = Vec::new();
    for (component, values) in &entity.components {
        let Some(definition) = definitions.components.get(component) else {
            continue;
        };
        let fields: Vec<Value> = definition
            .fields
            .iter()
            .map(|(field, info)| {
                let value = values
                    .get(field)
                    .or(info.default.as_ref())
                    .cloned()
                    .unwrap_or(Value::Null);
                let value = match (info.field_type.as_str(), value) {
                    ("bool", value) => Value::Bool(value.as_bool().unwrap_or(false)),
                    (_, Value::String(text)) => Value::String(text),
                    (_, Value::Null) => Value::String(String::new()),
                    (_, value) => Value::String(value.to_string()),
                };
                json!({
                    "field": field,
                    "label": info.label,
                    "type": info.field_type,
                    "value": value,
                })
            })
            .collect();
        all.push(json!({ "name": component, "fields": fields }));
    }
    Value::Array(all)
}

/// The editor's action for `editor:<name>`.
pub fn action(name: &str) -> Result<Action, String> {
    if let Some(action) = super::scene_ui::action(name)
        .or_else(|| super::header_ui::action(name))
        .or_else(|| super::tools_ui::action(name))
        .or_else(|| super::people_ui::action(name))
    {
        return Ok(action);
    }
    if let Some(todo) = super::settings::action(name) {
        return Ok(Action::Settings(todo));
    }
    if let Some(file) = name.strip_prefix("place:") {
        return Ok(Action::PlaceAsset(file.into()));
    }
    Ok(match name {
        "edit_in_modeler" => Action::EditInModeler,
        "link_source" => Action::LinkSource,
        "assign_model" => Action::AssignModel,
        "reset_face" => Action::ResetFace,
        "run:update" => Action::Run(runs::Op::Update(false)),
        "run:overwrite" => Action::Run(runs::Op::Update(true)),
        "run:detach" => Action::Run(runs::Op::Detach),
        "run:remove" => Action::Run(runs::Op::Remove(false)),
        "run:remove_overwrite" => Action::Run(runs::Op::Remove(true)),
        "import" => Action::Add,
        other => return Err(format!("`editor:{other}` is not an editor action")),
    })
}

/// What an editor panel's bind does; `None` for a bind that is not one.
pub fn change(
    session: &Session,
    view: &mut View,
    bind: &str,
    value: &Value,
) -> Option<Result<(), String>> {
    let (head, rest) = bind.split_once('.')?;
    if let Some(done) = super::settings::change(view, bind, value) {
        return Some(done);
    }
    if bind == "assets.search" {
        view.asset_search = value.as_str().unwrap_or_default().to_owned();
        view.ui_generation = None;
        return Some(Ok(()));
    }
    if !matches!(
        head,
        "selected" | "component" | "skin" | "cut_target" | "run"
    ) {
        return None;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return Some(Err("the map is busy".into()));
    };
    let done = match head {
        "selected" => set_selected(view, &mut workspace, rest, value),
        "component" => match rest.split_once('.') {
            Some((component, field)) => {
                set_component(view, &mut workspace, component, field, value)
            }
            None => Err(format!("`{bind}` is not component.<component>.<field>")),
        },
        "skin" => materials::set(view, &mut workspace, rest, value),
        "cut_target" => match view
            .selected
            .as_ref()
            .and_then(|id| workspace.editor.project.entities.get(id))
            .cloned()
        {
            Some(cut) => cuts::toggle(&mut workspace, &cut, rest),
            None => Ok(()),
        },
        _ => runs::set_param(&workspace, view, rest, value),
    };
    view.ui_generation = None;
    Some(done)
}

/// `value` at `path` (`a.b.0`) in `json`, which must already hold it.
pub fn set_path(json: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let missing = || format!("`{path}` is not there");
    let mut at = json;
    for key in path.split('.') {
        at = match at {
            Value::Object(map) => map.get_mut(key).ok_or_else(missing)?,
            Value::Array(list) => key
                .parse::<usize>()
                .ok()
                .and_then(|i| list.get_mut(i))
                .ok_or_else(missing)?,
            _ => return Err(missing()),
        };
    }
    *at = value;
    Ok(())
}

/// Makes `path` (`a.b.c`) in `json` an object at each step that is not
/// there yet, the last one null, so [`set_path`] can set it. Lists are left
/// as they are.
fn add_path(json: &mut Value, path: &str) {
    let mut at = json;
    let keys: Vec<&str> = path.split('.').collect();
    for (i, key) in keys.iter().enumerate() {
        let last = i + 1 == keys.len();
        at = match at {
            Value::Object(map) => map.entry(*key).or_insert_with(|| {
                if last {
                    Value::Null
                } else {
                    Value::Object(Default::default())
                }
            }),
            Value::Array(list) => match key.parse::<usize>().ok().and_then(|i| list.get_mut(i)) {
                Some(next) => next,
                None => return,
            },
            _ => return,
        };
    }
}

fn set_selected(
    view: &View,
    workspace: &mut mapper::workspace::Workspace,
    path: &str,
    value: &Value,
) -> Result<(), String> {
    let Some(before) = view
        .selected
        .as_ref()
        .and_then(|id| workspace.editor.project.entities.get(id))
        .cloned()
    else {
        return Ok(());
    };
    // Switching a brush between add and cut renames and reparents it.
    if path == "kind.operation" {
        let next = serde_json::from_value(value.clone()).map_err(|e| e.to_string())?;
        return set_brush_operation(next, view, workspace);
    }
    let mut json = serde_json::to_value(&before).map_err(|e| e.to_string())?;
    // A plugin kind's field may be left out until it is first set; its
    // plugin's schema checks what is written.
    if matches!(before.kind, EntityKind::Custom { .. }) && path.starts_with("kind.") {
        add_path(&mut json, path);
    }
    set_path(&mut json, path, value.clone())?;
    let entity: MapEntity = serde_json::from_value(json).map_err(|e| format!("{path}: {e}"))?;
    if entity == before {
        return Ok(());
    }
    let description = format!("Edited {}", entity.name);
    let project = &workspace.editor.project;
    let commands = selection::carried(project, &before, entity)
        .into_iter()
        .map(|entity| Command::Put { entity })
        .collect();
    workspace.edit("You".into(), description, commands)
}

/// A component field of the entity being placed, or of the selection. Text
/// is read as JSON for fields that are not strings.
fn set_component(
    view: &mut View,
    workspace: &mut mapper::workspace::Workspace,
    component: &str,
    field: &str,
    value: &Value,
) -> Result<(), String> {
    let draft = view
        .pending_entity
        .clone()
        .filter(|e| !e.components.is_empty());
    let is_draft = draft.is_some();
    let Some(mut entity) = draft.or_else(|| {
        view.selected
            .as_ref()
            .and_then(|id| workspace.editor.project.entities.get(id))
            .cloned()
    }) else {
        return Ok(());
    };
    let ty = workspace
        .editor
        .project
        .definitions
        .as_ref()
        .and_then(|d| d.components.get(component))
        .and_then(|d| d.fields.get(field))
        .map(|f| f.field_type.clone())
        .unwrap_or_default();
    let value = match value {
        Value::String(text) if !matches!(ty.as_str(), "string" | "ref") => {
            serde_json::from_str(text).map_err(|e| format!("Invalid value: {e}"))?
        }
        other => other.clone(),
    };
    if matches!(ty.as_str(), "f32" | "i32" | "u32") && !value.is_number() {
        return Err("Enter a numeric value".into());
    }
    let Some(fields) = entity
        .components
        .get_mut(component)
        .and_then(Value::as_object_mut)
    else {
        return Ok(());
    };
    fields.insert(field.to_owned(), value);
    if let Some(definitions) = &workspace.editor.project.definitions {
        definitions.validate_components(&entity.components)?;
    }
    if is_draft {
        view.pending_entity = Some(entity);
        Ok(())
    } else {
        workspace.edit(
            "You".into(),
            format!("Edited {}", entity.name),
            vec![Command::Put { entity }],
        )
    }
}
