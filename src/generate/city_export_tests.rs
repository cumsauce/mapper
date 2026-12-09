//! What the city plugin's kinds export: levels of detail and collision.
use crate::{Command, Editor, Entity, EntityKind, Project};
use serde_json::{Value, json};

/// The JSON chunk of an exported glb.
fn gltf(bytes: &[u8]) -> Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + length]).unwrap()
}

#[test]
fn a_building_exports_a_near_and_a_far_level_and_lighter_collision() {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    let building = Entity::new(
        "tower",
        "tower",
        EntityKind::from_value(json!({"type": "building",
            "footprint": [[0, 0], [12, 0], [12, 6], [6, 6], [6, 12], [0, 12]],
            "facade": {"floors": 3}}))
        .unwrap(),
    );
    editor
        .apply(vec![Command::Put { entity: building }])
        .unwrap();
    let root = std::env::temp_dir().join(format!("mapper-city-lod-{}", std::process::id()));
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
