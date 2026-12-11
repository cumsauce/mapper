//! What Mapper offers to Luau and to plugin authors, declared once and
//! rendered for everyone who reads it: the reference pages in
//! `docs/reference/`, the `describe_op` topics and Luau definition files
//! (`types/*.d.luau`) for editors and type checkers.
//!
//! Each Luau function is declared beside the code that registers it, as a
//! [`Luau`] entry: a name, a Luau type and one line of doc. Shapes that Rust
//! already describes (entities, ops, `plugin.json`, UI element props) come
//! from their JSON schemas instead. Tests check that every registered
//! function is declared, that nothing declared is missing, and that the
//! rendered files are current.
pub mod luau_type;
pub mod reference;

#[cfg(test)]
mod tests;

/// One thing a Luau sandbox offers.
///
/// - `geo.area`: a field of a global table; `noise`: a global.
/// - `Ctx.get`: a field of a type (capitalized), such as what a generator's
///   function is given.
/// - `Draw:quad`: a method of a type.
///
/// `ty` is a Luau type: `(ring: Ring) -> number` for a function, or the
/// value's type.
#[derive(Clone, Copy, Debug)]
pub struct Luau {
    pub name: &'static str,
    pub ty: &'static str,
    pub doc: &'static str,
}

/// A declared Luau item.
pub const fn luau(name: &'static str, ty: &'static str, doc: &'static str) -> Luau {
    Luau { name, ty, doc }
}

/// A named Luau type written by hand (a table shape a function takes or
/// gives that no Rust schema describes).
#[derive(Clone, Copy, Debug)]
pub struct Shape {
    pub name: &'static str,
    pub ty: &'static str,
    pub doc: &'static str,
}

pub const fn shape(name: &'static str, ty: &'static str, doc: &'static str) -> Shape {
    Shape { name, ty, doc }
}

/// Where Luau runs, and what it finds there.
pub struct Sandbox {
    /// `script`, `generator`, `ui`.
    pub id: &'static str,
    pub title: &'static str,
    /// Where it runs and what it may do.
    pub about: &'static str,
    pub items: Vec<Luau>,
    pub shapes: Vec<Shape>,
    /// Types made from Rust schemas: name and schema.
    pub schemas: Vec<(String, serde_json::Value)>,
}

/// Shapes every sandbox shares.
pub const COMMON: &[Shape] = &[
    shape("Vec2", "{number}", "A plan point `[x, z]` in meters."),
    shape("Vec3", "{number}", "A point `[x, y, z]` in meters, Y up."),
    shape("Ring", "{Vec2}", "A closed outline of plan points."),
];

/// A Rust type's JSON schema, named for Luau.
pub fn schema<T: schemars::JsonSchema>(name: &str) -> (String, serde_json::Value) {
    let mut schema = serde_json::to_value(schemars::schema_for!(T)).unwrap_or_default();
    // A plugin's kinds are read by hand (`EntityKind::Custom`), so the derived
    // schema leaves them out: any `type` with its plugin's fields.
    if let Some(serde_json::Value::Array(kinds)) = schema.pointer_mut("/$defs/EntityKind/oneOf") {
        kinds.push(serde_json::json!({
            "description": "A kind a plugin defines: its `type` and the fields its kind docs give.",
            "type": "object",
            "properties": {"type": {"type": "string"}},
            "required": ["type"],
            "additionalProperties": true
        }));
    }
    (name.to_owned(), schema)
}

/// An entity as a script may write one: `Entity` with `id` and `kind`
/// required, and any transform fields.
fn new_entity() -> (String, serde_json::Value) {
    let (_, mut schema) = schema::<crate::Entity>("NewEntity");
    schema["description"] =
        "An entity to write: `name`, `revision` and transform fields may be left out.".into();
    schema["required"] = serde_json::json!(["id", "kind"]);
    let mut transform = schema["$defs"]["Transform"].clone();
    if let Some(t) = transform.as_object_mut() {
        t.remove("required");
        t.insert(
            "description".into(),
            "Transform fields; those left out keep their value.".into(),
        );
    }
    schema["$defs"]["NewTransform"] = transform;
    schema["properties"]["transform"] = serde_json::json!({"$ref": "#/$defs/NewTransform"});
    ("NewEntity".into(), schema)
}

/// Scripts, plugin tools, ops and reports.
pub fn script() -> Sandbox {
    let mut items = crate::script::LUAU.to_vec();
    items.extend_from_slice(crate::script::SENSES);
    items.extend_from_slice(crate::geom::GEO);
    items.extend_from_slice(crate::geom::skeleton::LUAU);
    items.extend_from_slice(crate::geom::flood_trace::LUAU);
    items.extend_from_slice(crate::geom::streets::LUAU);
    items.extend_from_slice(crate::plugin::assets::LUAU);
    items.extend_from_slice(crate::geom::rings::LUAU);
    items.extend_from_slice(crate::geom::curve::LUAU);
    items.extend_from_slice(crate::geom::grid::LUAU);
    items.extend_from_slice(crate::geom::terrain::LUAU);
    items.extend_from_slice(crate::geom::contour::LUAU);
    items.extend_from_slice(crate::script::json::LUAU);
    let mut shapes = COMMON.to_vec();
    shapes.extend_from_slice(crate::geom::SHAPES);
    shapes.extend_from_slice(crate::geom::skeleton::SHAPES);
    shapes.extend_from_slice(crate::geom::flood_trace::SHAPES);
    shapes.extend_from_slice(crate::geom::streets::SHAPES);
    shapes.extend_from_slice(crate::plugin::assets::SHAPES);
    shapes.extend_from_slice(crate::geom::curve::SHAPES);
    shapes.extend_from_slice(crate::geom::grid::SHAPES);
    shapes.extend_from_slice(crate::geom::terrain::SHAPES);
    shapes.extend_from_slice(crate::geom::terrain::GRID);
    shapes.extend_from_slice(crate::script::SHAPES);
    Sandbox {
        id: "script",
        title: "Scripts, tools, ops and reports",
        about: "A `script` shaping op, a plugin tool, a plugin op or a plugin report. \
                It may change the map through `map` (a report's changes are thrown \
                away). No files, network or processes; `require` reaches only a \
                plugin's `lib` folder. A run stops after 20 seconds or 256 MB.",
        items,
        shapes,
        schemas: vec![
            schema::<crate::Entity>("Entity"),
            new_entity(),
            schema::<crate::shaping::ShapeOp>("ShapeOp"),
            schema::<crate::Transform>("Transform"),
            schema::<crate::World>("World"),
        ],
    }
}

/// Generators: the scripts that build a plugin's entity kinds.
pub fn generator() -> Sandbox {
    let mut items = crate::generate::api::LUAU.to_vec();
    items.extend_from_slice(crate::geom::GEO);
    items.extend_from_slice(crate::script::json::LUAU);
    items.extend_from_slice(crate::geom::skeleton::LUAU);
    items.extend_from_slice(crate::geom::flood_trace::LUAU);
    items.extend_from_slice(crate::geom::streets::LUAU);
    items.extend_from_slice(crate::plugin::assets::LUAU);
    items.extend_from_slice(crate::geom::rings::LUAU);
    items.extend_from_slice(crate::geom::curve::LUAU);
    items.extend_from_slice(crate::geom::grid::LUAU);
    items.extend_from_slice(crate::geom::stone::LUAU);
    let mut shapes = COMMON.to_vec();
    shapes.extend_from_slice(crate::geom::SHAPES);
    shapes.extend_from_slice(crate::geom::skeleton::SHAPES);
    shapes.extend_from_slice(crate::geom::flood_trace::SHAPES);
    shapes.extend_from_slice(crate::geom::streets::SHAPES);
    shapes.extend_from_slice(crate::plugin::assets::SHAPES);
    shapes.extend_from_slice(crate::geom::curve::SHAPES);
    shapes.extend_from_slice(crate::geom::grid::SHAPES);
    shapes.extend_from_slice(crate::geom::stone::SHAPES);
    shapes.extend_from_slice(crate::generate::api::SHAPES);
    shapes.extend_from_slice(crate::geom::terrain::GRID);
    Sandbox {
        id: "generator",
        title: "Generators",
        about: "A plugin generator's entry returns `function(ctx)`, run when the map \
                lowers its plugin kinds. It reads the map through `ctx` and adds what \
                it makes through `ctx.out` and `draw`; it cannot change the map. \
                Globals are read-only; `require` reaches only the plugin's `lib`.",
        items,
        shapes,
        schemas: vec![
            schema::<crate::Entity>("Entity"),
            new_entity(),
            schema::<crate::Transform>("Transform"),
        ],
    }
}

/// The Luau sandboxes the core defines (the editor adds `ui`).
pub fn sandboxes() -> Vec<Sandbox> {
    vec![script(), generator()]
}
