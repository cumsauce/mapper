//! A plugin kind's own fields in the Inspector, made from the JSON schema its
//! plugin declares (`kind_docs`), so every kind of every plugin can be edited
//! without UI of its own. `ui/inspector.luau` draws what [`model`] gives:
//!
//! - `number` (number or integer), `toggle` (boolean), `choice` (a string
//!   with `enum`), `text` (any other string) and `vector` (a list of two to
//!   four numbers of fixed length) are edited in place through
//!   `selected.kind.<path>` binds;
//! - `group`: a nested object, its fields under a small heading, one level
//!   deep;
//! - `count`: anything else (a list of points or items, a deeper object),
//!   shown by its size and edited by the plugin's ops.
//!
//! Properties come in name order. A property the entity leaves out shows its
//! schema `default`, else its `minimum`, else empty; setting it adds it.
use mapper::{Entity as MapEntity, EntityKind};
use serde_json::{Map, Value, json};

/// The section for `entity`'s kind, or null when no plugin in use defines
/// its kind with a schema.
pub fn model(entity: &MapEntity) -> Value {
    let EntityKind::Custom { kind, data } = &entity.kind else {
        return Value::Null;
    };
    let Some(doc) = mapper::generate::kind_doc(kind) else {
        return Value::Null;
    };
    let Some(properties) = doc.schema.get("properties").and_then(Value::as_object) else {
        return Value::Null;
    };
    let plugin = mapper::plugin::registry::active()
        .kinds()
        .into_iter()
        .find(|(k, _)| k == kind)
        .map(|(_, plugin)| plugin);
    json!({
        "title": label(kind, &Value::Null),
        "plugin": plugin,
        "about": doc.about,
        "fields": fields(properties, &Value::Object(data.clone()), "kind", 0),
    })
}

/// The fields of `properties` as `values` holds them, their binds under
/// `path`.
fn fields(properties: &Map<String, Value>, values: &Value, path: &str, depth: u32) -> Vec<Value> {
    properties
        .iter()
        .map(|(key, schema)| {
            field(
                key,
                schema,
                values.get(key),
                &format!("{path}.{key}"),
                depth,
            )
        })
        .collect()
}

fn field(key: &str, schema: &Value, value: Option<&Value>, path: &str, depth: u32) -> Value {
    let default = schema.get("default");
    let value = value.or(default);
    let label = label(key, schema);
    let about = schema.get("description").and_then(Value::as_str);
    let number = |name: &str| schema.get(name).and_then(Value::as_f64);
    let base = |kind: &str| json!({"type": kind, "label": label, "path": path, "about": about});
    let mut out = match kind_of(schema) {
        "number" | "integer" => {
            let mut out = base("number");
            out["value"] = json!(
                value
                    .and_then(Value::as_f64)
                    .or(number("minimum"))
                    .unwrap_or(0.)
            );
            out["min"] = json!(number("minimum"));
            out["max"] = json!(number("maximum"));
            out
        }
        "boolean" => {
            let mut out = base("toggle");
            out["value"] = json!(value.and_then(Value::as_bool).unwrap_or(false));
            out
        }
        "string" if schema.get("enum").is_some_and(Value::is_array) => {
            let mut out = base("choice");
            out["options"] = schema["enum"].clone();
            out["value"] = json!(value.and_then(Value::as_str));
            out
        }
        "string" => {
            let mut out = base("text");
            out["value"] = json!(value.and_then(Value::as_str).unwrap_or_default());
            out
        }
        "array" if vector_length(schema).is_some() => {
            let n = vector_length(schema).unwrap_or(3);
            let mut numbers: Vec<f64> = value
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_f64).collect())
                .unwrap_or_default();
            numbers.resize(n, 0.);
            let mut out = base("vector");
            out["value"] = json!(numbers);
            out["min"] = json!(number_of(&schema["items"], "minimum"));
            out["max"] = json!(number_of(&schema["items"], "maximum"));
            out
        }
        "object" if depth == 0 => {
            let mut out = base("group");
            let empty = Map::new();
            let inner = schema
                .get("properties")
                .and_then(Value::as_object)
                .unwrap_or(&empty);
            out["fields"] = json!(fields(
                inner,
                value.unwrap_or(&Value::Null),
                path,
                depth + 1
            ));
            out
        }
        _ => {
            let mut out = base("count");
            out["value"] = json!(match value {
                Some(Value::Array(list)) => format!("{} items", list.len()),
                Some(Value::Object(map)) => format!("{} fields", map.len()),
                Some(Value::Null) | None => "none".to_owned(),
                Some(other) => other.to_string(),
            });
            out
        }
    };
    if about.is_none() {
        out.as_object_mut().map(|o| o.remove("about"));
    }
    out
}

/// The schema's type, the first that is not `null` when it lists several.
fn kind_of(schema: &Value) -> &str {
    match schema.get("type") {
        Some(Value::String(kind)) => kind,
        Some(Value::Array(kinds)) => kinds
            .iter()
            .filter_map(Value::as_str)
            .find(|k| *k != "null")
            .unwrap_or(""),
        _ if schema.get("enum").is_some() => "string",
        _ => "",
    }
}

/// How many numbers a fixed-length list of numbers holds, two to four.
fn vector_length(schema: &Value) -> Option<usize> {
    let items = schema.get("items")?;
    if !matches!(kind_of(items), "number" | "integer") {
        return None;
    }
    let least = schema.get("minItems")?.as_u64()?;
    let most = schema.get("maxItems")?.as_u64()?;
    (least == most && (2..=4).contains(&least)).then_some(least as usize)
}

fn number_of(schema: &Value, name: &str) -> Option<f64> {
    schema.get(name).and_then(Value::as_f64)
}

/// The schema's `title`, else the name with its first letter up and
/// underscores as spaces.
fn label(key: &str, schema: &Value) -> String {
    if let Some(title) = schema.get("title").and_then(Value::as_str) {
        return title.to_owned();
    }
    let spaced = key.replace('_', " ");
    let mut chars = spaced.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars).collect())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
