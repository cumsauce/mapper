use crate::BrushOperation;
#[test]
fn untransformed_undoes_transformed() {
    let t = crate::Transform {
        translation: [3., -1., 7.],
        rotation: [0.4, -1.1, 2.3],
        scale: [2., 0.5, 1.5],
    };
    let p = [0.3, 1.7, -2.2];
    let back = super::untransformed(super::transformed(p, &t), &t);
    for k in 0..3 {
        assert!((back[k] - p[k]).abs() < 1e-4, "{back:?} vs {p:?}");
    }
}
fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
#[test]
fn a_kept_terrain_mesh_is_the_one_built_and_follows_edits() {
    let terrain = |lift: f32| {
        let mut project = crate::Project::new("t");
        let mut entity = super::Entity::new(
            "land",
            "land",
            super::EntityKind::Terrain {
                width: 9,
                depth: 9,
                spacing: 2.,
                heights: (0..81).map(|i| (i % 7) as f32 * 0.3 + lift).collect(),
                material: None,
                layers: vec![],
                holes: vec![],
                tiles: Default::default(),
            },
        );
        entity.transform.rotation = [0., 0.3, 0.];
        project.entities.insert(entity.id.clone(), entity);
        project
    };
    let first = super::evaluate(&terrain(0.)).unwrap();
    assert_eq!(first.meshes[0].indices.len(), 8 * 8 * 6);
    // Asked again, the kept mesh is what building it gave.
    assert_eq!(super::evaluate(&terrain(0.)).unwrap(), first);
    // Other heights, or the same heights elsewhere, are other meshes.
    let lifted = super::evaluate(&terrain(1.)).unwrap();
    assert_ne!(lifted.meshes[0].positions, first.meshes[0].positions);
    let mut moved = terrain(0.);
    moved
        .entities
        .get_mut("land")
        .unwrap()
        .transform
        .translation = [5., 0., 0.];
    let moved = super::evaluate(&moved).unwrap();
    assert_eq!(
        moved.meshes[0].positions[0][0],
        first.meshes[0].positions[0][0] + 5.
    );
    assert_eq!(super::evaluate(&terrain(0.)).unwrap(), first);
}
#[test]
fn a_meshs_hash_is_of_what_it_draws_not_whose_it_is() {
    let hash = |mesh: &super::EvaluatedMesh| {
        let mut h = std::collections::hash_map::DefaultHasher::new();
        mesh.hash_drawn(&mut h);
        std::hash::Hasher::finish(&h)
    };
    let mesh = super::EvaluatedMesh {
        entity_id: "a".into(),
        // More floats than one block of the hash takes.
        positions: (0..2000).map(|i| [i as f32, 0.5, -1.]).collect(),
        normals: vec![[0., 1., 0.]; 2000],
        uvs: vec![[0.25, 0.75]; 2000],
        indices: (0..2000).collect(),
        material: Some("#808080".into()),
        natural_tile: true,
        detail: crate::Detail::All,
    };
    let mut other = mesh.clone();
    other.entity_id = "b".into();
    assert_eq!(hash(&mesh), hash(&other));
    other.positions[1999][2] = -1.5;
    assert_ne!(hash(&mesh), hash(&other));
    let mut other = mesh.clone();
    other.uvs[1500][0] = 0.5;
    assert_ne!(hash(&mesh), hash(&other));
    let mut other = mesh.clone();
    other.material = None;
    assert_ne!(hash(&mesh), hash(&other));
}
#[test]
fn grouped_cut_only_reaches_its_group() {
    let brush = |id: &str, group: Option<&str>| {
        let mut entity = super::Entity::new(
            id,
            id,
            super::EntityKind::Brush {
                operation: crate::BrushOperation::Subtract,
                size: [1.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        entity.group = group.map(Into::into);
        entity
    };
    let cut = brush("cut", Some("wall"));
    assert!(super::cuts(&cut, &brush("a", Some("wall"))));
    assert!(!super::cuts(&cut, &brush("b", None)));
    assert!(super::cuts(&brush("c", None), &brush("d", Some("wall"))));
}
use super::*;
use crate::{Command, Editor};
fn brush(id: &str, operation: BrushOperation, size: [f32; 3]) -> Entity {
    Entity::new(
        id,
        id,
        EntityKind::Brush {
            operation,
            size,
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    )
}
#[test]
fn subtraction_produces_inner_surface_and_no_internal_faces() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    e.apply(vec![
        Command::Put {
            entity: brush("a", BrushOperation::Add, [4.; 3]),
        },
        Command::Put {
            entity: brush("b", BrushOperation::Subtract, [2.; 3]),
        },
    ])
    .unwrap();
    let scene = evaluate(&e.project).unwrap();
    let mesh = &scene.meshes[0];
    // Surface area of outer cube plus the inner cavity.
    let area: f32 = mesh
        .positions
        .as_chunks::<3>()
        .0
        .iter()
        .map(|p| {
            let a = sub(p[1], p[0]);
            let b = sub(p[2], p[0]);
            let c = [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ];
            (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.
        })
        .sum();
    assert!((area - 120.).abs() < 1e-5);
    assert_eq!(mesh.positions.len(), mesh.normals.len());
    assert_eq!(mesh.positions.len(), mesh.uvs.len());
}
#[test]
fn nearly_flush_brush_faces_leave_no_slivers() {
    let mut p = Project::new("flush");
    for (id, translation, size) in [
        ("wall", [4.9, 3.0, 0.0], [0.2, 6.0, 7.6]),
        ("roof", [0.0, 6.1, 0.0], [10.0, 0.2, 8.0]),
        ("step-a", [-1.46, 0.6, -3.2], [0.28, 1.2, 1.2]),
        ("step-b", [-1.18, 0.7, -3.2], [0.28, 1.4, 1.2]),
    ] {
        let mut b = brush(id, BrushOperation::Add, size);
        b.transform.translation = translation;
        p.entities.insert(b.id.clone(), b);
    }
    assert_eq!(evaluate(&p).unwrap().meshes.len(), 4);
}
#[test]
fn targeted_cut_leaves_other_brushes_whole() {
    let mut p = Project::new("targets");
    let mut cut = brush("cut", BrushOperation::Subtract, [2.; 3]);
    let EntityKind::Brush { targets, .. } = &mut cut.kind else {
        unreachable!()
    };
    targets.push("slab".into());
    for e in [
        brush("slab", BrushOperation::Add, [4., 1., 4.]),
        brush("step", BrushOperation::Add, [1.; 3]),
        cut,
    ] {
        p.entities.insert(e.id.clone(), e);
    }
    let scene = evaluate(&p).unwrap();
    let reach = |id: &str| {
        scene
            .meshes
            .iter()
            .filter(|m| m.entity_id == id)
            .flat_map(|m| &m.positions)
            .fold(0.0_f32, |high, v| high.max(v[1]))
    };
    // The step stands inside the hole and keeps its full height.
    assert_eq!(reach("step"), 0.5);
    assert_eq!(reach("slab"), 0.5);
    p.validate().unwrap();
    p.entities.remove("slab");
    // A cutter whose targets are gone cuts nothing.
    assert_eq!(evaluate(&p).unwrap().meshes[0].entity_id, "step");
}
#[test]
fn rotated_mirrored_box_has_outward_normals_and_uvs() {
    let mut project = Project::new("rotated");
    let mut b = brush("box", BrushOperation::Add, [2., 4., 6.]);
    b.transform.rotation = [0.2, 0.7, -0.4];
    b.transform.scale = [-2., 0.5, 1.5];
    b.transform.translation = [3., 4., 5.];
    project.entities.insert(b.id.clone(), b);
    let a = evaluate(&project).unwrap();
    let b = evaluate(&project).unwrap();
    assert_eq!(a, b);
    let mesh = &a.meshes[0];
    assert_eq!(mesh.indices.len(), 36);
    assert_eq!(mesh.uvs.len(), 36);
    for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
        assert!(dot(sub(*p, [3., 4., 5.]), *n) > 0.0);
        assert!((dot(*n, *n) - 1.).abs() < 1e-5);
    }
    assert!(mesh.uvs.iter().all(|uv| uv.iter().all(|v| v.is_finite())));
}
/// Signed volume of every mesh, which is the solid volume when closed.
fn volume(p: &Project) -> f32 {
    evaluate(p)
        .unwrap()
        .meshes
        .iter()
        .flat_map(|m| m.positions.as_chunks::<3>().0.iter())
        .map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]];
            let cross = [
                b[1] * c[2] - b[2] * c[1],
                b[2] * c[0] - b[0] * c[2],
                b[0] * c[1] - b[1] * c[0],
            ];
            dot(a, cross) / 6.
        })
        .sum()
}
#[test]
fn turned_brushes_cut_each_other() {
    let mut p = Project::new("cut");
    let mut add = brush("add", BrushOperation::Add, [6., 1., 1.]);
    add.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
    p.entities.insert(add.id.clone(), add);
    let mut cut = brush("cut", BrushOperation::Subtract, [0.5, 2., 0.5]);
    cut.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
    p.entities.insert(cut.id.clone(), cut);
    assert!((volume(&p) - (6. - 0.25)).abs() < 1e-3);
}
#[test]
fn shapes_fill_their_size_and_take_cuts() {
    for (shape, solid) in [
        (BrushShape::Box, 8.),
        (BrushShape::Wedge, 4.),
        (BrushShape::Stairs { steps: 2 }, 6.),
        (
            BrushShape::Cylinder { sides: 64 },
            2. * std::f32::consts::PI,
        ),
    ] {
        let mut p = Project::new("shape");
        let mut add = brush("add", BrushOperation::Add, [2.; 3]);
        if let EntityKind::Brush { shape: own, .. } = &mut add.kind {
            *own = shape;
        }
        p.entities.insert(add.id.clone(), add);
        assert!((volume(&p) - solid).abs() < 0.02, "{shape:?}");
        let mut cut = brush("cut", BrushOperation::Subtract, [4., 1., 4.]);
        cut.transform.translation[1] = -0.5;
        p.entities.insert(cut.id.clone(), cut);
        assert!(volume(&p) < solid * 0.75, "{shape:?}");
    }
}
#[test]
fn mirrored_patch_preserves_front_face_and_uv_pairing() {
    let mut p = Project::new("patch");
    let mut e = Entity::new(
        "p",
        "p",
        EntityKind::MeshPatch {
            vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
            indices: vec![0, 1, 2],
            uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
            material: None,
            uvs_in_meters: Default::default(),
            detail: Default::default(),
        },
    );
    e.transform.scale = [-1., 2., 1.];
    p.entities.insert(e.id.clone(), e);
    let result = evaluate(&p).unwrap();
    let m = &result.meshes[0];
    assert!(m.normals[0][2] > 0.999);
    assert_eq!(m.uvs, vec![[0., 0.], [0., 1.], [1., 0.]]);
}
#[test]
fn mesh_uvs_and_terrain_evaluate() {
    let mut e = Editor::new(Project::new("test")).unwrap();
    e.apply(vec![
        Command::Put {
            entity: Entity::new(
                "mesh",
                "mesh",
                EntityKind::MeshPatch {
                    vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                    indices: vec![0, 1, 2],
                    uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
                    material: None,
                    uvs_in_meters: Default::default(),
                    detail: Default::default(),
                },
            ),
        },
        Command::Put {
            entity: Entity::new(
                "terrain",
                "terrain",
                EntityKind::Terrain {
                    width: 2,
                    depth: 2,
                    spacing: 1.,
                    heights: vec![0.; 4],
                    material: None,
                    layers: Default::default(),
                    holes: Vec::new(),
                    tiles: Default::default(),
                },
            ),
        },
    ])
    .unwrap();
    let scene = evaluate(&e.project).unwrap();
    assert_eq!(scene.meshes[0].uvs, vec![[0., 0.], [1., 0.], [0., 1.]]);
    assert_eq!(scene.meshes[1].indices.len(), 6);
    assert!(scene.meshes[1].normals.iter().all(|n| n[1] > 0.99));
}
