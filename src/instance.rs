//! Prefab instances: an `instance` entity is a live copy of the entities in a
//! group. [`crate::generate::lower`] places them, along with the prefab copies
//! that generators ask for.
use crate::{Entity, EntityKind, Project, Transform, geometry::transformed};

/// Prefabs may hold prefabs this deep.
pub(crate) const DEPTH: u32 = 4;
/// Most entities one map lowers to.
pub(crate) const MOST: usize = 60_000;

/// The authored entity a lowered one came from.
pub fn owner(id: &str) -> &str {
    id.split_once('#').map_or(id, |(owner, _)| owner)
}

/// The members of a prefab group.
fn members<'a>(project: &'a Project, group: &'a str) -> impl Iterator<Item = &'a Entity> {
    project
        .entities
        .values()
        .filter(move |e| e.group.as_deref() == Some(group))
}

/// The bottom center of a group, from the extents of its brushes and meshes.
/// Without any, the mean of its members' positions at the lowest one.
pub fn pivot(project: &Project, group: &str) -> Option<[f32; 3]> {
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    let mut take = |p: [f32; 3]| {
        for i in 0..3 {
            low[i] = low[i].min(p[i]);
            high[i] = high[i].max(p[i]);
        }
    };
    for entity in members(project, group) {
        match &entity.kind {
            EntityKind::Brush { size, .. } => {
                for corner in 0..8 {
                    let p = std::array::from_fn(|i| {
                        size[i] * if corner >> i & 1 == 1 { 0.5 } else { -0.5 }
                    });
                    take(transformed(p, &entity.transform));
                }
            }
            EntityKind::MeshPatch { vertices, .. } => {
                for &v in vertices {
                    take(transformed(v, &entity.transform));
                }
            }
            _ => take(entity.transform.translation),
        }
    }
    low[0]
        .is_finite()
        .then(|| [(low[0] + high[0]) / 2., low[1], (low[2] + high[2]) / 2.])
}

type Matrix = [[f32; 3]; 3];

/// Columns of the intrinsic XYZ rotation.
fn matrix(rotation: [f32; 3]) -> Matrix {
    let turn = Transform {
        rotation,
        ..Transform::default()
    };
    [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|axis| transformed(axis, &turn))
}

fn rotate(m: &Matrix, v: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|i| m[0][i] * v[0] + m[1][i] * v[1] + m[2][i] * v[2])
}

/// `child` turned and moved by `outer`. Exact when `outer` scales evenly or
/// `child` is not turned (a turned child under uneven scale would shear: see
/// [`unturned`]); otherwise the child takes `outer`'s X scale on every axis.
fn compose(outer: &Transform, pivot: [f32; 3], child: &Transform) -> Transform {
    let m = matrix(outer.rotation);
    let s = outer.scale;
    let from_pivot = std::array::from_fn(|i| (child.translation[i] - pivot[i]) * s[i]);
    let moved = rotate(&m, from_pivot);
    let both = matrix(child.rotation).map(|column| rotate(&m, column));
    // R = Rx Ry Rz, with `both[column][row]`.
    let sin_y = both[2][0].clamp(-1., 1.);
    let rotation = if sin_y.abs() < 0.999_999 {
        [
            (-both[2][1]).atan2(both[2][2]),
            sin_y.asin(),
            (-both[1][0]).atan2(both[0][0]),
        ]
    } else {
        [both[0][1].atan2(both[1][1]), sin_y.asin(), 0.]
    };
    Transform {
        translation: std::array::from_fn(|i| outer.translation[i] + moved[i]),
        rotation,
        scale: if child.rotation == [0.; 3] {
            std::array::from_fn(|i| child.scale[i] * s[i])
        } else {
            child.scale.map(|v| v * s[0])
        },
    }
}

/// Whether `t` scales unevenly.
fn uneven(t: &Transform) -> bool {
    t.scale[1] != t.scale[0] || t.scale[2] != t.scale[0]
}

/// A mesh patch's own turn and scale moved into its vertices, so an uneven
/// placement scales it along the placement's axes as a whole would be.
fn unturned(member: &mut Entity) {
    if let EntityKind::MeshPatch { vertices, .. } = &mut member.kind {
        let own = Transform {
            translation: [0.; 3],
            ..member.transform.clone()
        };
        for v in vertices.iter_mut() {
            *v = transformed(*v, &own);
        }
        member.transform.rotation = [0.; 3];
        member.transform.scale = [1.; 3];
    }
}

/// A request for copies of a prefab, from an instance or a generator.
#[derive(Clone)]
pub(crate) struct Placement {
    /// ID of the lowered copy, before `/member`.
    pub id: String,
    /// A group of the map, or with `piece` a piece a generator built.
    pub prefab: String,
    pub piece: bool,
    pub pivot: Option<[f32; 3]>,
    pub transform: Transform,
    pub hidden: bool,
    pub group: Option<String>,
}

/// Pieces generators built, by name: entities in the frame their
/// placements give (no pivot: the frame's origin is the piece's).
pub(crate) type Pieces = std::collections::BTreeMap<String, Vec<Entity>>;

/// Adds `members` to the piece `name`, but none whose ID it already has: a
/// piece is built up over several calls (a near and a far level, its lights),
/// and building it again, as each entity's run does, changes nothing.
pub(crate) fn add_to_piece(pieces: &mut Pieces, name: &str, members: Vec<Entity>) {
    let piece = pieces.entry(name.to_owned()).or_default();
    for member in members {
        if !piece.iter().any(|e| e.id == member.id) {
            piece.push(member);
        }
    }
}

pub(crate) fn place(
    project: &Project,
    pieces: &Pieces,
    placement: Placement,
    depth: u32,
    out: &mut Vec<Entity>,
    warnings: &mut Vec<String>,
) {
    let name = &placement.prefab;
    let group: Vec<&Entity> = if placement.piece {
        match pieces.get(name) {
            Some(members) => members.iter().collect(),
            None => {
                warnings.push(format!(
                    "{}: no piece named `{name}` to place",
                    owner(&placement.id)
                ));
                return;
            }
        }
    } else {
        members(project, name).collect()
    };
    let found = if placement.piece {
        Some([0.; 3])
    } else {
        placement.pivot.or_else(|| pivot(project, name))
    };
    let Some(pivot) = found else {
        warnings.push(format!(
            "{}: no group named `{name}` to place",
            owner(&placement.id)
        ));
        return;
    };
    if depth >= DEPTH {
        warnings.push(format!("prefab `{name}` contains itself or nests too deep"));
        return;
    }
    // Cuts stay inside the copy.
    let solid: Vec<String> = group
        .iter()
        .filter(|e| {
            matches!(&e.kind, EntityKind::Brush { operation, .. }
                if *operation == crate::BrushOperation::Add)
        })
        .map(|e| format!("{}/{}", placement.id, e.id))
        .collect();
    for member in group {
        if out.len() >= MOST {
            return;
        }
        let id = format!("{}/{}", placement.id, member.id);
        let mut copy = member.clone();
        if uneven(&placement.transform) && copy.transform.rotation != [0.; 3] {
            unturned(&mut copy);
        }
        let transform = compose(&placement.transform, pivot, &copy.transform);
        copy.id = id.clone();
        copy.name = format!("{} {id}", member.name);
        copy.hidden |= placement.hidden;
        copy.group = placement.group.clone();
        copy.transform = transform.clone();
        match &mut copy.kind {
            EntityKind::Instance { prefab, pivot } => {
                let inner = Placement {
                    id,
                    prefab: prefab.clone(),
                    piece: false,
                    pivot: *pivot,
                    transform,
                    hidden: copy.hidden,
                    group: copy.group.clone(),
                };
                place(project, pieces, inner, depth + 1, out, warnings);
                continue;
            }
            kind if crate::generate::generated(kind) => {
                warnings.push(format!(
                    "prefab `{name}`: generated kinds (such as roads and buildings) are skipped"
                ));
                continue;
            }
            EntityKind::Terrain { .. } => continue,
            EntityKind::Brush {
                operation: crate::BrushOperation::Subtract,
                targets,
                ..
            } => {
                if targets.is_empty() {
                    targets.clone_from(&solid);
                } else {
                    for target in targets.iter_mut() {
                        *target = format!("{}/{target}", placement.id);
                    }
                }
                if targets.is_empty() {
                    continue;
                }
            }
            _ => {}
        }
        out.push(copy);
    }
}

#[cfg(test)]
mod tests {
    use super::compose;
    use crate::{
        BrushOperation, Command, Editor, Entity, EntityKind, Project, Transform,
        geometry::{evaluate, transformed},
        shaping,
    };
    use serde_json::json;

    fn shape(editor: &mut Editor, ops: serde_json::Value) {
        let ops: Vec<shaping::ShapeOp> = serde_json::from_value(ops).unwrap();
        let commands = shaping::apply(&editor.project, &ops).unwrap();
        editor.apply(commands).unwrap();
    }

    #[test]
    fn prefab_copies_follow_their_master() {
        let mut editor = Editor::new(Project::new("p")).unwrap();
        let mut master = Entity::new(
            "box",
            "box",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2., 1., 1.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        master.group = Some("kit".into());
        master.transform.translation = [10., 0.5, 0.];
        editor
            .apply(vec![Command::Put {
                entity: master.clone(),
            }])
            .unwrap();
        shape(
            &mut editor,
            json!([{"op": "prefab_place", "id": "copy", "prefab": "kit", "at": [0, 0, 20],
                    "yaw": std::f32::consts::FRAC_PI_2}]),
        );
        let extent = |editor: &Editor| {
            let scene = evaluate(&editor.project).unwrap();
            let mesh = scene.meshes.iter().find(|m| m.entity_id == "copy").unwrap();
            std::array::from_fn::<_, 3, _>(|i| {
                let axis = mesh.positions.iter().map(|p| p[i]);
                axis.clone().fold(f32::MIN, f32::max) - axis.fold(f32::MAX, f32::min)
            })
        };
        let turned = extent(&editor);
        assert!((turned[0] - 1.).abs() < 1e-3 && (turned[2] - 2.).abs() < 1e-3);
        if let EntityKind::Brush { size, .. } = &mut master.kind {
            size[1] = 3.;
        }
        master.revision = editor.project.entities["box"].revision;
        editor.apply(vec![Command::Put { entity: master }]).unwrap();
        assert!((extent(&editor)[1] - 3.).abs() < 1e-3);
    }

    #[test]
    fn composed_turns_match_turning_twice() {
        let outer = Transform {
            translation: [1., 2., 3.],
            rotation: [0.4, 0.9, -0.3],
            scale: [2.; 3],
        };
        let child = Transform {
            translation: [0.5, 0., 1.],
            rotation: [-0.7, 0.2, 1.1],
            scale: [1.; 3],
        };
        let both = compose(&outer, [0.; 3], &child);
        let p = [0.3, -0.8, 0.6];
        let once = transformed(p, &both);
        let twice = transformed(transformed(p, &child), &outer);
        for i in 0..3 {
            assert!((once[i] - twice[i]).abs() < 1e-4, "{once:?} {twice:?}");
        }
    }
}
