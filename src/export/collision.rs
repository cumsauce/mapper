//! The `.collision` triangle soup: brushes, mesh patches and what solid kinds
//! build, each entity's triangles welded and simplified, then linked models
//! (see `linked_solids`), then authored colliders as they are.
use crate::diagnostics::CollisionFrom;
use crate::geom::simplify::{self, Mesh};

/// How far, in meters, a collision surface may lie from the drawn one: the
/// bevels and joints of stones and trims go, steps and kerbs stay.
pub(super) const COLLISION_M: f32 = 0.03;

/// The same for a linked model, and the size (meters across) under which a
/// loose part of one (a bolt, a lens) is left out: a street has hundreds of
/// each prop.
const MODEL_M: [f32; 3] = [0.08, 0.16, 0.32];
/// A model still over this many triangles is simplified at the next of
/// [`MODEL_M`]: a car's seats and grille do not matter to what hits it.
const MODEL_TRIANGLES: usize = 1200;
/// One that stays over this many (a car, made of many loose parts) collides
/// as its convex hull.
const HULL_TRIANGLES: usize = 4000;

fn hull(mesh: &Mesh) -> Mesh {
    let points: Vec<[f64; 3]> = mesh.positions.iter().map(|p| p.map(f64::from)).collect();
    let solid = manifold_csg::Manifold::hull_pts(&points).to_meshgl64();
    let stride = solid.num_prop();
    Mesh {
        positions: solid
            .vert_properties()
            .chunks(stride)
            .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
            .collect(),
        indices: solid.tri_verts().iter().map(|&i| i as u32).collect(),
    }
}
const SMALLEST_PART_M: f32 = 0.25;

/// `mesh` without its connected parts smaller than [`SMALLEST_PART_M`].
fn without_small_parts(mesh: &Mesh) -> Mesh {
    fn root(parent: &mut [u32], mut i: u32) -> u32 {
        while parent[i as usize] != i {
            parent[i as usize] = parent[parent[i as usize] as usize];
            i = parent[i as usize];
        }
        i
    }
    let mut parent: Vec<u32> = (0..mesh.positions.len() as u32).collect();
    for tri in mesh.indices.as_chunks::<3>().0 {
        let a = root(&mut parent, tri[0]);
        for &corner in &tri[1..] {
            let b = root(&mut parent, corner);
            parent[b as usize] = a;
        }
    }
    let mut bounds = vec![([f32::MAX; 3], [f32::MIN; 3]); parent.len()];
    for (i, p) in mesh.positions.iter().enumerate() {
        let part = &mut bounds[root(&mut parent, i as u32) as usize];
        part.0 = std::array::from_fn(|k| part.0[k].min(p[k]));
        part.1 = std::array::from_fn(|k| part.1[k].max(p[k]));
    }
    let mut out = Mesh::default();
    let mut moved = vec![u32::MAX; parent.len()];
    for tri in mesh.indices.as_chunks::<3>().0 {
        let (low, high) = bounds[root(&mut parent, tri[0]) as usize];
        if (0..3).all(|k| high[k] - low[k] < SMALLEST_PART_M) {
            continue;
        }
        for &i in tri {
            if moved[i as usize] == u32::MAX {
                moved[i as usize] = out.positions.len() as u32;
                out.positions.push(mesh.positions[i as usize]);
            }
            out.indices.push(moved[i as usize]);
        }
    }
    out
}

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

/// Whether what `entity` draws is solid without colliders of its own:
/// authored geometry and models, and what kinds their plugin declares `solid`
/// (roads, buildings, grounds and stunt pieces in the built-in `city` plugin)
/// build.
fn solid(entity: &crate::Entity) -> bool {
    match &entity.kind {
        crate::EntityKind::Custom { kind, data } => crate::generate::solid(kind, data),
        crate::EntityKind::Brush { .. }
        | crate::EntityKind::MeshPatch { .. }
        | crate::EntityKind::LinkedProp { .. }
        | crate::EntityKind::Instance { .. }
        | crate::EntityKind::PluginRun { .. } => true,
        _ => false,
    }
}
pub(super) fn built_solids<'a>(
    project: &crate::Project,
    meshes: &'a [crate::geometry::EvaluatedMesh],
) -> Vec<&'a crate::geometry::EvaluatedMesh> {
    meshes
        .iter()
        .filter(|mesh| {
            project.entities.get(&mesh.entity_id).is_some_and(solid)
                && mesh.detail != crate::Detail::Far
        })
        .collect()
}

/// A model Mapper cannot read is left out.
///
/// The linked models of `lowered` as collision, world space: each asset read
/// once, then placed. A model's own colliders are used as they are, whoever
/// placed it; one without is derived from its surface when what placed it is
/// solid, and a plant without gives only its trunk, if it has one.
pub(super) fn linked_solids(
    authored: &crate::Project,
    lowered: &crate::Project,
    project_root: &std::path::Path,
) -> Mesh {
    let mut placed = std::collections::BTreeMap::new();
    for entity in lowered.entities.values().filter(|e| !e.hidden) {
        if let crate::EntityKind::LinkedProp {
            asset,
            body: crate::Body::Static,
            ..
        } = &entity.kind
        {
            placed
                .entry(asset.clone())
                .or_insert_with(Vec::new)
                .push(entity);
        }
    }
    let assets: Vec<_> = placed.keys().cloned().collect();
    let models = super::levels::parallel(&assets, |asset| {
        crate::diagnostics::collision_model(project_root, asset).map(|model| {
            let soup = model.soup;
            let (welded, _) = simplify::weld(&soup.positions, &soup.indices, 1e-4);
            if model.from != CollisionFrom::Surface {
                return (welded, model.from);
            }
            let kept = without_small_parts(&welded);
            let mut out = Mesh::default();
            for error in MODEL_M {
                out = simplify::simplify(&kept, error, &[], &[]).0;
                if out.indices.len() <= 3 * MODEL_TRIANGLES {
                    break;
                }
            }
            if out.indices.len() > 3 * HULL_TRIANGLES {
                out = hull(&kept);
            }
            (out, CollisionFrom::Surface)
        })
    });
    let mut out = Mesh::default();
    for ((asset, entities), model) in placed.iter().zip(models) {
        // A model Mapper cannot read still draws in a game; it is left out here.
        let (mesh, from) = match model {
            Ok(model) => model,
            Err(e) => {
                eprintln!("no collision for `{}`: {e}", asset.display());
                continue;
            }
        };
        if mesh.indices.is_empty() {
            continue;
        }
        for entity in entities {
            let owner = authored
                .entities
                .get(&entity.id)
                .or_else(|| authored.entities.get(crate::instance::owner(&entity.id)));
            if from == CollisionFrom::Surface && !owner.is_none_or(solid) {
                continue;
            }
            let t = &entity.transform;
            let mirrored = t.scale.iter().filter(|s| **s < 0.).count() % 2 == 1;
            let base = out.positions.len() as u32;
            out.positions.extend(
                mesh.positions
                    .iter()
                    .map(|p| crate::geometry::transformed(*p, t)),
            );
            for tri in mesh.indices.as_chunks::<3>().0 {
                let [a, b, c] = tri.map(|i| base + i);
                out.indices
                    .extend(if mirrored { [a, c, b] } else { [a, b, c] });
            }
        }
    }
    out
}

/// The collision file: `MCL1`, or with `compact` `MCL2`, its vertices and
/// indices compressed as the glb's are (`mapper_terrain::compact::collision`
/// reads both).
pub(super) fn encode_collision(
    project: &crate::Project,
    solids: &[&crate::geometry::EvaluatedMesh],
    models: &Mesh,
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
    let base = u32::try_from(vertices.len()).map_err(|_| "too many collision vertices")?;
    vertices.extend(&models.positions);
    indices.extend(models.indices.iter().map(|i| base + i));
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
