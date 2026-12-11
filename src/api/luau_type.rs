//! Luau types from JSON schemas (as schemars writes them), so the tables
//! Luau reads and writes are typed from the same Rust that checks them.
//! Luau cannot say "between 1 and 6" or "matches this pattern": those stay
//! runtime checks, and the type is the plain kind of value.
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// Named types gathered from schemas: name to (doc, type).
#[derive(Default)]
pub struct Types {
    pub named: BTreeMap<String, (String, String)>,
}

impl Types {
    /// Adds a schema as type `name`, with its `$defs` as types of their own.
    /// A definition already present under the same name is kept.
    pub fn add(&mut self, name: &str, schema: &Value) {
        if let Some(defs) = schema.get("$defs").and_then(Value::as_object) {
            for (def, body) in defs {
                if !self.named.contains_key(def) {
                    let typed = render(body, 1);
                    self.named.insert(def.clone(), (doc_of(body), typed));
                }
            }
        }
        let typed = render(schema, 1);
        self.named.insert(name.to_owned(), (doc_of(schema), typed));
    }
}

/// The description a schema carries, if any.
pub fn doc_of(schema: &Value) -> String {
    schema
        .get("description")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned()
}

/// A schema as a one-line Luau type (for tables in the reference pages).
pub fn inline(schema: &Value) -> String {
    render(schema, 0)
}

fn optional(ty: String) -> String {
    if ty.ends_with('?') || ty == "any" {
        ty
    } else if ty.contains(" | ") || ty.contains(" & ") || ty.starts_with('(') {
        format!("({ty})?")
    } else {
        format!("{ty}?")
    }
}

fn union(parts: Vec<String>) -> String {
    let nullable = parts.iter().any(|p| p == "nil");
    let mut rest: Vec<String> = parts.into_iter().filter(|p| p != "nil").collect();
    rest.dedup();
    let joined = match rest.len() {
        0 => "nil".to_owned(),
        1 => rest.remove(0),
        _ => rest.join(" | "),
    };
    if nullable && joined != "nil" {
        optional(joined)
    } else {
        joined
    }
}

fn simple(kind: &str) -> String {
    match kind {
        "string" => "string",
        "number" | "integer" => "number",
        "boolean" => "boolean",
        "null" => "nil",
        "array" => "{any}",
        "object" => "{[string]: any}",
        _ => "any",
    }
    .to_owned()
}

fn literal(value: &Value) -> String {
    match value {
        Value::String(s) => format!("\"{s}\""),
        Value::Null => "nil".into(),
        Value::Bool(_) => "boolean".into(),
        Value::Number(_) => "number".into(),
        _ => "any".into(),
    }
}

/// Luau's reserved words, which a table field cannot be named bare.
const RESERVED: &[&str] = &[
    "and", "break", "do", "else", "elseif", "end", "false", "for", "function", "if", "in", "local",
    "nil", "not", "or", "repeat", "return", "then", "true", "until", "while",
];

fn field_name(name: &str) -> String {
    let plain = name
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && !RESERVED.contains(&name);
    if plain {
        name.to_owned()
    } else {
        format!("[\"{name}\"]")
    }
}

/// Renders a schema. `indent` above 0 writes objects over several lines,
/// with property docs as `---` comments; 0 writes one line.
fn render(schema: &Value, indent: usize) -> String {
    let Some(map) = schema.as_object() else {
        return "any".into();
    };
    if let Some(Value::String(at)) = map.get("$ref") {
        return at.rsplit('/').next().unwrap_or("any").to_owned();
    }
    if let Some(value) = map.get("const") {
        return literal(value);
    }
    if let Some(Value::Array(values)) = map.get("enum") {
        return union(values.iter().map(literal).collect());
    }
    let mut parts = Vec::new();
    for key in ["oneOf", "anyOf"] {
        if let Some(Value::Array(options)) = map.get(key) {
            parts.push(union(options.iter().map(|o| render(o, indent)).collect()));
        }
    }
    if let Some(Value::Array(all)) = map.get("allOf") {
        parts.extend(all.iter().map(|o| render(o, indent)));
    }
    let base = match map.get("type") {
        Some(Value::String(kind)) => Some(typed(kind, map, indent)),
        Some(Value::Array(kinds)) => Some(union(
            kinds
                .iter()
                .filter_map(Value::as_str)
                .map(|k| typed(k, map, indent))
                .collect(),
        )),
        _ if map.contains_key("properties") => Some(typed("object", map, indent)),
        _ => None,
    };
    let base = base.filter(|b| b != "{[string]: any}" || parts.is_empty());
    match (base, parts.len()) {
        (Some(base), 0) => base,
        (None, 0) => "any".into(),
        (None, 1) => parts.remove(0),
        (base, _) => {
            let wrap = |p: String| {
                if p.contains(" | ") {
                    format!("({p})")
                } else {
                    p
                }
            };
            base.into_iter()
                .chain(parts)
                .map(wrap)
                .collect::<Vec<_>>()
                .join(" & ")
        }
    }
}

fn typed(kind: &str, map: &Map<String, Value>, indent: usize) -> String {
    match kind {
        "array" => {
            let item = match (map.get("items"), map.get("prefixItems")) {
                (Some(items), _) if items.is_object() => render(items, indent),
                (_, Some(Value::Array(tuple))) => {
                    let mut kinds: Vec<String> = tuple.iter().map(|t| render(t, indent)).collect();
                    kinds.dedup();
                    if kinds.len() == 1 {
                        kinds.remove(0)
                    } else {
                        "any".into()
                    }
                }
                _ => "any".into(),
            };
            if item.contains(" | ") || item.ends_with('?') {
                format!("{{({item})}}")
            } else {
                format!("{{{item}}}")
            }
        }
        "object" => object(map, indent),
        other => simple(other),
    }
}

fn object(map: &Map<String, Value>, indent: usize) -> String {
    let required: Vec<&str> = map
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let props = map.get("properties").and_then(Value::as_object);
    let extra = match map.get("additionalProperties") {
        Some(Value::Object(schema)) => Some(render(&Value::Object(schema.clone()), indent)),
        _ => None,
    };
    let Some(props) = props.filter(|p| !p.is_empty()) else {
        return match extra {
            Some(value) => format!("{{[string]: {value}}}"),
            // Declared with no fields: an empty table (an element kind that
            // takes only children).
            None if props.is_some() => "{}".into(),
            None => "{[string]: any}".into(),
        };
    };
    let fields: Vec<(String, String)> = props
        .iter()
        .map(|(name, schema)| {
            let mut ty = render(schema, if indent > 0 { indent + 1 } else { 0 });
            if !required.contains(&name.as_str()) {
                ty = optional(ty);
            }
            (format!("{}: {ty}", field_name(name)), doc_of(schema))
        })
        .collect();
    if indent == 0 {
        let inner: Vec<_> = fields.into_iter().map(|(f, _)| f).collect();
        return format!("{{ {} }}", inner.join(", "));
    }
    let pad = "\t".repeat(indent);
    let mut out = String::from("{\n");
    for (field, doc) in fields {
        for line in doc.lines().filter(|l| !l.trim().is_empty()) {
            out += &format!("{pad}--- {}\n", line.trim());
        }
        out += &format!("{pad}{field},\n");
    }
    out += &"\t".repeat(indent - 1);
    out.push('}');
    out
}
