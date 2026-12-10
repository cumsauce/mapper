//! Changing part of an entity: a JSON merge patch over the fields a person
//! may set. MCP's `patch` command and scripts' `map.patch` share it.
use crate::Entity;
use serde_json::{Map, Value, json};

/// The entity fields a patch may set.
pub const FIELDS: &[&str] = &["name", "transform", "hidden", "group", "components", "kind"];

/// `old` with `set` merged in: objects merge, arrays and values replace and
/// `null` clears an optional field. A new `kind.type` replaces the kind.
pub fn patch(old: &Entity, set: &Map<String, Value>) -> Result<Entity, String> {
    let id = &old.id;
    if let Some(key) = set.keys().find(|key| !FIELDS.contains(&key.as_str())) {
        return Err(format!("`{key}` is not a field a patch can set"));
    }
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
    let entity: Entity = serde_json::from_value(value).map_err(|e| format!("patch `{id}`: {e}"))?;
    let kept = serde_json::to_value(&entity).map_err(|e| e.to_string())?;
    if let Some(path) = ignored(&set, &kept) {
        return Err(format!("patch `{id}`: unknown field `{path}`"));
    }
    Ok(entity)
}

/// JSON merge patch (RFC 7386): objects merge, null removes, the rest replaces.
pub fn merge(target: &mut Value, patch: &Value) {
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
fn ignored(patch: &Value, kept: &Value) -> Option<String> {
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

#[cfg(test)]
mod tests {
    use super::*;

    fn crate_entity() -> Entity {
        serde_json::from_value(json!({
            "id": "crate", "name": "Crate", "revision": 3, "group": "props",
            "transform": {"translation": [1, 0, 1], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "marker", "category": "loot"}
        }))
        .unwrap()
    }

    #[test]
    fn merges_objects_and_clears_nulls() {
        let set = json!({"transform": {"translation": [2, 0, 1]}, "group": null});
        let done = patch(&crate_entity(), set.as_object().unwrap()).unwrap();
        assert_eq!(done.transform.translation, [2., 0., 1.]);
        assert_eq!(done.transform.scale, [1., 1., 1.]);
        assert_eq!(done.group, None);
        assert_eq!(done.name, "Crate");
    }

    #[test]
    fn refuses_unknown_fields() {
        let bad = json!({"revision": 9});
        assert!(patch(&crate_entity(), bad.as_object().unwrap()).is_err());
        let typo = json!({"transform": {"translaton": [0, 0, 0]}});
        let error = patch(&crate_entity(), typo.as_object().unwrap()).unwrap_err();
        assert!(error.contains("transform.translaton"), "{error}");
    }
}
