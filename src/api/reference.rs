//! Renders the declarations: Markdown reference pages and Luau definition
//! files. The output is deterministic, so tests can compare it with what is
//! checked in.
use super::{Luau, Sandbox, luau_type};
use serde_json::Value;

/// What every generated file says first.
pub const GENERATED: &str = "Generated from Mapper's source (src/api); do not edit. \
    Regenerate with `MAPPER_BLESS=1 cargo test reference`.";

fn cell(text: &str) -> String {
    text.replace('|', "\\|").replace('\n', " ")
}

/// Items grouped by what holds them: a global table, a type, or none
/// (globals of their own), in the order they are declared.
fn groups(items: &[Luau]) -> Vec<(String, Vec<(String, Luau)>)> {
    let mut out: Vec<(String, Vec<(String, Luau)>)> = Vec::new();
    for item in items {
        let (holder, member) = match item.name.find(['.', ':']) {
            Some(at) => (&item.name[..at], &item.name[at + 1..]),
            None => ("", item.name),
        };
        match out.iter_mut().find(|(h, _)| h == holder) {
            Some((_, members)) => members.push((member.to_owned(), *item)),
            None => out.push((holder.to_owned(), vec![(member.to_owned(), *item)])),
        }
    }
    out
}

fn is_type(holder: &str) -> bool {
    holder.chars().next().is_some_and(char::is_uppercase)
}

/// One sandbox's section of the Luau reference.
pub fn sandbox_markdown(sandbox: &Sandbox) -> String {
    let mut out = format!("## {}\n\n{}\n\n", sandbox.title, sandbox.about);
    out += &format!(
        "Definitions for editors: [`types/{}.d.luau`](../../types/{}.d.luau).\n\n",
        sandbox.id, sandbox.id
    );
    for (holder, members) in groups(&sandbox.items) {
        let heading = match holder.as_str() {
            "" => "Globals".to_owned(),
            h if is_type(h) => format!("`{h}`"),
            h => format!("`{h}`"),
        };
        out += &format!("### {heading}\n\n| Name | Type | |\n| --- | --- | --- |\n");
        for (_, item) in members {
            out += &format!(
                "| `{}` | `{}` | {} |\n",
                item.name,
                cell(item.ty),
                cell(item.doc)
            );
        }
        out.push('\n');
    }
    out += "### Types\n\n| Type | Luau | |\n| --- | --- | --- |\n";
    for shape in &sandbox.shapes {
        out += &format!(
            "| `{}` | `{}` | {} |\n",
            shape.name,
            cell(shape.ty),
            cell(shape.doc)
        );
    }
    for (name, schema) in &sandbox.schemas {
        let doc = luau_type::doc_of(schema);
        let doc = doc.lines().next().unwrap_or_default();
        out += &format!(
            "| `{name}` | from the JSON schema | {} See `describe_op`. |\n",
            cell(doc)
        );
    }
    out.push('\n');
    out
}

/// The Luau reference page for these sandboxes.
pub fn luau_markdown(sandboxes: &[Sandbox]) -> String {
    let mut out = format!(
        "# Luau reference\n\n<!-- {GENERATED} -->\n\nWhat each Luau sandbox offers \
         beyond the standard library. The guides explain how to use it: \
         [scripting](../scripting.md), [generators](../generators.md), \
         [plugins](../plugins.md).\n\n"
    );
    for sandbox in sandboxes {
        out += &sandbox_markdown(sandbox);
    }
    out
}

/// A Luau definition file for a sandbox: its types and globals.
pub fn definitions(sandbox: &Sandbox) -> String {
    let mut out = format!(
        "-- {GENERATED}\n-- {}: {}\n\n",
        sandbox.title, sandbox.about
    );
    let mut types = luau_type::Types::default();
    for (name, schema) in &sandbox.schemas {
        types.add(name, schema);
    }
    let doc = |out: &mut String, text: &str, pad: &str| {
        for line in text.lines().filter(|l| !l.trim().is_empty()) {
            *out += &format!("{pad}--- {}\n", line.trim());
        }
    };
    for shape in &sandbox.shapes {
        doc(&mut out, shape.doc, "");
        out += &format!("export type {} = {}\n", shape.name, shape.ty);
    }
    for (name, (text, ty)) in &types.named {
        doc(&mut out, text, "");
        out += &format!("export type {name} = {ty}\n");
    }
    out.push('\n');
    for (holder, members) in groups(&sandbox.items) {
        if holder.is_empty() {
            for (name, item) in members {
                doc(&mut out, item.doc, "");
                out += &format!("declare {name}: {}\n", item.ty);
            }
            continue;
        }
        let mut body = String::from("{\n");
        for (name, item) in &members {
            doc(&mut body, item.doc, "\t");
            body += &format!("\t{name}: {},\n", item.ty);
        }
        body.push('}');
        if is_type(&holder) {
            out += &format!("export type {holder} = {body}\n");
        } else {
            out += &format!("declare {holder}: {body}\n");
        }
    }
    out
}

/// A table of an object schema's fields (or its type, if it has none).
pub fn fields_markdown(body: &Value) -> String {
    let mut out = String::new();
    let doc = luau_type::doc_of(body);
    if !doc.is_empty() {
        out += &format!("{}\n\n", doc.replace('\n', " "));
    }
    let Some(props) = body.get("properties").and_then(Value::as_object) else {
        out += &format!("`{}`\n\n", cell(&luau_type::inline(body)));
        return out;
    };
    let required: Vec<&str> = body
        .get("required")
        .and_then(Value::as_array)
        .map(|r| r.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    out += "| Field | Type | |\n| --- | --- | --- |\n";
    for (field, schema) in props {
        let mark = if required.contains(&field.as_str()) {
            ""
        } else {
            "?"
        };
        out += &format!(
            "| `{field}`{mark} | `{}` | {} |\n",
            cell(&luau_type::inline(schema)),
            cell(&luau_type::doc_of(schema))
        );
    }
    out.push('\n');
    out
}

/// A reference page for JSON a person writes, from its schema: one table
/// per object type.
pub fn schema_markdown(title: &str, intro: &str, root: &str, schema: &Value) -> String {
    let mut out = format!("# {title}\n\n<!-- {GENERATED} -->\n\n{intro}\n\n");
    let mut objects = vec![(root.to_owned(), schema.clone())];
    if let Some(defs) = schema.get("$defs").and_then(Value::as_object) {
        objects.extend(defs.iter().map(|(k, v)| (k.clone(), v.clone())));
    }
    for (name, body) in objects {
        out += &format!("## `{name}`\n\n{}", fields_markdown(&body));
    }
    out
}

/// Whether a generated file matches `text`; with `MAPPER_BLESS` set, writes
/// it instead. `path` is relative to the repository.
pub fn current(path: &str, text: &str) -> Result<(), String> {
    let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    if std::env::var_os("MAPPER_BLESS").is_some() {
        if let Some(dir) = full.parent() {
            std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        }
        return std::fs::write(&full, text).map_err(|e| e.to_string());
    }
    let old = std::fs::read_to_string(&full).unwrap_or_default();
    if old == text {
        Ok(())
    } else {
        Err(format!(
            "{path} is out of date: run `MAPPER_BLESS=1 cargo test reference` and commit it"
        ))
    }
}

/// The `plugin.json` reference.
pub fn plugin_markdown() -> String {
    let schema =
        serde_json::to_value(schemars::schema_for!(crate::plugin::Manifest)).unwrap_or_default();
    schema_markdown(
        "plugin.json reference",
        "Every field of a plugin's manifest. Types are written as Luau types: \
         `{T}` is a list, `T?` may be left out. See [the plugins guide](../plugins.md) \
         for how the parts fit.",
        "Manifest",
        &schema,
    )
}
