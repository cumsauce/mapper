//! Inspected snapshots and the patches edit_map accepts against them.

use super::*;

/// The map as inspect_map reports it: matching entities, whole or summarized.
pub(super) fn inspected_project(
    project: &Project,
    filter: &Inspect,
) -> Result<(Value, usize), String> {
    let wanted = mapper::filter::Filter {
        ids: filter.ids.clone(),
        kind: filter.kind.clone(),
        group: filter.group.clone(),
        name: filter.name.clone(),
        area: filter.area.map(|area| mapper::filter::Area {
            min: area.min,
            max: area.max,
        }),
    };
    let mut value = serde_json::to_value(project).map_err(|e| e.to_string())?;
    let mut entities = serde_json::Map::new();
    for (id, entity) in &project.entities {
        let full = serde_json::to_value(entity).map_err(|e| e.to_string())?;
        let kind = full["kind"]["type"].clone();
        let matches = wanted.matches(entity);
        if matches {
            let shown = if filter.summary {
                json!({
                    "name": entity.name, "kind": kind, "group": entity.group,
                    "translation": entity.transform.translation, "hidden": entity.hidden,
                })
            } else {
                full
            };
            entities.insert(id.clone(), shown);
        }
    }
    let matched = entities.len();
    value["entities"] = Value::Object(entities);
    Ok((value, matched))
}

/// Turn each `patch` command into a `put` of the entity it changes, as it was
/// in `base`. Only the patched fields differ, so only they are submitted.
pub(super) fn expand_patches(base: &Project, commands: Vec<Value>) -> Result<Vec<Command>, String> {
    let mut work = base.entities.clone();
    commands
        .into_iter()
        .map(|command| {
            if command["command"] != "patch" {
                let command: Command =
                    serde_json::from_value(command).map_err(|e| e.to_string())?;
                if let Command::Put { entity } = &command {
                    work.insert(entity.id.clone(), entity.clone());
                }
                return Ok(command);
            }
            let id = command["id"].as_str().ok_or("patch needs an id")?;
            let set = command["set"]
                .as_object()
                .ok_or("patch needs a `set` object of the fields to change")?;
            let old = work.get(id).ok_or_else(|| format!("no entity `{id}`"))?;
            let entity = mapper::patch::patch(old, set)?;
            work.insert(id.to_owned(), entity.clone());
            Ok(Command::Put { entity })
        })
        .collect()
}
