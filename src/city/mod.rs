//! Reusable blocks, roads and buildings. [`lower`] turns them into the
//! ordinary mesh patches, models and lights that everything else reads.
pub mod building;
pub mod draw;
pub mod edit;
mod kinds;
pub mod paint;
pub mod props;
pub mod road;
pub mod route;
pub mod stunt;

pub use kinds::{
    Anchor, Control, Facade, Furniture, Layer, Merge, Prop, RoadProfile, Shape, Side, Stunt, Sweep,
};

use crate::{Entity, EntityKind, Project, Transform, geometry::transformed};
use std::borrow::Cow;

/// Prefabs may hold prefabs this deep.
const DEPTH: u32 = 4;
/// Most entities one map's blocks expand to.
const MOST: usize = 60_000;

/// The authored entity a lowered one came from.
pub fn owner(id: &str) -> &str {
    id.split_once('#').map_or(id, |(owner, _)| owner)
}

fn generated(kind: &EntityKind) -> bool {
    matches!(
        kind,
        EntityKind::Instance { .. }
            | EntityKind::RoadNode { .. }
            | EntityKind::Road { .. }
            | EntityKind::Building { .. }
            | EntityKind::Stunt { .. }
    )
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

/// `child` turned and moved by `outer`, which scales evenly.
fn compose(outer: &Transform, pivot: [f32; 3], child: &Transform) -> Transform {
    let m = matrix(outer.rotation);
    let s = outer.scale[0];
    let from_pivot = std::array::from_fn(|i| (child.translation[i] - pivot[i]) * s);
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
        scale: child.scale.map(|v| v * s),
    }
}

/// A request for copies of a prefab, from an instance, road or building.
pub(crate) struct Placement {
    /// ID of the lowered copy, before `/member`.
    pub id: String,
    pub prefab: String,
    pub pivot: Option<[f32; 3]>,
    pub transform: Transform,
    pub hidden: bool,
    pub group: Option<String>,
}

fn place(
    project: &Project,
    placement: Placement,
    depth: u32,
    out: &mut Vec<Entity>,
    warnings: &mut Vec<String>,
) {
    let name = &placement.prefab;
    let Some(pivot) = placement.pivot.or_else(|| pivot(project, name)) else {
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
    let solid: Vec<String> = members(project, name)
        .filter(|e| {
            matches!(&e.kind, EntityKind::Brush { operation, .. }
                if *operation == crate::BrushOperation::Add)
        })
        .map(|e| format!("{}/{}", placement.id, e.id))
        .collect();
    for member in members(project, name) {
        if out.len() >= MOST {
            return;
        }
        let id = format!("{}/{}", placement.id, member.id);
        let transform = compose(&placement.transform, pivot, &member.transform);
        let mut copy = member.clone();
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
                    pivot: *pivot,
                    transform,
                    hidden: copy.hidden,
                    group: copy.group.clone(),
                };
                place(project, inner, depth + 1, out, warnings);
                continue;
            }
            kind if generated(kind) => {
                warnings.push(format!("prefab `{name}`: roads and buildings are skipped"));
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

/// The map with every block, road and building turned into plain entities,
/// whose IDs start with `owner#`. Also what could not be built.
pub fn lower(project: &Project) -> (Cow<'_, Project>, Vec<String>) {
    if !project.entities.values().any(|e| generated(&e.kind)) {
        return (Cow::Borrowed(project), Vec::new());
    }
    let mut out = Vec::new();
    let mut warnings = Vec::new();
    let mut placements = Vec::new();
    let network = road::Network::new(project);
    warnings.extend(network.warnings.iter().cloned());
    let mut stand_ins = std::collections::BTreeSet::new();
    network.build(project, &mut out, &mut placements, &mut stand_ins);
    if !stand_ins.is_empty() {
        let kinds: Vec<&str> = stand_ins.into_iter().collect();
        warnings.push(format!(
            "placeholder models in use for: {}. Give each a model in road `profile.props.<kind>` \
             as {{\"prefab\": group}} or {{\"asset\": path}}, or {{\"off\": true}}; signals and stop \
             signs use `profile.signal_prefab` and `sign_prefab`",
            kinds.join(", ")
        ));
    }
    for entity in project.entities.values() {
        match &entity.kind {
            EntityKind::Instance { prefab, pivot } => placements.push(Placement {
                id: format!("{}#", entity.id),
                prefab: prefab.clone(),
                pivot: *pivot,
                transform: entity.transform.clone(),
                hidden: entity.hidden,
                group: entity.group.clone(),
            }),
            EntityKind::Building { footprint, facade } if !entity.hidden => {
                building::build(entity, footprint, facade, &mut out, &mut placements);
            }
            EntityKind::Stunt { piece } if !entity.hidden => {
                stunt::build(entity, piece, &mut out);
            }
            _ => {}
        }
    }
    for placement in placements {
        place(project, placement, 0, &mut out, &mut warnings);
    }
    if out.len() >= MOST {
        warnings.push(format!("stopped at {MOST} generated entities"));
    }
    let mut lowered = project.clone();
    lowered.entities.retain(|_, e| !generated(&e.kind));
    for entity in out {
        lowered.entities.insert(entity.id.clone(), entity);
    }
    warnings.sort();
    warnings.dedup();
    (Cow::Owned(lowered), warnings)
}

#[cfg(test)]
mod tests;
