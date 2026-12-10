//! What a plugin kind that declares `far` and `solid` exports: a near and a
//! far level of detail, and collision lighter than what is drawn. The kind
//! comes from a tiny test generator, so nothing here depends on a shipped
//! plugin.
use crate::{Command, Editor, Entity, EntityKind, Project};
use serde_json::{Value, json};

/// The JSON chunk of an exported glb.
fn gltf(bytes: &[u8]) -> Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + length]).unwrap()
}

/// Draws each `lod_probe` for close up (`near`) as a box whose faces are
/// dimpled a centimeter, finer than collision keeps but coarser than the
/// near level's cleanup, and for the distance (`far`) as a plain box.
const GENERATOR: &str = r##"
local function box(d, half, cuts, dimple)
    local function face(origin, u, v, toward)
        for i = 0, cuts - 1 do
            for j = 0, cuts - 1 do
                local function at(a, b)
                    local s, t = a / cuts * 2 - 1, b / cuts * 2 - 1
                    local out = 0
                    if a > 0 and a < cuts and b > 0 and b < cuts and (a + b) % 2 == 1 then
                        out = dimple
                    end
                    return {
                        origin[1] + (u[1] * s + v[1] * t) * half + toward[1] * out,
                        origin[2] + (u[2] * s + v[2] * t) * half + toward[2] * out,
                        origin[3] + (u[3] * s + v[3] * t) * half + toward[3] * out,
                    }
                end
                d:quad("#808080", { at(i, j), at(i + 1, j), at(i + 1, j + 1), at(i, j + 1) }, toward)
            end
        end
    end
    local h = half
    face({ h, h, 0 }, { 0, 1, 0 }, { 0, 0, 1 }, { 1, 0, 0 })
    face({ -h, h, 0 }, { 0, 1, 0 }, { 0, 0, 1 }, { -1, 0, 0 })
    face({ 0, 2 * h, 0 }, { 1, 0, 0 }, { 0, 0, 1 }, { 0, 1, 0 })
    face({ 0, 0, 0 }, { 1, 0, 0 }, { 0, 0, 1 }, { 0, -1, 0 })
    face({ 0, h, h }, { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, 1 })
    face({ 0, h, -h }, { 1, 0, 0 }, { 0, 1, 0 }, { 0, 0, -1 })
end

return function(ctx)
    for _, e in ctx.entities("lod_probe") do
        local half = e.kind.size / 2
        local near = draw.new()
        box(near, half, 16, 0.01)
        near:emit(e.id, nil, nil, "near")
        local far = draw.new()
        box(far, half, 1, 0)
        far:emit(e.id, nil, nil, "far")
    end
end
"##;

/// A throwaway plugin whose one kind draws a box near and far.
fn plugin() -> std::sync::Arc<crate::plugin::registry::Active> {
    let home = std::env::temp_dir().join(format!("mapper-lod-probe-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&home).unwrap();
    let manifest = json!({
        "id": "lod_probe", "name": "LOD probe", "version": "1",
        "generators": [{"kinds": ["lod_probe"], "script": "generate.luau",
            "kind_docs": {"lod_probe": {
                "about": "A box drawn near and far, for tests.",
                "schema": {"type": "object", "properties": {"size": {"type": "number"}}},
                "solid": true,
                "far": {"from_m": 200, "error_m": 0.5, "smallest_m": 2}}}}]
    });
    std::fs::write(home.join("plugin.json"), manifest.to_string()).unwrap();
    std::fs::write(home.join("generate.luau"), GENERATOR).unwrap();
    let plugin = crate::plugin::registry::Plugin::read(&home).unwrap();
    std::fs::remove_dir_all(&home).ok();
    std::sync::Arc::new(crate::plugin::registry::Active::new(vec![
        std::sync::Arc::new(plugin),
    ]))
}

#[test]
fn a_plugin_kind_exports_a_near_and_a_far_level_and_lighter_collision() {
    crate::plugin::registry::with_active(plugin(), check_export);
}

fn check_export() {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    let probe = Entity::new(
        "probe",
        "probe",
        EntityKind::from_value(json!({"type": "lod_probe", "size": 8})).unwrap(),
    );
    editor.apply(vec![Command::Put { entity: probe }]).unwrap();
    let root = std::env::temp_dir().join(format!("mapper-plugin-lod-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(root.join("assets")).unwrap();
    crate::export::export_project(&editor.project, &root, &root.join("assets/b.bsn")).unwrap();
    let glb = std::fs::read(root.join("assets/b.mapper.glb")).unwrap();
    let json = gltf(&glb);
    let nodes = json["nodes"].as_array().unwrap();
    let level = |name: &str| {
        nodes
            .iter()
            .find(|n| n["extras"]["mapper_lod"]["level"] == name)
            .unwrap_or_else(|| panic!("no {name} node in {nodes:?}"))
    };
    let (near, far) = (level("near"), level("far"));
    assert_eq!(near["extras"]["mapper_lod"]["until_m"], 200.);
    assert_eq!(far["extras"]["mapper_lod"]["from_m"], 200.);
    // Both levels sit at the same place, so a game measures one distance.
    assert_eq!(near["translation"], far["translation"]);
    let triangles = |node: &Value| -> u64 {
        json["meshes"][node["mesh"].as_u64().unwrap() as usize]["primitives"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                json["accessors"][p["indices"].as_u64().unwrap() as usize]["count"]
                    .as_u64()
                    .unwrap()
                    / 3
            })
            .sum()
    };
    assert!(
        triangles(far) * 2 < triangles(near),
        "far {} near {}",
        triangles(far),
        triangles(near)
    );
    // The collision is simplified, and holds fewer corners than the drawing.
    let collision = std::fs::read(root.join("assets/b.collision")).unwrap();
    let corners = u32::from_le_bytes(collision[4..8].try_into().unwrap()) as usize;
    assert!(corners > 0, "no collision");
    let drawn: usize = crate::geometry::evaluate(&editor.project)
        .unwrap()
        .meshes
        .iter()
        .map(|m| m.positions.len())
        .sum();
    assert!(
        corners * 3 < drawn,
        "collision {corners} corners, drawn {drawn}"
    );
    std::fs::remove_dir_all(root).ok();
}
