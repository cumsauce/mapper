//! Inspected snapshots and the patches edit_map accepts against them.

use super::*;

/// The map as inspect_map reports it: matching entities, whole or summarized.
pub(super) fn inspected_project(
    project: &Project,
    filter: &Inspect,
) -> Result<(Value, usize), String> {
    let wanted = filter.name.as_ref().map(|name| name.to_lowercase());
    let mut value = serde_json::to_value(project).map_err(|e| e.to_string())?;
    let mut entities = serde_json::Map::new();
    for (id, entity) in &project.entities {
        let full = serde_json::to_value(entity).map_err(|e| e.to_string())?;
        let kind = full["kind"]["type"].clone();
        let [x, _, z] = entity.transform.translation;
        let matches = filter.ids.as_ref().is_none_or(|ids| ids.contains(id))
            && filter
                .group
                .as_ref()
                .is_none_or(|group| entity.group.as_ref() == Some(group))
            && wanted.as_ref().is_none_or(|wanted| {
                id.to_lowercase().contains(wanted) || entity.name.to_lowercase().contains(wanted)
            })
            && filter.kind.as_ref().is_none_or(|k| kind == k.as_str())
            && filter.area.is_none_or(|area| {
                x >= area.min[0] && x <= area.max[0] && z >= area.min[1] && z <= area.max[1]
            });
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
            if let Some(key) = set.keys().find(|key| {
                !["name", "transform", "hidden", "group", "components", "kind"]
                    .contains(&key.as_str())
            }) {
                return Err(format!("`{key}` is not a field a patch can set"));
            }
            let old = work.get(id).ok_or_else(|| format!("no entity `{id}`"))?;
            let mut value = serde_json::to_value(old).map_err(|e| e.to_string())?;
            // Another kind has other fields, so it replaces the old one.
            if set
                .get("kind")
                .and_then(|kind| kind.get("type"))
                .is_some_and(|new| *new != value["kind"]["type"])
            {
                value["kind"] = Value::Null;
            }
            let set = Value::Object(set.clone());
            merge(&mut value, &set);
            let entity: mapper::Entity =
                serde_json::from_value(value).map_err(|e| format!("patch `{id}`: {e}"))?;
            let kept = serde_json::to_value(&entity).map_err(|e| e.to_string())?;
            if let Some(path) = ignored(&set, &kept) {
                return Err(format!("patch `{id}`: unknown field `{path}`"));
            }
            work.insert(id.to_owned(), entity.clone());
            Ok(Command::Put { entity })
        })
        .collect()
}

/// JSON merge patch (RFC 7386): objects merge, null removes, the rest replaces.
pub(super) fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = json!({});
    }
    if let Value::Object(target) = target {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// A field in `patch` that the entity did not keep, so was probably mistyped.
pub(super) fn ignored(patch: &Value, kept: &Value) -> Option<String> {
    patch.as_object()?.iter().find_map(|(key, value)| {
        if value.is_null() {
            return None;
        }
        match kept.get(key) {
            None => Some(key.clone()),
            Some(kept) => ignored(value, kept).map(|rest| format!("{key}.{rest}")),
        }
    })
}
