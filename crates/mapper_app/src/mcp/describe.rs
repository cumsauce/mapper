//! describe_op text: core commands, entity kinds and plugin ops.

use super::*;

/// The schema of one plugin op: its declared arguments plus its `op` name.
pub(super) fn plugin_op_schema(op: &mapper::plugin::PluginOp) -> Value {
    let mut schema = match &op.decl.params_schema {
        Value::Object(map) => map.clone(),
        _ => serde_json::Map::new(),
    };
    schema.insert("type".into(), json!("object"));
    if !op.decl.about.is_empty() {
        schema.insert("description".into(), json!(op.decl.about));
    }
    let properties = schema.entry("properties").or_insert_with(|| json!({}));
    if let Some(properties) = properties.as_object_mut() {
        properties.insert("op".into(), json!({"type": "string", "const": op.decl.id}));
    }
    let required = schema.entry("required").or_insert_with(|| json!([]));
    if let Some(required) = required.as_array_mut() {
        required.insert(0, json!("op"));
    }
    Value::Object(schema)
}

/// `shape_map.ops`: the core ops, the preinstalled plugins' ops, and any
/// other plugin's op. The tool list is built once, when the server starts, so
/// the ops of installed plugins (which depend on the project) are described
/// by `describe_op` instead; the server checks every op when it runs.
pub(super) fn op_list_schema(generator: &mut schemars::SchemaGenerator) -> schemars::Schema {
    let core = generator.subschema_for::<mapper::shaping::ShapeOp>();
    let mut any = vec![serde_json::to_value(core).unwrap_or_default()];
    any.extend(
        mapper::plugin::registry::every_preinstalled()
            .ops()
            .map(plugin_op_schema),
    );
    any.push(json!({
        "type": "object",
        "description": "An op of an installed plugin the project uses; describe_op gives its arguments.",
        "properties": {"op": {"type": "string"}},
        "required": ["op"],
    }));
    let schema = json!({"type": "array", "items": {"anyOf": any}});
    schema.try_into().unwrap_or_default()
}

/// What describe_op says about a plugin op.
pub(super) fn describe_plugin_op(op: &mapper::plugin::PluginOp) -> Value {
    json!({
        "kind": op.decl.id,
        "plugin": op.plugin,
        "description": op.decl.about,
        "op_schema": plugin_op_schema(op),
        "usage": "Run it in shape_map.ops as {\"op\": name, ...arguments}.",
    })
}

/// What describe_op says about an entity kind a plugin in use defines,
/// from its declaration.
pub(super) fn describe_plugin_kind(
    kind: &str,
    plugin: &str,
    op: Option<&mapper::plugin::PluginOp>,
) -> Value {
    let doc = mapper::generate::kind_doc(kind).unwrap_or_default();
    let mut data = doc.example.as_object().cloned().unwrap_or_default();
    mapper::generate::normalize(kind, &mut data);
    let example = Command::Put {
        entity: mapper::Entity::new(
            "object-1",
            "Example",
            mapper::EntityKind::Custom {
                kind: kind.to_owned(),
                data,
            },
        ),
    };
    json!({
        "kind": kind,
        "plugin": plugin,
        "description": doc.about,
        "example": example,
        "shape_op": op.map(describe_plugin_op),
        "command_schema": schemars::schema_for!(Command),
        "entity_kind_schema": doc.schema,
        "solid": doc.solid,
        "notes": [
            "Put creates or replaces the authored fields of one entity by stable ID; the entity's kind holds `type` and the fields of entity_kind_schema. Fields left out take their defaults.",
            "For an existing entity, start from inspect_map and preserve fields you do not intend to edit.",
            "Submit command objects in edit_map.commands, using the current doc and base_heads from inspect_map.",
        ],
    })
}

/// Reference pages generated from the source (`src/api`), by topic.
const TOPICS: &[(&str, &str)] = &[
    ("luau", include_str!("../../../../docs/reference/luau.md")),
    ("ui", include_str!("../../../../docs/reference/ui.md")),
    (
        "plugin.json",
        include_str!("../../../../docs/reference/plugin-json.md"),
    ),
];

fn topic_names() -> String {
    TOPICS
        .iter()
        .map(|(name, _)| format!("topic:{name}"))
        .collect::<Vec<_>>()
        .join(", ")
}

pub(super) fn describe_operation(kind: Option<&str>) -> Result<Value, String> {
    use mapper::{BrushOperation, ColliderShape, Entity, EntityKind};

    let core_kinds = [
        "brush",
        "mesh_patch",
        "terrain",
        "linked_prop",
        "light",
        "collider",
        "marker",
        "instance",
    ];
    let active = mapper::plugin::registry::active();
    let plugin_kinds = active.kinds();
    let entity_kinds: Vec<&str> = core_kinds
        .iter()
        .copied()
        .chain(plugin_kinds.iter().map(|(kind, _)| kind.as_str()))
        .collect();
    let plugin_ops: Vec<_> = active.ops().cloned().collect();
    if let Some(topic) = kind.and_then(|k| k.strip_prefix("topic:")) {
        let (_, text) = TOPICS
            .iter()
            .find(|(name, _)| *name == topic)
            .ok_or_else(|| format!("no topic `{topic}`; the topics are {}", topic_names()))?;
        return Ok(json!({ "topic": topic, "text": text }));
    }
    let Some(kind) = kind else {
        let ops: Vec<&str> = plugin_ops.iter().map(|o| o.decl.id.as_str()).collect();
        return Ok(json!({
            "commands": ["put", "delete"],
            "partial_updates": "{\"command\":\"patch\",\"id\":\"...\",\"set\":{...}} changes only those fields.",
            "entity_kinds": entity_kinds,
            "shape_ops": mapper::shaping::core_ops(),
            "plugin_ops": ops,
            "topics": TOPICS.iter().map(|(name, _)| format!("topic:{name}")).collect::<Vec<_>>(),
            "usage": "Call describe_op with a command, entity kind or plugin op for a complete example and schema, or with a topic for a reference page (`topic:luau` is every Luau function scripts and generators can call). Pass returned command objects in edit_map.commands, and ops in shape_map.ops.",
        }));
    };
    let plugin_op = plugin_ops.iter().find(|o| o.decl.id == kind);
    if let (Some(op), false) = (plugin_op, entity_kinds.contains(&kind)) {
        return Ok(describe_plugin_op(op));
    }
    if kind == "delete" {
        let example = Command::Delete {
            id: "object-1".into(),
        };
        return Ok(json!({
            "kind": kind,
            "description": "Delete an entity by its stable ID in an atomic edit_map batch.",
            "example": example,
            "command_schema": schemars::schema_for!(Command),
        }));
    }
    if let Some((_, plugin)) = plugin_kinds.iter().find(|(k, _)| k == kind) {
        return Ok(describe_plugin_kind(kind, plugin, plugin_op));
    }
    let (entity_kind, description) = match kind {
        "put" => (
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2., 1., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
            "Create or update an entity by its stable ID. This example creates a brush; choose an entity kind to see its fields.",
        ),
        "brush" => (
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2., 1., 2.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
            "Create or update a brush with positive finite dimensions in meters. Rotation is in radians. A subtract brush cuts every additive brush it overlaps unless targets lists the additive brush IDs to cut. material is \"#RRGGBB\", a project-relative image, or \"mat:NAME\" for a tiling material saved in Modeler's library. mapping {tile, offset, rotation} places it (meters, meters, degrees); faces overrides material and mapping per face: top, bottom, front, back, left, right. shape fills size: {type: box} (default), wedge, cylinder {sides}, cone {sides}, sphere {segments} or stairs {steps}; wedges and stairs rise toward -Z. Any shape cuts any other at any angle.",
        ),
        "mesh_patch" => (
            EntityKind::MeshPatch {
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]],
                indices: vec![0, 2, 1],
                uvs: vec![],
                material: None,
                uvs_in_meters: Default::default(),
                detail: Default::default(),
            },
            "Create or update a triangle mesh patch. Indices refer to the vertex array.",
        ),
        "terrain" => (
            EntityKind::Terrain {
                width: 2,
                depth: 2,
                spacing: 1.,
                heights: vec![0., 0., 0., 0.],
                material: None,
                layers: Default::default(),
                holes: Vec::new(),
                tiles: Default::default(),
            },
            "Create or update a height field with at least 2 by 2 samples, positive finite spacing, and width times depth finite heights. BSN export requires no rotation and equal positive X/Z scale.",
        ),
        "linked_prop" => (
            EntityKind::LinkedProp {
                asset: PathBuf::from("assets/crate.glb"),
                source: None,
                body: Default::default(),
            },
            "Reference a glTF or GLB asset by its project-relative path.",
        ),
        "light" => (
            EntityKind::Light {
                light_type: Default::default(),
                color: [1., 0.9, 0.8],
                intensity: 800.,
                range: 8.,
            },
            "Create or update a light. light_type is point (default), spot, directional or rect; all but point shine along local -Z. intensity is lumens, or lux for directional, which ignores range.",
        ),
        "collider" => (
            EntityKind::Collider {
                shape: ColliderShape::Box { size: [1., 2., 1.] },
            },
            "Create or update an explicit collider. Box, sphere, and capsule geometry require positive finite dimensions. A mesh collider without an owning mesh cannot be evaluated or exported.",
        ),
        "marker" => (
            EntityKind::Marker {
                category: "spawn".into(),
            },
            "Create or update a marker. Its category identifies its purpose.",
        ),
        "instance" => (
            EntityKind::Instance {
                prefab: "lamp".into(),
                pivot: Some([0.; 3]),
            },
            "A live copy of every entity in the group named by prefab, moved, turned and evenly scaled by this transform about pivot. Build the master once, group it, then use shape_map prefab_place; editing the master changes every copy. Cuts in a prefab stay inside it. Terrain and plugin-generated kinds (such as roads and buildings) inside a prefab are skipped.",
        ),
        _ => {
            return Err(format!(
                "Unknown operation or entity kind `{kind}`. Call describe_op without a kind to list available names."
            ));
        }
    };
    let example = Command::Put {
        entity: Entity::new("object-1", "Example", entity_kind),
    };
    Ok(json!({
        "kind": kind,
        "description": description,
        "example": example,
        "shape_op": plugin_op.map(describe_plugin_op),
        "command_schema": schemars::schema_for!(Command),
        "entity_kind_schema": schemars::schema_for!(EntityKind),
        "notes": [
            "Put creates or replaces the authored fields of one entity by stable ID.",
            "For an existing entity, start from inspect_map and preserve fields you do not intend to edit.",
            "Submit command objects in edit_map.commands, using the current doc and base_heads from inspect_map.",
        ],
    }))
}
