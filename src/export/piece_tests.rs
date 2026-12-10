//! A piece a generator builds once and places many times is stored once: one
//! glTF mesh, one glTF scene at its own origin, and an entity of the BSN per
//! placement that spawns that scene where the placement is.
use crate::{Command, Editor, Entity, EntityKind, Project};
use serde_json::{Value, json};

fn gltf(bytes: &[u8]) -> Value {
    let length = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    serde_json::from_slice(&bytes[20..20 + length]).unwrap()
}

/// Each `post_row` is `count` posts in a row, each a 64-triangle column
/// placed as the piece `post`.
const GENERATOR: &str = r##"
return function(ctx)
    local d = draw.new()
    for i = 0, 15 do
        local a, b = i / 16 * math.pi * 2, (i + 1) / 16 * math.pi * 2
        local p = function(t, y) return { math.cos(t) * 0.2, y, math.sin(t) * 0.2 } end
        for y = 0, 1 do
            d:quad("#606060", { p(a, y), p(b, y), p(b, y + 1), p(a, y + 1) },
                { math.cos((a + b) / 2), 0, math.sin((a + b) / 2) })
        end
    end
    d:piece("post")
    for _, e in ctx.entities("post_row") do
        for i = 1, e.kind.count do
            ctx.out.place({
                id = e.id .. "#post" .. i,
                piece = "post",
                transform = { translation = { i * 3, 0, 0 }, rotation = { 0, i * 0.3, 0 } },
            })
        end
    end
end
"##;

fn plugin() -> std::sync::Arc<crate::plugin::registry::Active> {
    let home = std::env::temp_dir().join(format!("mapper-piece-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&home).unwrap();
    let manifest = json!({
        "id": "posts", "name": "Posts", "version": "1",
        "generators": [{"kinds": ["post_row"], "script": "generate.luau",
            "kind_docs": {"post_row": {
                "about": "Posts in a row, for tests.",
                "schema": {"type": "object", "properties": {"count": {"type": "integer"}}}}}}]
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
fn a_piece_placed_three_hundred_times_is_stored_once() {
    crate::plugin::registry::with_active(plugin(), || {
        let mut editor = Editor::new(Project::new("p")).unwrap();
        let row = Entity::new(
            "row",
            "row",
            EntityKind::from_value(json!({"type": "post_row", "count": 300})).unwrap(),
        );
        editor.apply(vec![Command::Put { entity: row }]).unwrap();
        let (lowered, warnings) = crate::generate::lower(&editor.project);
        assert!(warnings.is_empty(), "{warnings:?}");
        assert_eq!(lowered.entities.len(), 300, "a post is one patch");
        let root = std::env::temp_dir().join(format!("mapper-piece-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(root.join("assets")).unwrap();
        crate::export::export_project(&editor.project, &root, &root.join("assets/p.bsn")).unwrap();
        let json = gltf(&std::fs::read(root.join("assets/p.mapper.glb")).unwrap());
        assert_eq!(json["meshes"].as_array().unwrap().len(), 1, "one mesh");
        assert_eq!(json["scenes"][0]["nodes"].as_array().unwrap().len(), 300);
        let scenes = json["scenes"].as_array().unwrap();
        assert_eq!(scenes.len(), 2, "the map, and the post at its origin");
        let bsn = std::fs::read_to_string(root.join("assets/p.bsn")).unwrap();
        let spawns = bsn
            .matches(
                "bevy_world_serialization::components::WorldAssetRoot(\"p.mapper.glb#Scene1\")",
            )
            .count();
        assert_eq!(spawns, 300, "{bsn}");
        assert!(!bsn.contains("GltfSource"));
        // The BSN reads back as Bevy's scene format.
        jackdaw_bsn::parse_bsn_text(&bsn).unwrap();
        std::fs::remove_dir_all(root).ok();
    });
}
