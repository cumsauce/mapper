//! Checks a plugin op's arguments against its `params_schema`, and a plugin
//! kind's entities against its `schema`: the part of JSON Schema they need
//! (`type`, `properties`, `required`, `additionalProperties` as `false` or a
//! schema for every other value, `items`, `minItems`, `maxItems`, `enum`,
//! `minimum`, `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `propertyNames`
//! and `oneOf`).
//! [`fill`] writes each missing property's `default`. Anything else in a
//! schema is description.
use serde_json::{Map, Value};

fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

fn fits(value: &Value, wanted: &str) -> bool {
    match wanted {
        "integer" => value.as_f64().is_some_and(|n| n.fract() == 0.),
        other => kind(value) == other,
    }
}

/// `Ok` when `value` fits `schema`; otherwise what is wrong, naming `at`.
pub fn check(schema: &Value, value: &Value, at: &str) -> Result<(), String> {
    let Some(schema) = schema.as_object() else {
        return Ok(());
    };
    let name = if at.is_empty() { "the arguments" } else { at };
    match schema.get("type") {
        Some(Value::String(wanted)) if !fits(value, wanted) => {
            return Err(format!("`{name}` must be {wanted}, not {value}"));
        }
        Some(Value::Array(types))
            if !types
                .iter()
                .filter_map(Value::as_str)
                .any(|t| fits(value, t)) =>
        {
            let types: Vec<&str> = types.iter().filter_map(Value::as_str).collect();
            return Err(format!(
                "`{name}` must be {}, not {value}",
                types.join(" or ")
            ));
        }
        _ => {}
    }
    if let Some(Value::Array(options)) = schema.get("enum") {
        if !options.contains(value) {
            // Worded as serde words an unknown enum variant.
            let plain = |v: &Value| v.as_str().map_or_else(|| v.to_string(), str::to_owned);
            let names: Vec<String> = options.iter().map(|o| format!("`{}`", plain(o))).collect();
            return Err(format!(
                "unknown variant `{}`, expected one of {}",
                plain(value),
                names.join(", ")
            ));
        }
    }
    if let Some(n) = value.as_f64() {
        let bound = |key: &str| schema.get(key).and_then(Value::as_f64);
        if bound("minimum").is_some_and(|low| n < low)
            || bound("maximum").is_some_and(|high| n > high)
            || bound("exclusiveMinimum").is_some_and(|low| n <= low)
            || bound("exclusiveMaximum").is_some_and(|high| n >= high)
        {
            return Err(format!("`{name}` is out of range: {value}"));
        }
    }
    if let Some(Value::Array(options)) = schema.get("oneOf") {
        let mut tried = Vec::new();
        for option in options {
            match check(option, value, at) {
                Ok(()) => return Ok(()),
                Err(error) => tried.push(error),
            }
        }
        // Report the option that got past its tag, if one did.
        let near = tried.iter().find(|e| !e.starts_with("unknown variant"));
        return Err(near.or(tried.first()).cloned().unwrap_or_default());
    }
    match value {
        Value::Object(map) => object(schema, map, at)?,
        Value::Array(items) => {
            let count = |key: &str| schema.get(key).and_then(Value::as_u64);
            if count("minItems").is_some_and(|n| (items.len() as u64) < n)
                || count("maxItems").is_some_and(|n| (items.len() as u64) > n)
            {
                return Err(format!("`{name}` has the wrong number of items"));
            }
            if let Some(each) = schema.get("items") {
                for (i, item) in items.iter().enumerate() {
                    check(each, item, &format!("{name}[{i}]"))?;
                }
            }
        }
        _ => {}
    }
    Ok(())
}

fn object(schema: &Map<String, Value>, map: &Map<String, Value>, at: &str) -> Result<(), String> {
    if let Some(Value::Array(required)) = schema.get("required") {
        if let Some(missing) = required
            .iter()
            .filter_map(Value::as_str)
            .find(|key| !map.contains_key(*key))
        {
            let missing = if at.is_empty() {
                missing.to_owned()
            } else {
                format!("{at}.{missing}")
            };
            return Err(format!("missing field `{missing}`"));
        }
    }
    let properties = schema.get("properties").and_then(Value::as_object);
    for (key, item) in map {
        let inner = if at.is_empty() {
            key.clone()
        } else {
            format!("{at}.{key}")
        };
        if let Some(names) = schema.get("propertyNames") {
            check(names, &Value::String(key.clone()), &inner)?;
        }
        match (
            properties.and_then(|p| p.get(key)),
            schema.get("additionalProperties"),
        ) {
            (Some(sub), _) => check(sub, item, &inner)?,
            (None, Some(Value::Bool(false))) => {
                return Err(format!("unknown field `{inner}`"));
            }
            (None, Some(other @ Value::Object(_))) => check(other, item, &inner)?,
            (None, _) => {}
        }
    }
    Ok(())
}

/// [`check`] for the fields of an object, such as an entity's data.
pub fn check_map(schema: &Value, map: &Map<String, Value>) -> Result<(), String> {
    match schema.as_object() {
        Some(schema) => object(schema, map, ""),
        None => Ok(()),
    }
}

/// Writes the `default` of every property `value` leaves out, all the way
/// down. Under `oneOf`, the first option `value` fits gives the defaults.
pub fn fill(schema: &Value, value: &mut Value) {
    let Some(schema) = schema.as_object() else {
        return;
    };
    if let Some(Value::Array(options)) = schema.get("oneOf") {
        if let Some(option) = options.iter().find(|o| check(o, value, "").is_ok()) {
            fill(option, value);
        }
    }
    match value {
        Value::Object(map) => fill_object(schema, map),
        Value::Array(items) => {
            if let Some(each) = schema.get("items") {
                items.iter_mut().for_each(|item| fill(each, item));
            }
        }
        _ => {}
    }
}

fn fill_object(schema: &Map<String, Value>, map: &mut Map<String, Value>) {
    if let Some(properties) = schema.get("properties").and_then(Value::as_object) {
        for (key, sub) in properties {
            match map.get_mut(key) {
                Some(item) => fill(sub, item),
                None => {
                    if let Some(default) = sub.get("default") {
                        let mut default = default.clone();
                        fill(sub, &mut default);
                        map.insert(key.clone(), default);
                    }
                }
            }
        }
    }
    if let Some(other @ Value::Object(_)) = schema.get("additionalProperties") {
        let known = schema.get("properties").and_then(Value::as_object);
        for (key, item) in map.iter_mut() {
            if known.is_none_or(|k| !k.contains_key(key)) {
                fill(other, item);
            }
        }
    }
}

/// [`fill`] for the fields of an object, such as an entity's data.
pub fn fill_map(schema: &Value, map: &mut Map<String, Value>) {
    if let Some(schema) = schema.as_object() {
        fill_object(schema, map);
    }
}

#[cfg(test)]
mod tests {
    use super::check;
    use serde_json::json;

    #[test]
    fn arguments_are_checked_against_the_schema() {
        let schema = json!({"type": "object", "required": ["id"], "properties": {
            "id": {"type": "string"},
            "at": {"type": ["array", "null"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
            "mode": {"enum": ["a", "b"]},
            "seed": {"type": "integer", "minimum": 0},
        }});
        assert!(
            check(
                &schema,
                &json!({"id": "x", "at": [1, 2], "mode": "a", "seed": 3}),
                ""
            )
            .is_ok()
        );
        assert!(check(&schema, &json!({"id": "x", "at": null, "extra": 1}), "").is_ok());
        for bad in [
            json!({}),
            json!({"id": 1}),
            json!({"id": "x", "at": [1]}),
            json!({"id": "x", "mode": "c"}),
            json!({"id": "x", "seed": -1}),
            json!({"id": "x", "seed": 0.5}),
        ] {
            assert!(check(&schema, &bad, "").is_err(), "{bad}");
        }
    }
}
