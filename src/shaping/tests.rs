use super::*;
use crate::{BrushOperation, Editor};

fn run(editor: &mut Editor, ops: serde_json::Value) {
    let ops: Vec<ShapeOp> = serde_json::from_value(ops).unwrap();
    let commands = apply(&editor.project, &ops).unwrap();
    editor.apply(commands).unwrap();
}

#[test]
fn terrain_is_created_and_sculpted() {
    let mut editor = Editor::new(Project::new("t")).unwrap();
    run(
        &mut editor,
        serde_json::json!([
            {"op": "terrain_create", "id": "hill", "center": [0, 0, 0], "size": [8, 8], "spacing": 1},
            {"op": "terrain_sculpt", "id": "hill", "mode": "raise", "at": [0, 0], "radius": 3, "amount": 2},
        ]),
    );
    let EntityKind::Terrain { heights, .. } = &editor.project.entities["hill"].kind else {
        panic!()
    };
    assert_eq!(heights[4 * 9 + 4], 2.);
    assert_eq!(heights[0], 0.);
    assert!(evaluate(&editor.project).is_ok());
}

#[test]
fn a_brush_becomes_a_mesh_that_extrudes_closed() {
    let mut editor = Editor::new(Project::new("m")).unwrap();
    let brush = Entity::new(
        "b",
        "b",
        EntityKind::Brush {
            operation: BrushOperation::Add,
            size: [2.; 3],
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    editor.apply(vec![Command::Put { entity: brush }]).unwrap();
    run(
        &mut editor,
        serde_json::json!([{"op": "brush_to_mesh", "id": "b"}]),
    );
    let top: Vec<usize> = {
        let mesh = &evaluate(&editor.project).unwrap().meshes[0];
        (0..mesh.indices.len() / 3)
            .filter(|t| mesh.normals[t * 3][1] > 0.9)
            .collect()
    };
    assert_eq!(top.len(), 2);
    run(
        &mut editor,
        serde_json::json!([
            {"op": "mesh_extrude", "id": "b", "triangles": top, "distance": 1},
            {"op": "mesh_uv_project", "id": "b"},
            {"op": "group", "ids": ["b"], "group": "tower"},
            {"op": "rename_group", "from": "tower", "to": "keep"},
        ]),
    );
    let scene = evaluate(&editor.project).unwrap();
    let volume: f32 = scene.meshes[0]
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]];
            (a[0] * (b[1] * c[2] - b[2] * c[1])
                + a[1] * (b[2] * c[0] - b[0] * c[2])
                + a[2] * (b[0] * c[1] - b[1] * c[0]))
                / 6.
        })
        .sum();
    assert!((volume - 12.).abs() < 1e-3, "{volume}");
    assert_eq!(editor.project.entities["b"].group.as_deref(), Some("keep"));
}

#[test]
fn drop_rests_a_brush_on_the_ground() {
    let project = Project::new("d");
    let ops = |value: serde_json::Value| -> Vec<ShapeOp> { serde_json::from_value(value).unwrap() };
    let mut editor = Editor::new(project).unwrap();
    let commands = apply(
        &editor.project,
        &ops(serde_json::json!([
            {"op": "terrain_create", "id": "g", "center": [0, 2, 0], "size": [8, 8], "spacing": 1}
        ])),
    )
    .unwrap();
    editor.apply(commands).unwrap();
    let mut crate_ = Entity::new(
        "c",
        "c",
        EntityKind::Brush {
            operation: crate::BrushOperation::Add,
            size: [1., 1., 1.],
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    crate_.transform.translation = [1., 9., 1.];
    editor.apply(vec![Command::Put { entity: crate_ }]).unwrap();
    let commands = apply(
        &editor.project,
        &ops(serde_json::json!([{"op": "drop", "ids": ["c"]}])),
    )
    .unwrap();
    editor.apply(commands).unwrap();
    let y = editor.project.entities["c"].transform.translation[1];
    assert!((y - 2.5).abs() < 1e-4, "{y}");
}

#[test]
fn paint_copy_mirror_and_scatter() {
    let mut editor = Editor::new(Project::new("b")).unwrap();
    run(
        &mut editor,
        serde_json::json!([
            {"op": "terrain_create", "id": "g", "center": [0, 1, 0], "size": [8, 8], "spacing": 1, "material": "#00ff00"},
            {"op": "terrain_paint", "id": "g", "material": "#ff0000", "at": [-4, -4], "radius": 3, "strength": 1},
            {"op": "terrain_create", "id": "post", "center": [0, 0, 0], "size": [1, 1], "spacing": 1},
            {"op": "array", "ids": ["post"], "count": 2, "offset": [2, 0, 0]},
            {"op": "mirror", "ids": ["post-2"], "axis": "x", "at": 0},
            {"op": "scatter", "id": "post", "count": 3, "min": [-2, -2], "max": [2, 2], "on": "g"},
        ]),
    );
    let project = &editor.project;
    assert_eq!(project.entities.len(), 8);
    let scene = evaluate(project).unwrap();
    let ground = scene.meshes.iter().find(|m| m.entity_id == "g").unwrap();
    let root = std::env::temp_dir();
    let surface = crate::material::surface(project, ground, &root)
        .unwrap()
        .unwrap();
    // Painted red in one corner, still green in the other.
    let corner = surface.sample([0.01, 0.01]).color;
    assert!(corner[0] > 0.7 && corner[1] < 0.1, "{corner:?}");
    assert_eq!(surface.sample([7.9, 7.9]).color, [0., 1., 0.]);
    // Scattered posts stand on the ground at height 1.
    let heights: Vec<f32> = project
        .entities
        .values()
        .map(|e| e.transform.translation[1])
        .filter(|y| *y == 1.)
        .collect();
    assert_eq!(heights.len(), 4);
}

#[test]
fn delete_takes_ids_groups_kinds_and_their_cuts() {
    let mut editor = Editor::new(Project::new("d")).unwrap();
    let brush = |id: &str, op: BrushOperation, group: Option<&str>, targets: Vec<String>| {
        let mut e = Entity::new(
            id,
            id,
            EntityKind::Brush {
                operation: op,
                size: [1.; 3],
                material: None,
                targets,
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        e.group = group.map(str::to_owned);
        Command::Put { entity: e }
    };
    editor
        .apply(vec![
            brush("a", BrushOperation::Add, Some("town"), vec![]),
            brush("b", BrushOperation::Add, Some("town"), vec![]),
            brush("c", BrushOperation::Add, None, vec![]),
            brush("cut", BrushOperation::Subtract, None, vec!["a".into()]),
        ])
        .unwrap();
    run(
        &mut editor,
        serde_json::json!([{"op": "delete", "group": "town"}]),
    );
    let left: Vec<&String> = editor.project.entities.keys().collect();
    assert_eq!(left, ["c"]);
    let ops: Vec<ShapeOp> =
        serde_json::from_value(serde_json::json!([{"op": "delete", "group": "nobody"}])).unwrap();
    assert!(apply(&editor.project, &ops).is_err());
}
