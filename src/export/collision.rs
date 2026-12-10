//! The `.collision` triangle soup: what solid kinds build, each entity's
//! triangles welded and simplified, then authored colliders as they are.
use crate::geom::simplify::{self, Mesh};

/// How far, in meters, a collision surface may lie from the drawn one: the
/// bevels and joints of stones and trims go, steps and kerbs stay.
pub(super) const COLLISION_M: f32 = 0.03;

/// The triangles of each entity, all materials together.
fn by_entity(solids: &[&crate::geometry::EvaluatedMesh]) -> Vec<Mesh> {
    let mut out = std::collections::BTreeMap::<&str, Mesh>::new();
    for mesh in solids {
        let into = out.entry(&mesh.entity_id).or_default();
        let base = into.positions.len() as u32;
        into.positions.extend(&mesh.positions);
        into.indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    out.into_values().collect()
}

/// What the kinds their plugin declares `solid` (roads, buildings and stunt
/// pieces in the built-in `city` plugin) build is solid without authored
/// colliders.
pub(super) fn built_solids<'a>(
    project: &crate::Project,
    meshes: &'a [crate::geometry::EvaluatedMesh],
) -> Vec<&'a crate::geometry::EvaluatedMesh> {
    meshes
        .iter()
        .filter(|mesh| {
            matches!(
                project.entities.get(&mesh.entity_id).map(|e| &e.kind),
                Some(crate::EntityKind::Custom { kind, .. }) if crate::generate::solid(kind)
            ) && mesh.detail != crate::Detail::Far
        })
        .collect()
}

/// The collision file: `MCL1`, or with `compact` `MCL2`, its vertices and
/// indices compressed as the glb's are (`mapper_terrain::compact::collision`
/// reads both).
pub(super) fn encode_collision(
    project: &crate::Project,
    solids: &[&crate::geometry::EvaluatedMesh],
    compact: bool,
) -> Result<Option<Vec<u8>>, String> {
    let mut vertices = Vec::<[f32; 3]>::new();
    let mut indices = Vec::<u32>::new();
    for mesh in super::levels::parallel(&by_entity(solids), |soup| {
        let (welded, _) = simplify::weld(&soup.positions, &soup.indices, 1e-4);
        simplify::simplify(&welded, COLLISION_M, &[], &[]).0
    }) {
        let base = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
        vertices.extend(&mesh.positions);
        indices.extend(mesh.indices.iter().map(|i| base + i));
    }
    for entity in project.entities.values().filter(|e| !e.hidden) {
        let crate::EntityKind::Collider { shape } = &entity.kind else {
            continue;
        };
        let geometry = crate::geometry::collider_geometry(entity, shape)?;
        let base = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
        vertices.extend(geometry.vertices);
        for index in geometry.indices {
            indices.push(
                base.checked_add(index)
                    .ok_or("too many collision vertices")?,
            );
        }
    }
    if indices.is_empty() {
        return Ok(None);
    }
    if compact {
        return Ok(Some(super::compact::collision(&vertices, &indices)));
    }
    let mut bytes = Vec::new();
    bytes.extend_from_slice(b"MCL1");
    let vertex_count = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
    let index_count = u32::try_from(indices.len()).map_err(|_| "too many collision indices")?;
    bytes.extend_from_slice(&vertex_count.to_le_bytes());
    bytes.extend_from_slice(&index_count.to_le_bytes());
    for f in vertices.iter().flatten() {
        bytes.extend_from_slice(&f.to_le_bytes());
    }
    for i in indices {
        bytes.extend_from_slice(&i.to_le_bytes());
    }
    Ok(Some(bytes))
}
