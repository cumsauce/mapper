use super::*;
use glb::read_texture;
#[test]
fn mcl1_curved_colliders_use_the_shared_world_geometry() -> Result<(), String> {
    use crate::{ColliderShape, Entity, EntityKind, Project, geometry::collider_geometry};

    let mut project = Project::new("Curved collision");
    let capsule = ColliderShape::Capsule {
        radius: 0.5,
        height: 1.8,
    };
    let mut entity = Entity::new(
        "body",
        "Body",
        EntityKind::Collider {
            shape: capsule.clone(),
        },
    );
    entity.transform.translation = [0., 1., 2.];
    entity.transform.scale = [1., 2., -1.];
    let geometry = collider_geometry(&entity, &capsule)?;
    project.entities.insert(entity.id.clone(), entity);
    let data = encode_collision(&project, &[], &Default::default(), false)?
        .ok_or("missing collision data")?;
    let mut expected = Vec::new();
    expected.extend_from_slice(b"MCL1");
    expected.extend_from_slice(&(geometry.vertices.len() as u32).to_le_bytes());
    expected.extend_from_slice(&(geometry.indices.len() as u32).to_le_bytes());
    for value in geometry.vertices.iter().flatten() {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    for value in geometry.indices {
        expected.extend_from_slice(&value.to_le_bytes());
    }
    assert_eq!(data, expected);
    Ok(())
}

#[test]
fn project_export_is_parseable_and_deterministic() {
    let tmp = std::env::temp_dir().join(format!("mapper-export-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("assets")).unwrap();
    std::fs::write(tmp.join("assets/crate.glb"), b"glTF").unwrap();
    let mut p = crate::Project::new("test");
    let a = crate::Entity::new(
        "a",
        "crate 1",
        crate::EntityKind::LinkedProp {
            asset: "assets/crate.glb".into(),
            source: None,
            body: Default::default(),
        },
    );
    let mut b = crate::Entity::new(
        "b",
        "spawn",
        crate::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    b.transform.rotation[1] = std::f32::consts::FRAC_PI_2;
    p.entities.insert(a.id.clone(), a);
    p.entities.insert(b.id.clone(), b);
    let light = crate::Entity::new(
        "c",
        "lamp",
        crate::EntityKind::Light {
            light_type: Default::default(),
            color: [1.0, 0.8, 0.5],
            intensity: 100.0,
            range: 8.0,
        },
    );
    p.entities.insert(light.id.clone(), light);
    for (id, light_type) in [
        ("d", crate::LightType::Spot),
        ("e", crate::LightType::Directional),
        ("f", crate::LightType::Rect),
    ] {
        let light = crate::Entity::new(
            id,
            id,
            crate::EntityKind::Light {
                light_type,
                color: [1.0; 3],
                intensity: 100.0,
                range: 8.0,
            },
        );
        p.entities.insert(light.id.clone(), light);
    }
    let path = tmp.join("map.bsn");
    export_project(&p, &tmp, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    jackdaw_bsn::parse_bsn_text(&text).unwrap_or_else(|e| panic!("{e:?}\n{text}"));
    for path in [
        "point_light::PointLight",
        "spot_light::SpotLight",
        "directional_light::DirectionalLight",
        "rect_light::RectLight",
    ] {
        assert!(text.contains(path), "{path}");
    }
    assert!(text.contains("illuminance: 100"));
    let json: Scene =
        serde_json::from_slice(&std::fs::read(tmp.join("map.map.json")).unwrap()).unwrap();
    assert_eq!(json.entities[0].gltf.as_deref(), Some("assets/crate.glb"));
    assert!(
        (json
            .entities
            .iter()
            .find(|e| e.name == "spawn")
            .unwrap()
            .yaw
            - 90.0)
            .abs()
            < 1e-4
    );
    export_project(&p, &tmp, &path).unwrap();
    assert_eq!(text, std::fs::read_to_string(&path).unwrap());
    std::fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn imported_definitions_export_typed_template_components() {
    let tmp = std::env::temp_dir().join(format!("mapper-definition-export-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let defs = crate::definitions::Definitions::from_json(r#"{ "version":1, "templates":[{"id":"patrol_guard","label":"Patrol guard","preview":"npc","components":["GuardSpawn"]}], "components":{"GuardSpawn":{"type":"my_game::GuardSpawn","fields":{"team":{"type":"string","label":"Team","default":"Mill guards"},"alert_radius":{"type":"f32","label":"Alert radius","default":8},"respawns":{"type":"bool","label":"Respawns","default":false}}}} }"#).unwrap();
    let mut project = crate::Project::new("map");
    let mut marker = crate::Entity::new(
        "guard",
        "guard",
        crate::EntityKind::Marker {
            category: "npc".into(),
        },
    );
    marker.components = defs.template_components("patrol_guard").unwrap();
    project.entities.insert(marker.id.clone(), marker);
    project.definitions = Some(defs);
    let path = tmp.join("map.bsn");
    export_project(&project, &tmp, &path).unwrap();
    let bsn = std::fs::read_to_string(&path).unwrap();
    jackdaw_bsn::parse_bsn_text(&bsn).unwrap();
    assert!(bsn.contains("my_game::GuardSpawn"));
    assert!(bsn.contains("alert_radius: 8.0"));
    assert!(bsn.contains("team: \"Mill guards\""));
    assert!(bsn.contains("respawns: false"));
    let map: Scene =
        serde_json::from_slice(&std::fs::read(tmp.join("map.map.json")).unwrap()).unwrap();
    assert_eq!(
        map.entities[0].components["GuardSpawn"]["team"],
        "Mill guards"
    );
    std::fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn rotated_brush_exports_deterministically_as_bsn_and_glb() {
    let tmp = std::env::temp_dir().join(format!("mapper-rotated-export-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let mut project = crate::Project::new("rotated");
    let mut e = crate::Entity::new(
        "box",
        "box",
        crate::EntityKind::Brush {
            operation: crate::BrushOperation::Add,
            size: [2., 2., 2.],
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    e.transform.translation = [4., 0., 0.];
    e.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
    project.entities.insert(e.id.clone(), e);
    let path = tmp.join("rotated.bsn");
    export_project(&project, &tmp, &path).unwrap();
    let bsn = std::fs::read_to_string(&path).unwrap();
    jackdaw_bsn::parse_bsn_text(&bsn).unwrap();
    let glb = std::fs::read(tmp.join("rotated.mapper.glb")).unwrap();
    let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&glb[20..20 + n]).unwrap();
    let max = json["accessors"][0]["max"][0].as_f64().unwrap();
    // Positions are kept to half a millimeter (export/compact.rs).
    assert!((max - (4. + 2f64.sqrt())).abs() < 5e-4);
    export_project(&project, &tmp, &path).unwrap();
    assert_eq!(glb, std::fs::read(tmp.join("rotated.mapper.glb")).unwrap());
    assert_eq!(bsn, std::fs::read_to_string(path).unwrap());
    std::fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn geometry_heights_and_collision_are_packaged() {
    let tmp = std::env::temp_dir().join(format!("mapper-package-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("maps")).unwrap();
    let mut p = crate::Project::new("world");
    let mut terrain = crate::Entity::new(
        "t",
        "terrain",
        crate::EntityKind::Terrain {
            width: 2,
            depth: 2,
            spacing: 2.,
            heights: vec![0., 1., 2., 3.],
            material: Some("#808080".into()),
            layers: Default::default(),
            holes: Vec::new(),
            tiles: Default::default(),
        },
    );
    terrain.transform.translation = [4., 5., 6.];
    p.entities.insert(terrain.id.clone(), terrain);
    let mut patch = crate::Entity::new(
        "p",
        "patch",
        crate::EntityKind::MeshPatch {
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            uvs: vec![],
            material: None,
            uvs_in_meters: Default::default(),
            detail: Default::default(),
        },
    );
    patch.transform.translation = [10., 0., 0.];
    p.entities.insert(patch.id.clone(), patch);
    let brush = crate::Entity::new(
        "b",
        "brush",
        crate::EntityKind::Brush {
            operation: crate::BrushOperation::Add,
            size: [2.; 3],
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    p.entities.insert(brush.id.clone(), brush);
    let mut collider = crate::Entity::new(
        "c",
        "wall",
        crate::EntityKind::Collider {
            shape: crate::ColliderShape::Box { size: [2., 2., 2.] },
        },
    );
    collider.transform.translation = [9., 0., 0.];
    p.entities.insert(collider.id.clone(), collider);
    let path = tmp.join("maps/world.bsn");
    export_project(&p, &tmp, &path).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    jackdaw_bsn::parse_bsn_text(&text).unwrap();
    let map: Scene =
        serde_json::from_slice(&std::fs::read(tmp.join("maps/world.map.json")).unwrap()).unwrap();
    assert_eq!(map.collision.as_deref(), Some("maps/world.collision"));
    assert_eq!(map.terrains.len(), 1);
    let height = std::fs::read(tmp.join(&map.terrains[0].heights)).unwrap();
    assert_eq!(&height[..4], b"MHT2");
    let height = mapper_terrain::heights::unpack(&height).unwrap();
    let readf = |offset| f32::from_le_bytes(height[offset..offset + 4].try_into().unwrap());
    assert_eq!(
        [readf(12), readf(16), readf(20), readf(24), readf(28)],
        [4., 6., 2., 5., 8.]
    );
    let collision = std::fs::read(tmp.join("maps/world.collision")).unwrap();
    assert_eq!(&collision[..4], b"MCL2");
    let (vertices, indices) = mapper_terrain::compact::collision(&collision).unwrap();
    // The brush's box, the patch's triangle and the authored collider.
    assert_eq!(indices.len(), 36 + 3 + 36);
    assert!(vertices.iter().any(|v| (v[0] - 8.).abs() < 5e-4));
    let glb = std::fs::read(tmp.join("maps/world.mapper.glb")).unwrap();
    assert_eq!(&glb[..4], b"glTF");
    let json_len = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
    let doc: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    assert_eq!(doc["meshes"][0]["primitives"].as_array().unwrap().len(), 3);
    assert!(
        doc["accessors"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["min"][0].as_f64().is_some_and(|x| (x - 10.).abs() < 5e-4))
    );
    assert!(
        doc["materials"]
            .as_array()
            .unwrap()
            .iter()
            .any(|m| m["name"] == "#808080")
    );
    let mesh = crate::Entity::new(
        "bad",
        "mesh collider",
        crate::EntityKind::Collider {
            shape: crate::ColliderShape::Mesh,
        },
    );
    p.entities.insert(mesh.id.clone(), mesh);
    assert!(
        export_project(&p, &tmp, &path)
            .unwrap_err()
            .contains("no geometry owner")
    );
    std::fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn image_material_is_embedded_in_exported_glb() {
    let root = std::env::temp_dir().join(format!("mapper-image-{}", std::process::id()));
    std::fs::create_dir_all(root.join("textures")).unwrap();
    let png: &[u8] = &[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 2,
        0, 0, 0, 144, 119, 83, 222, 0, 0, 0, 12, 73, 68, 65, 84, 120, 156, 99, 248, 223, 192, 0, 0,
        4, 1, 1, 128, 197, 42, 24, 93, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ];
    std::fs::write(root.join("textures/tile.png"), png).unwrap();
    let mut project = crate::Project::new("image");
    let patch = crate::Entity::new(
        "patch",
        "patch",
        crate::EntityKind::MeshPatch {
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
            material: Some("textures/tile.png".into()),
            uvs_in_meters: Default::default(),
            detail: Default::default(),
        },
    );
    project.entities.insert(patch.id.clone(), patch);
    export_project(&project, &root, &root.join("image.bsn")).unwrap();
    let bytes = std::fs::read(root.join("image.mapper.glb")).unwrap();
    let json_len = u32::from_le_bytes(bytes[12..16].try_into().unwrap()) as usize;
    let json: Value = serde_json::from_slice(&bytes[20..20 + json_len]).unwrap();
    assert_eq!(json["images"][0]["mimeType"], "image/png");
    assert_eq!(
        json["materials"][0]["pbrMetallicRoughness"]["baseColorTexture"]["index"],
        0
    );
    assert_eq!(json["textures"][0]["source"], 0);
    let view = json["images"][0]["bufferView"].as_u64().unwrap() as usize;
    let offset = json["bufferViews"][view]["byteOffset"].as_u64().unwrap() as usize;
    let size = json["bufferViews"][view]["byteLength"].as_u64().unwrap() as usize;
    let bin_start = 20 + json_len + 8;
    assert_eq!(&bytes[bin_start + offset..bin_start + offset + size], png);
    assert!(
        read_texture(&root, "../escape.png")
            .unwrap_err()
            .contains("project-relative")
    );
    assert!(read_texture(&root, "textures/missing.png").is_err());
    assert!(
        read_texture(&root, "textures/tile.gif")
            .unwrap_err()
            .contains("PNG or JPEG")
    );
    std::fs::remove_dir_all(root).unwrap();
}
#[test]
fn cross_project_packages_glb_and_rejects_conflicts() {
    let tmp = std::env::temp_dir().join(format!("mapper-cross-{}", std::process::id()));
    let source = tmp.join("author");
    let assets = tmp.join("game/assets");
    std::fs::create_dir_all(source.join("models")).unwrap();
    std::fs::create_dir_all(&assets).unwrap();
    let mesh = crate::geometry::EvaluatedMesh {
        entity_id: "a".into(),
        positions: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
        normals: vec![[0., 0., 1.]; 3],
        uvs: vec![[0., 0.]; 3],
        indices: vec![0, 1, 2],
        material: None,
        natural_tile: false,
        detail: crate::Detail::All,
    };
    let bytes = encode_glb(&crate::Project::new("t"), &[mesh], &[], &source, false)
        .unwrap()
        .0;
    std::fs::write(source.join("models/prop.glb"), &bytes).unwrap();
    let mut project = crate::Project::new("cross");
    let prop = crate::Entity::new(
        "a",
        "prop",
        crate::EntityKind::LinkedProp {
            asset: "models/prop.glb".into(),
            source: None,
            body: Default::default(),
        },
    );
    project.entities.insert(prop.id.clone(), prop);
    let output = assets.join("maps/nested/map.bsn");
    export_project(&project, &source, &output).unwrap();
    let map: Scene =
        serde_json::from_slice(&std::fs::read(assets.join("maps/nested/map.map.json")).unwrap())
            .unwrap();
    let link = map.entities[0].gltf.as_deref().unwrap();
    assert_eq!(link, "_mapper/linked/models/prop.glb");
    assert_eq!(std::fs::read(assets.join(link)).unwrap(), bytes);
    jackdaw_bsn::parse_bsn_text(&std::fs::read_to_string(&output).unwrap()).unwrap();
    std::fs::write(assets.join(link), b"other content").unwrap();
    assert!(
        export_project(&project, &source, &output)
            .unwrap_err()
            .contains("different data")
    );
    assert_eq!(std::fs::read(assets.join(link)).unwrap(), b"other content");
    let prop = project.entities.get_mut("a").unwrap();
    prop.kind = crate::EntityKind::LinkedProp {
        asset: "models/prop.gltf".into(),
        source: None,
        body: Default::default(),
    };
    std::fs::write(source.join("models/prop.gltf"), b"{}").unwrap();
    assert!(
        export_project(&project, &source, &output)
            .unwrap_err()
            .contains("self-contained .glb")
    );
    std::fs::remove_dir_all(tmp).unwrap();
}
#[test]
fn fails_for_missing_assets_and_unsupported_geometry() {
    let mut p = crate::Project::new("test");
    let a = crate::Entity::new(
        "a",
        "crate",
        crate::EntityKind::LinkedProp {
            asset: "missing.glb".into(),
            source: None,
            body: Default::default(),
        },
    );
    p.entities.insert(a.id.clone(), a);
    assert!(
        export_project(&p, Path::new("/tmp"), Path::new("/tmp/map.bsn"))
            .unwrap_err()
            .contains("missing asset")
    );
}

#[test]
fn a_linked_model_collides_where_it_stands() {
    let tmp = std::env::temp_dir().join(format!("mapper-linked-solid-{}", std::process::id()));
    std::fs::create_dir_all(tmp.join("maps")).unwrap();
    // One triangle a meter across, and a loose bolt far too small to collide.
    let corners: [f32; 18] = [
        0., 0., 0., 1., 0., 0., 0., 1., 0., //
        3., 0., 0., 3.05, 0., 0., 3., 0.05, 0.,
    ];
    let bytes: Vec<u8> = corners.iter().flat_map(|v| v.to_le_bytes()).collect();
    use base64::Engine;
    let data = base64::engine::general_purpose::STANDARD.encode(bytes);
    let gltf = serde_json::json!({
        "asset": {"version": "2.0"},
        "scene": 0,
        "scenes": [{"nodes": [0]}],
        "nodes": [{"mesh": 0}],
        "meshes": [{"primitives": [{"attributes": {"POSITION": 0}}]}],
        "buffers": [{"byteLength": 72, "uri": format!("data:application/octet-stream;base64,{data}")}],
        "bufferViews": [{"buffer": 0, "byteLength": 72}],
        "accessors": [{"bufferView": 0, "componentType": 5126, "count": 6, "type": "VEC3",
            "min": [0, 0, 0], "max": [3.05, 1, 0]}],
    });
    std::fs::write(tmp.join("post.gltf"), gltf.to_string()).unwrap();
    let mut p = crate::Project::new("world");
    let mut prop = crate::Entity::new(
        "post",
        "post",
        crate::EntityKind::LinkedProp {
            asset: "post.gltf".into(),
            source: None,
            body: Default::default(),
        },
    );
    prop.transform.translation = [10., 2., 0.];
    p.entities.insert(prop.id.clone(), prop);
    let mesh = super::collision::linked_solids(&p, &p, &tmp);
    assert_eq!(mesh.indices.len(), 3);
    let mut xs: Vec<f32> = mesh.positions.iter().map(|v| v[0]).collect();
    xs.sort_by(f32::total_cmp);
    assert_eq!(xs, [10., 10., 11.]);
    assert!(mesh.positions.iter().all(|v| v[1] >= 2.));
    // A loose prop is the game's to simulate.
    if let crate::EntityKind::LinkedProp { body, .. } =
        &mut p.entities.get_mut("post").unwrap().kind
    {
        *body = crate::Body::Dynamic;
    }
    let loose = super::collision::linked_solids(&p, &p, &tmp);
    assert!(loose.indices.is_empty());
    std::fs::remove_dir_all(tmp).unwrap();
}

#[test]
fn a_linked_model_with_its_own_colliders_collides_as_those() {
    let tmp = std::env::temp_dir().join(format!("mapper-linked-khr-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();
    let body = |geometry: serde_json::Value, at: f32| {
        serde_json::json!({"translation": [at, 1, 0],
            "extensions": {"KHR_physics_rigid_bodies": {"collider": {"geometry": geometry}}}})
    };
    let gltf = serde_json::json!({
        "asset": {"version": "2.0"},
        "extensionsUsed": ["KHR_implicit_shapes", "KHR_physics_rigid_bodies"],
        "extensions": {"KHR_implicit_shapes": {"shapes": [
            {"type": "box", "box": {"size": [2, 2, 2]}},
            {"type": "cylinder", "cylinder": {"height": 2, "radiusTop": 0.5, "radiusBottom": 0.5}},
        ]}},
        "scene": 0,
        "scenes": [{"nodes": [0, 1, 2]}],
        "nodes": [
            body(serde_json::json!({"shape": 0}), 0.),
            body(serde_json::json!({"shape": 1}), 5.),
            {"extensions": {"KHR_physics_rigid_bodies": {"trigger": {"geometry": {"shape": 0}}}}},
        ],
    });
    std::fs::write(tmp.join("post.gltf"), gltf.to_string()).unwrap();
    let model = crate::diagnostics::collision_model(&tmp, Path::new("post.gltf")).unwrap();
    assert!(model.from == crate::diagnostics::CollisionFrom::Authored);
    let span = |axis: usize| {
        let values = model.soup.positions.iter().map(|p| p[axis]);
        (
            values.clone().fold(f32::MAX, f32::min),
            values.fold(f32::MIN, f32::max),
        )
    };
    assert_eq!(span(0), (-1., 5.5));
    assert_eq!(span(1), (0., 2.));
    std::fs::remove_dir_all(tmp).unwrap();
}
