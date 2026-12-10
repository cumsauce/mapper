//! What the glb draws, node by node: authored meshes as they are; generated
//! ones joined by material in square cells, except that what a kind with a
//! `far` level builds is two nodes of each entity's own: near, and a simpler
//! one for the distance.
use super::uv_map::{self, Map};
use crate::{Detail, geom::simplify, geometry::EvaluatedMesh, plugin::Far};
use std::collections::BTreeMap;

/// Side of the squares generated geometry is gathered into, so that it can
/// still be culled.
pub(super) const CELL: f32 = 96.;
/// Generated meshes lose the corners that move less than this when removed,
/// which corners inside flat runs of triangles do not: drawn the same, with
/// fewer triangles.
pub(super) const CLEAN_M: f32 = 0.002;
/// Corners closer than this are one.
const WELD_M: f32 = 1e-4;

/// When a node is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Level {
    Always,
    /// Nearer than this many meters.
    Near(f32),
    /// From this many meters on.
    Far(f32),
}

pub(super) struct Node {
    pub name: String,
    /// What the node draws part of: the entity, `authored` or a cell; a
    /// part's near and far nodes share it, and its translation.
    pub part: String,
    pub translation: [f32; 3],
    pub level: Level,
    /// Positions relative to `translation`.
    pub meshes: Vec<EvaluatedMesh>,
}

/// The UVs `generate::draw` gives a triangle: meters across the axis it
/// faces most.
fn projected(p: [[f32; 3]; 3]) -> [[f32; 2]; 3] {
    let n = normal(p);
    p.map(|v| {
        if n[1].abs() >= n[0].abs().max(n[2].abs()) {
            [v[0], v[2]]
        } else if n[0].abs() > n[2].abs() {
            [v[2], -v[1]]
        } else {
            [v[0], -v[1]]
        }
    })
}

/// The projection [`projected`] uses for a triangle facing `n`.
fn projection(n: [f32; 3]) -> Map {
    if n[1].abs() >= n[0].abs().max(n[2].abs()) {
        Map::projection([1., 0., 0.], [0., 0., 1.])
    } else if n[0].abs() > n[2].abs() {
        Map::projection([0., 0., 1.], [0., -1., 0.])
    } else {
        Map::projection([1., 0., 0.], [0., -1., 0.])
    }
}

fn normal(p: [[f32; 3]; 3]) -> [f32; 3] {
    let a = [0, 1, 2].map(|i| p[1][i] - p[0][i]);
    let b = [0, 1, 2].map(|i| p[2][i] - p[0][i]);
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn close<const N: usize>(a: &[[f32; N]; 3], b: &[[f32; N]; 3]) -> bool {
    a.iter()
        .flatten()
        .zip(b.iter().flatten())
        .all(|(x, y)| (x - y).abs() < 1e-3)
}

/// `meshes` (one entity's, a mesh a material) with fewer triangles: no
/// corner further than `error` meters from the surface it was on, and pieces
/// smaller across than `smallest` meters left out. They are simplified
/// together, so where two materials meet stays closed, and in place.
/// Neighbouring triangles whose UVs one affine map gives (a road's straight
/// stretch, a flat wall; see [`uv_map`]) simplify together and are textured
/// by that map after, so textures stay where they were; where two such
/// groups meet stays in line. Returns a mesh for each of `meshes`.
pub(super) fn reduce(meshes: &[&EvaluatedMesh], error: f32, smallest: f32) -> Vec<EvaluatedMesh> {
    // Every triangle of every mesh, as (mesh, its first corner).
    let mut whole = simplify::Mesh::default();
    let mut owner = Vec::new();
    for (m, mesh) in meshes.iter().enumerate() {
        let base = whole.positions.len() as u32;
        whole.positions.extend(&mesh.positions);
        whole.indices.extend(mesh.indices.iter().map(|i| i + base));
        owner.extend((0..mesh.indices.len() / 3).map(|t| (m, t * 3)));
    }
    let corners = |t: usize| {
        let (m, at) = owner[t];
        (m, [0, 1, 2].map(|i| meshes[m].indices[at + i] as usize))
    };
    let (welded, from) = simplify::weld(&whole.positions, &whole.indices, WELD_M);
    let mut locked = vec![false; welded.positions.len()];
    let mut maps = Vec::with_capacity(from.len());
    let mut uvs = Vec::with_capacity(from.len());
    for (k, t) in welded.indices.as_chunks::<3>().0.iter().enumerate() {
        let (m, c) = corners(from[k]);
        let mesh = meshes[m];
        let p = c.map(|i| mesh.positions[i]);
        let uv = c.map(|i| mesh.uvs.get(i).copied().unwrap_or_default());
        let map = if close(&projected(p), &uv) {
            Some(projection(normal(p)))
        } else {
            Map::of(p, uv)
        };
        // A triangle no map textures keeps its corners.
        if map.is_none() {
            for &v in t {
                locked[v as usize] = true;
            }
        }
        maps.push(map);
        uvs.push(uv);
    }
    // Each mesh is a material, each group a map: where two meet stays put.
    let mesh_of: Vec<u32> = from.iter().map(|&t| owner[t].0 as u32).collect();
    let (groups, group_maps) =
        uv_map::groups(&welded.positions, &welded.indices, &mesh_of, &maps, &uvs);
    let (fewer, kept) = simplify::simplify(&welded, error, &locked, &groups);
    let keep: Vec<usize> = if smallest > 0. {
        simplify::without_small(&fewer, smallest)
    } else {
        (0..fewer.triangles()).collect()
    };
    let mut out: Vec<EvaluatedMesh> = meshes.iter().map(|m| empty_like(m)).collect();
    for k in keep {
        let p = [0, 1, 2].map(|i| fewer.positions[fewer.indices[k * 3 + i] as usize]);
        let (m, c) = corners(from[kept[k]]);
        let (mesh, out) = (meshes[m], &mut out[m]);
        let was = c.map(|i| mesh.positions[i]);
        let base = out.positions.len() as u32;
        if close(&p, &was) {
            out.positions.extend(was);
            out.normals.extend(c.map(|i| mesh.normals[i]));
            out.uvs
                .extend(c.map(|i| mesh.uvs.get(i).copied().unwrap_or_default()));
        } else {
            let n = normal(p);
            let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
            if !(length > 1e-10) {
                continue;
            }
            out.positions.extend(p);
            out.normals.extend([n.map(|v| v / length); 3]);
            match group_maps[groups[kept[k]] as usize] {
                Some(map) => out.uvs.extend(p.map(|v| map.at(v))),
                None => out.uvs.extend(projected(p)),
            }
        }
        out.indices.extend([base, base + 1, base + 2]);
    }
    out
}

/// A mesh of the same entity and material with no triangles.
fn empty_like(mesh: &EvaluatedMesh) -> EvaluatedMesh {
    EvaluatedMesh {
        entity_id: mesh.entity_id.clone(),
        positions: Vec::new(),
        normals: Vec::new(),
        uvs: Vec::new(),
        indices: Vec::new(),
        material: mesh.material.clone(),
        natural_tile: mesh.natural_tile,
        detail: mesh.detail,
    }
}

/// Runs `f` over `items` on every core, keeping their order.
pub(super) fn parallel<T: Sync, U: Send>(items: &[T], f: impl Fn(&T) -> U + Sync) -> Vec<U> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    let size = items.len().div_ceil(threads).max(1);
    std::thread::scope(|scope| {
        let handles: Vec<_> = items
            .chunks(size)
            .map(|chunk| scope.spawn(|| chunk.iter().map(&f).collect::<Vec<_>>()))
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().expect("a simplifying thread panicked"))
            .collect()
    })
}

/// Joins `mesh`, moved by `-at`, into the mesh of its material in `into`.
pub(super) fn join(
    into: &mut BTreeMap<(Option<String>, bool), EvaluatedMesh>,
    mesh: EvaluatedMesh,
    at: [f32; 3],
) {
    if mesh.indices.is_empty() {
        return;
    }
    let to = into
        .entry((mesh.material.clone(), mesh.natural_tile))
        .or_insert_with(|| empty_like(&mesh));
    let base = to.positions.len() as u32;
    to.positions.extend(
        mesh.positions
            .iter()
            .map(|p| [p[0] - at[0], p[1] - at[1], p[2] - at[2]]),
    );
    to.normals.extend(&mesh.normals);
    to.uvs.extend(&mesh.uvs);
    to.indices.extend(mesh.indices.iter().map(|i| i + base));
}

/// The nodes to draw.
pub(super) fn levels(project: &crate::Project, meshes: &[EvaluatedMesh]) -> Vec<Node> {
    let mut authored = Node {
        name: "authored".into(),
        part: "authored".into(),
        translation: [0.; 3],
        level: Level::Always,
        meshes: Vec::new(),
    };
    // What each entity generated, all its materials.
    let mut made: BTreeMap<&str, (Vec<&EvaluatedMesh>, Option<Far>)> = BTreeMap::new();
    for mesh in meshes.iter().filter(|m| !m.indices.is_empty()) {
        let far = match project.entities.get(&mesh.entity_id).map(|e| &e.kind) {
            Some(crate::EntityKind::Custom { kind, .. }) => crate::generate::far(kind),
            Some(kind) if !crate::generate::generated(kind) => {
                authored.meshes.push(mesh.clone());
                continue;
            }
            _ => None,
        };
        made.entry(&mesh.entity_id)
            .or_insert((Vec::new(), far))
            .0
            .push(mesh);
    }
    let made: Vec<_> = made.into_values().collect();
    // The near level is all but the patches made for the distance, the far
    // level all but those made for close up, simplified. Without a far level
    // the near one is drawn at every distance and `far` patches never.
    let reduced = parallel(&made, |(meshes, far)| {
        let without = |detail: Detail| -> Vec<&EvaluatedMesh> {
            meshes
                .iter()
                .copied()
                .filter(|m| m.detail != detail)
                .collect()
        };
        let near = reduce(&without(Detail::Far), CLEAN_M, 0.);
        let distant = far
            .map(|far| reduce(&without(Detail::Near), far.error_m, far.smallest_m))
            .unwrap_or_default();
        (near, distant)
    });
    // Meshes without levels are joined by material in the cell of their
    // entity's middle. An entity with levels is two nodes of its own at its
    // middle, so the distance a game measures is to it.
    // By cell, then by material and whether it is solid.
    type Cell = BTreeMap<(Option<String>, bool), EvaluatedMesh>;
    let mut cells: BTreeMap<(i64, i64), Cell> = BTreeMap::new();
    let mut nodes = Vec::new();
    if !authored.meshes.is_empty() {
        nodes.push(authored);
    }
    for ((meshes, far), (near, distant)) in made.iter().zip(reduced) {
        let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
        for p in meshes.iter().flat_map(|m| &m.positions) {
            for a in 0..3 {
                lo[a] = lo[a].min(p[a]);
                hi[a] = hi[a].max(p[a]);
            }
        }
        let middle: [f32; 3] = std::array::from_fn(|a| (lo[a] + hi[a]) / 2.);
        let Some(far) = far else {
            let [x, z] = [middle[0], middle[2]].map(|v| (v / CELL).floor() as i64);
            let at = [(x as f32 + 0.5) * CELL, 0., (z as f32 + 0.5) * CELL];
            for out in near {
                join(cells.entry((x, z)).or_default(), out, at);
            }
            continue;
        };
        let id = &meshes[0].entity_id;
        for (level, meshes) in [
            (Level::Near(far.from_m), near),
            (Level::Far(far.from_m), distant),
        ] {
            let mut joined = BTreeMap::new();
            for out in meshes {
                join(&mut joined, out, middle);
            }
            if !joined.is_empty() {
                let name = match level {
                    Level::Far(_) => format!("{id} far"),
                    _ => format!("{id} near"),
                };
                nodes.push(Node {
                    name,
                    part: id.clone(),
                    translation: middle,
                    level,
                    meshes: joined.into_values().collect(),
                });
            }
        }
    }
    for ((x, z), meshes) in cells {
        nodes.push(Node {
            name: format!("cell {x} {z}"),
            part: format!("cell {x} {z}"),
            translation: [(x as f32 + 0.5) * CELL, 0., (z as f32 + 0.5) * CELL],
            level: Level::Always,
            meshes: meshes.into_values().collect(),
        });
    }
    nodes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drawn box: twelve projected triangles, six faces of four corners.
    fn boxed(material: &str) -> EvaluatedMesh {
        let mut d = crate::generate::draw::Drawing::default();
        let (lo, hi) = ([0., 0., 0.], [4., 3., 2.]);
        let c = |i: usize| {
            [
                if i & 1 == 1 { hi[0] } else { lo[0] },
                if i & 2 == 2 { hi[1] } else { lo[1] },
                if i & 4 == 4 { hi[2] } else { lo[2] },
            ]
        };
        for (face, toward) in [
            ([0, 1, 3, 2], [0., 0., -1.]),
            ([4, 5, 7, 6], [0., 0., 1.]),
            ([0, 2, 6, 4], [-1., 0., 0.]),
            ([1, 3, 7, 5], [1., 0., 0.]),
            ([0, 1, 5, 4], [0., -1., 0.]),
            ([2, 3, 7, 6], [0., 1., 0.]),
        ] {
            d.quad(material, face.map(c), toward);
        }
        let owner = crate::Entity::new(
            "o",
            "o",
            crate::EntityKind::Marker {
                category: String::new(),
            },
        );
        let patch = d.entities(&owner, crate::Detail::All).next().unwrap();
        let crate::EntityKind::MeshPatch {
            vertices,
            indices,
            uvs,
            ..
        } = patch.kind
        else {
            unreachable!()
        };
        EvaluatedMesh {
            entity_id: "o".into(),
            normals: indices
                .as_chunks::<3>()
                .0
                .iter()
                .flat_map(|t| {
                    let n = normal([0, 1, 2].map(|i| vertices[t[i] as usize]));
                    let l = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                    [n.map(|v| v / l); 3]
                })
                .collect(),
            positions: indices.iter().map(|&i| vertices[i as usize]).collect(),
            uvs: indices.iter().map(|&i| uvs[i as usize]).collect(),
            indices: (0..indices.len() as u32).collect(),
            material: Some(material.into()),
            natural_tile: true,
            detail: crate::Detail::All,
        }
    }

    #[test]
    fn a_split_face_is_drawn_whole_with_the_same_uvs() {
        let mut mesh = boxed("#808080");
        // Split the top into four by adding its middle.
        let top: Vec<usize> = (0..mesh.indices.len() / 3)
            .filter(|&t| mesh.normals[t * 3][1] > 0.5)
            .collect();
        assert_eq!(top.len(), 2);
        let before = mesh.indices.len() / 3;
        let mid = [2., 3., 1.];
        let mut more = Vec::new();
        for &t in &top {
            let p = [0, 1, 2].map(|i| mesh.positions[t * 3 + i]);
            for k in 0..3 {
                let (a, b) = (p[k], p[(k + 1) % 3]);
                if a[0] == b[0] || a[2] == b[2] {
                    more.push([a, b, mid]);
                }
            }
        }
        for t in top.iter().rev() {
            for _ in 0..3 {
                mesh.positions.remove(t * 3);
                mesh.normals.remove(t * 3);
                mesh.uvs.remove(t * 3);
            }
        }
        for p in more {
            mesh.positions.extend(p);
            mesh.normals.extend([[0., 1., 0.]; 3]);
            mesh.uvs.extend(projected(p));
        }
        mesh.indices = (0..mesh.positions.len() as u32).collect();
        assert!(mesh.indices.len() / 3 > before);
        let out = reduce(&[&mesh], CLEAN_M, 0.).remove(0);
        assert_eq!(out.indices.len() / 3, 12);
        for t in 0..12 {
            let p = [0, 1, 2].map(|i| out.positions[t * 3 + i]);
            let uv = [0, 1, 2].map(|i| out.uvs[t * 3 + i]);
            assert!(close(&projected(p), &uv));
            let n = normal(p);
            let given = out.normals[t * 3];
            assert!(n[0] * given[0] + n[1] * given[1] + n[2] * given[2] > 0.);
        }
    }

    /// A flat strip of `quads` squares along X, textured by `uv`.
    fn strip(quads: usize, uv: impl Fn([f32; 3]) -> [f32; 2]) -> EvaluatedMesh {
        let mut mesh = empty_like(&boxed("#808080"));
        for q in 0..quads {
            let x = q as f32;
            let p = [[x, 0., 0.], [x, 0., 1.], [x + 1., 0., 0.], [x + 1., 0., 1.]];
            for t in [[0, 1, 2], [2, 1, 3]] {
                let base = mesh.positions.len() as u32;
                for i in t {
                    mesh.positions.push(p[i]);
                    mesh.normals.push([0., 1., 0.]);
                    mesh.uvs.push(uv(p[i]));
                }
                mesh.indices.extend([base, base + 1, base + 2]);
            }
        }
        mesh
    }

    #[test]
    fn triangles_with_their_own_uvs_simplify_and_keep_their_texture() {
        // Not the projection: stretched and moved along the strip.
        let map = |p: [f32; 3]| [0.5 * p[0] + 0.3, 2. * p[2] - 1.];
        let out = reduce(&[&strip(10, map)], CLEAN_M, 0.).remove(0);
        assert_eq!(
            out.indices.len() / 3,
            2,
            "a flat strip with one map is two triangles"
        );
        for (p, uv) in out.positions.iter().zip(&out.uvs) {
            let want = map(*p);
            assert!((uv[0] - want[0]).abs() < 1e-4 && (uv[1] - want[1]).abs() < 1e-4);
        }
    }

    #[test]
    fn where_two_maps_meet_stays_and_each_keeps_its_own() {
        // u runs one way on the first half, the other way on the second.
        let map = |p: [f32; 3]| {
            if p[0] <= 5. {
                [p[0], p[2]]
            } else {
                [10. - p[0], p[2]]
            }
        };
        let mesh = strip(10, map);
        let out = reduce(&[&mesh], CLEAN_M, 0.).remove(0);
        assert_eq!(out.indices.len() / 3, 4, "two halves of two triangles");
        for t in out.indices.as_chunks::<3>().0 {
            let p = t.map(|i| out.positions[i as usize]);
            let uv = t.map(|i| out.uvs[i as usize]);
            let second = p.iter().any(|v| v[0] > 5.001);
            for (v, got) in p.iter().zip(uv) {
                let want = if second {
                    [10. - v[0], v[2]]
                } else {
                    [v[0], v[2]]
                };
                assert!((got[0] - want[0]).abs() < 1e-4, "{got:?} at {v:?}");
            }
        }
    }

    #[test]
    fn far_levels_drop_small_pieces() {
        let mesh = boxed("#808080");
        assert_eq!(reduce(&[&mesh], 0.5, 10.)[0].indices.len(), 0);
        assert_eq!(reduce(&[&mesh], 0.001, 1.)[0].indices.len(), 36);
    }
}
