//! Helpers the ops share: entity lookup, ground and patch views, noise, copies, dropping onto surfaces.

use super::*;

pub(super) fn entity<'a>(project: &'a mut Project, id: &str) -> Result<&'a mut Entity, String> {
    project
        .entities
        .get_mut(id)
        .ok_or_else(|| format!("no entity `{id}`"))
}

pub(super) struct Ground<'a> {
    pub(super) width: u32,
    pub(super) depth: u32,
    pub(super) spacing: f32,
    pub(super) heights: &'a mut Vec<f32>,
    pub(super) transform: crate::Transform,
}

pub(super) fn ground<'a>(project: &'a mut Project, id: &str) -> Result<Ground<'a>, String> {
    let entity = entity(project, id)?;
    let transform = entity.transform.clone();
    match &mut entity.kind {
        EntityKind::Terrain {
            width,
            depth,
            spacing,
            heights,
            ..
        } if heights.len() == (*width as usize) * (*depth as usize) => Ok(Ground {
            width: *width,
            depth: *depth,
            spacing: *spacing,
            heights,
            transform,
        }),
        _ => Err(format!("`{id}` is not a complete terrain")),
    }
}

pub(super) struct Patch<'a> {
    pub(super) vertices: &'a mut Vec<[f32; 3]>,
    pub(super) indices: &'a mut Vec<u32>,
    pub(super) uvs: &'a mut Vec<[f32; 2]>,
}

pub(super) fn patch<'a>(project: &'a mut Project, id: &str) -> Result<Patch<'a>, String> {
    match &mut entity(project, id)?.kind {
        EntityKind::MeshPatch {
            vertices,
            indices,
            uvs,
            ..
        } => Ok(Patch {
            vertices,
            indices,
            uvs,
        }),
        _ => Err(format!(
            "`{id}` is not a mesh_patch; use brush_to_mesh on a brush first"
        )),
    }
}

/// Vertices at one position share a key.
pub(super) fn key(p: [f32; 3]) -> [i64; 3] {
    p.map(|v| (f64::from(v) * 1e4).round() as i64)
}

pub(super) fn check(indices: &[u32], count: usize, what: &str) -> Result<(), String> {
    match indices.iter().find(|&&i| i as usize >= count) {
        Some(i) => Err(format!("no {what} {i}; there are {count}")),
        None => Ok(()),
    }
}

/// Smooth value noise in -1..1.
pub(super) fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let at = |x: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
            ^ (z as u32).wrapping_mul(0x85eb_ca77)
            ^ seed.wrapping_mul(0xc2b2_ae3d);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
        ((h ^ (h >> 15)) as f32 / u32::MAX as f32) * 2. - 1.
    };
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let fade = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (fade(x - x.floor()), fade(z - z.floor()));
    let near = at(ix, iz) + (at(ix + 1, iz) - at(ix, iz)) * u;
    let far = at(ix, iz + 1) + (at(ix + 1, iz + 1) - at(ix, iz + 1)) * u;
    near + (far - near) * v
}

/// Copies the entities, and any cuts that belong only to them, applying
/// `place` to each copy.
pub(super) fn duplicate(
    project: &mut Project,
    ids: &[String],
    touched: &mut BTreeSet<String>,
    place: impl Fn(&mut Entity),
) -> Result<(), String> {
    let mut all: BTreeSet<String> = ids.iter().cloned().collect();
    if let Some(missing) = all.iter().find(|id| !project.entities.contains_key(*id)) {
        return Err(format!("no entity `{missing}`"));
    }
    let cuts: Vec<String> = project
        .entities
        .values()
        .filter(|e| {
            matches!(&e.kind, EntityKind::Brush { targets, .. }
                if !targets.is_empty() && targets.iter().all(|t| all.contains(t)))
        })
        .map(|e| e.id.clone())
        .collect();
    all.extend(cuts);
    let mut names = BTreeMap::new();
    for id in &all {
        let mut n = 2;
        while project.entities.contains_key(&format!("{id}-{n}")) {
            n += 1;
        }
        names.insert(id.clone(), format!("{id}-{n}"));
    }
    for (old, new) in &names {
        let mut copy = project.entities[old].clone();
        copy.id = new.clone();
        copy.revision = 0;
        if let EntityKind::Brush { targets, .. } = &mut copy.kind {
            for target in targets {
                if let Some(renamed) = names.get(target) {
                    *target = renamed.clone();
                }
            }
        }
        place(&mut copy);
        project.entities.insert(new.clone(), copy);
        touched.insert(new.clone());
    }
    Ok(())
}

pub(super) fn drop_onto(
    project: &mut Project,
    root: Option<&std::path::Path>,
    ids: &[String],
    on: Option<&[String]>,
    offset: f32,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    use crate::diagnostics::surfaces::{Geometry, GeometryScope};
    let cut_of = |project: &Project, id: &str| -> Vec<String> {
        project
            .entities
            .values()
            .filter(|e| {
                matches!(&e.kind, EntityKind::Brush { operation: crate::BrushOperation::Subtract, targets, .. }
                    if targets.len() == 1 && targets[0] == id)
            })
            .map(|e| e.id.clone())
            .collect()
    };
    let mut moving: BTreeSet<String> = ids.iter().cloned().collect();
    for id in ids {
        moving.extend(cut_of(project, id));
    }
    // What is being dropped is not ground for itself.
    let mut ground = project.clone();
    ground.entities.retain(|id, entity| {
        !moving.contains(id)
            && match on {
                Some(on) => {
                    on.contains(id)
                        || matches!(&entity.kind, EntityKind::Brush { targets, .. }
                    if targets.iter().any(|t| on.contains(t)))
                }
                None => !matches!(entity.kind, EntityKind::LinkedProp { .. }),
            }
    });
    let ground = Geometry::evaluate(&ground, root, GeometryScope::Visual, None)?;
    let triangles: Vec<_> = ground.triangles().collect();
    let mut moves = Vec::new();
    for id in ids {
        let entity = project
            .entities
            .get(id)
            .ok_or_else(|| format!("no entity `{id}`"))?;
        let [x, y, z] = entity.transform.translation;
        let height = height_at(triangles.iter().copied(), x, z)
            .ok_or_else(|| format!("nothing to stand on under `{id}` at ({x:.1}, {z:.1})"))?;
        // Lights and markers have no surface, so their origin is the bottom.
        let shape = Geometry::evaluate(
            project,
            root,
            GeometryScope::All,
            Some(std::slice::from_ref(id)),
        )?;
        if let Some(missing) = shape.unavailable.first() {
            return Err(format!("cannot measure `{id}`: {}", missing.reason));
        }
        let bottom = shape.bounds().map_or(y, |bounds| bounds.min[1]);
        moves.push((id.clone(), height + offset - bottom));
    }
    for (id, rise) in moves {
        for id in std::iter::once(id.clone()).chain(cut_of(project, &id)) {
            entity(project, &id)?.transform.translation[1] += rise;
            touched.insert(id);
        }
    }
    Ok(())
}

/// The highest surface point above (x, z).
pub(crate) fn height_at(
    triangles: impl Iterator<Item = [[f32; 3]; 3]>,
    x: f32,
    z: f32,
) -> Option<f32> {
    triangles
        .filter_map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]];
            let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
            let v = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
            let w = 1. - u - v;
            (u >= -1e-5 && v >= -1e-5 && w >= -1e-5).then(|| u * a[1] + v * b[1] + w * c[1])
        })
        .max_by(f32::total_cmp)
}
