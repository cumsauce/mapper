//! Repeated pieces stored once. The copies a prefab placement makes (lowered
//! IDs `PLACEMENT/MEMBER`) are found again in the evaluated geometry; copies
//! whose triangles agree in the frame of their first member become one glTF
//! mesh that plain nodes draw, each turned and moved into place. Core glTF
//! only: every viewer reads it, and Bevy shares the mesh asset between the
//! nodes and batches them. Pieces too small to be worth a node each stay
//! joined into their cell, and the number of copy nodes is capped.
use super::levels::{self, Level};
use crate::{
    Detail, EntityKind, Project, Transform, geometry::EvaluatedMesh, geometry::transformed,
    plugin::Far,
};
use std::collections::{BTreeMap, HashMap};
use std::hash::{Hash, Hasher};

/// Corners (and UVs) of two copies agree to this many meters.
const SAME_M: f32 = 1e-3;
/// Normals of two copies agree to this much.
const SAME_NORMAL: f32 = 2e-3;
/// A piece is drawn as copies only with at least this many triangles; a
/// smaller one (a lone box) costs less joined into its cell than as a node.
/// Bevy draws copies of one mesh and material in one batch, so a small prop
/// (a lamp, a bench, a car) is worth sharing.
pub(super) const FEWEST_TRIANGLES: usize = 12;
/// At most this many copy nodes in one export; the pieces that save the most
/// triangles go first, the rest are joined into their cells.
pub(super) const MOST_NODES: usize = 16_384;
/// Different shapes with one signature compared before a copy counts as its own.
const MOST_SHAPES: usize = 16;

/// Where one copy is: its node's translation and rotation (quaternion
/// `[x, y, z, w]`).
pub(super) struct Frame {
    pub name: String,
    pub translation: [f32; 3],
    pub rotation: [f32; 4],
}

/// A piece drawn once per frame.
pub(super) struct Copies {
    /// The first copy's placement ID.
    pub name: String,
    /// The level of detail its owner's kind declares.
    pub far: Option<Far>,
    /// Its triangles in each frame, a mesh per member, material and detail.
    pub meshes: Vec<EvaluatedMesh>,
    pub frames: Vec<Frame>,
}

/// The evaluated map, for drawing.
pub(super) struct Drawn {
    /// Everything, a mesh per authored entity, material and detail (what
    /// [`crate::geometry::evaluate_levels`] gives). Empty when [`drawn`] was
    /// not asked for it and there are copies.
    pub all: Vec<EvaluatedMesh>,
    /// The same without the copies, when there are copies.
    rest: Option<Vec<EvaluatedMesh>>,
    pub copies: Vec<Copies>,
}

impl Drawn {
    /// What is drawn as it is, besides the copies.
    pub fn meshes(&self) -> &[EvaluatedMesh] {
        self.rest.as_deref().unwrap_or(&self.all)
    }
}

/// Evaluates `lowered` (the map `authored` lowers to) and finds its copies.
/// `whole` also keeps everything with the copies in place ([`Drawn::all`]),
/// which collision reads and a viewer does not: a second copy of the map.
pub(super) fn drawn(authored: &Project, lowered: &Project, whole: bool) -> Result<Drawn, String> {
    let evaluate = |p: &Project| {
        crate::geometry::evaluate_levels(p, true)
            .map(|scene| scene.meshes)
            .map_err(|e| e.to_string())
    };
    let plain = |all: Vec<EvaluatedMesh>| Drawn {
        all,
        rest: None,
        copies: Vec::new(),
    };
    if std::ptr::eq(authored, lowered) {
        return evaluate(authored).map(plain);
    }
    // What the lowered map refuses on its own, the map as authored may not.
    let Ok(each) = evaluate(lowered) else {
        return evaluate(authored).map(plain);
    };
    let (copies, used) = find(authored, lowered, &each);
    if copies.is_empty() {
        return Ok(plain(gather(each, authored)));
    }
    if !whole {
        let rest = each
            .into_iter()
            .zip(&used)
            .filter(|(_, used)| !**used)
            .map(|(mesh, _)| mesh)
            .collect();
        return Ok(Drawn {
            all: Vec::new(),
            rest: Some(gather(rest, authored)),
            copies,
        });
    }
    let rest = each
        .iter()
        .zip(&used)
        .filter(|(_, used)| !**used)
        .map(|(mesh, _)| mesh.clone())
        .collect();
    Ok(Drawn {
        rest: Some(gather(rest, authored)),
        all: gather(each, authored),
        copies,
    })
}

/// What `geometry::evaluate_levels` does with the lowered meshes: those of
/// generated entities named after the authored one and joined by material.
fn gather(meshes: Vec<EvaluatedMesh>, authored: &Project) -> Vec<EvaluatedMesh> {
    let mut joined: BTreeMap<(String, Option<String>, bool, Detail), EvaluatedMesh> =
        BTreeMap::new();
    let mut kept = Vec::new();
    for mut mesh in meshes {
        if authored.entities.contains_key(&mesh.entity_id) {
            kept.push(mesh);
            continue;
        }
        mesh.entity_id = crate::instance::owner(&mesh.entity_id).to_owned();
        let key = (
            mesh.entity_id.clone(),
            mesh.material.clone(),
            mesh.natural_tile,
            mesh.detail,
        );
        match joined.get_mut(&key) {
            Some(into) => into.append(mesh),
            None => {
                joined.insert(key, mesh);
            }
        }
    }
    kept.extend(joined.into_values());
    kept.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
    kept
}

/// One shape and every copy of it found so far.
struct Shape {
    name: String,
    far: Option<Far>,
    meshes: Vec<EvaluatedMesh>,
    frames: Vec<Frame>,
    /// Each copy's meshes, as indices into the evaluated ones.
    members: Vec<Vec<usize>>,
    triangles: usize,
}

/// The copies worth drawing as such, and which of `each` they draw.
fn find(authored: &Project, lowered: &Project, each: &[EvaluatedMesh]) -> (Vec<Copies>, Vec<bool>) {
    let mut groups: BTreeMap<&str, Vec<usize>> = BTreeMap::new();
    for (i, mesh) in each.iter().enumerate() {
        if mesh.indices.is_empty() || authored.entities.contains_key(&mesh.entity_id) {
            continue;
        }
        if let Some((copy, _)) = mesh.entity_id.rsplit_once('/') {
            groups.entry(copy).or_default().push(i);
        }
    }
    let member = |i: usize| each[i].entity_id.rsplit_once('/').map_or("", |(_, m)| m);
    // Each copy in the frame of its first member, with a hash of its shape:
    // the copies do not depend on each other, so every core takes some.
    let groups: Vec<(&str, Vec<usize>)> = groups.into_iter().collect();
    let framed = crate::parallel::map(&groups, |(copy, members)| {
        let mut members = members.clone();
        members.sort_by(|&a, &b| {
            let (x, y) = (&each[a], &each[b]);
            (member(a), &x.material, x.natural_tile, x.detail).cmp(&(
                member(b),
                &y.material,
                y.natural_tile,
                y.detail,
            ))
        });
        // The frame of the first member: the same member in every copy.
        let entity = lowered.entities.get(&each[members[0]].entity_id)?;
        let (rotation, turn) = frame(&entity.transform);
        let at = entity.transform.translation;
        let local: Vec<EvaluatedMesh> = members
            .iter()
            .map(|&i| into_frame(&each[i], &turn, at))
            .collect();
        let far = match authored
            .entities
            .get(crate::instance::owner(copy))
            .map(|e| &e.kind)
        {
            Some(EntityKind::Custom { kind, .. }) => crate::generate::far(kind),
            _ => None,
        };
        let mut hasher = std::hash::DefaultHasher::new();
        for (&i, mesh) in members.iter().zip(&local) {
            member(i).hash(&mut hasher);
            mesh.material.hash(&mut hasher);
            mesh.natural_tile.hash(&mut hasher);
            mesh.detail.hash(&mut hasher);
            mesh.indices.hash(&mut hasher);
            mesh.positions.len().hash(&mut hasher);
        }
        let placed = Frame {
            name: (*copy).to_owned(),
            translation: at,
            rotation,
        };
        Some((members, local, far, hasher.finish(), placed))
    });
    let mut shapes: Vec<Shape> = Vec::new();
    let mut by_signature: HashMap<u64, Vec<usize>> = HashMap::new();
    for ((copy, _), framed) in groups.iter().zip(framed) {
        let Some((members, local, far, signature, placed)) = framed else {
            continue;
        };
        let known = by_signature.entry(signature).or_default();
        let found = known
            .iter()
            .copied()
            .take(MOST_SHAPES)
            .find(|&s| shapes[s].far == far && same(&shapes[s].meshes, &local));
        match found {
            Some(s) => {
                shapes[s].frames.push(placed);
                shapes[s].members.push(members);
            }
            None => {
                known.push(shapes.len());
                shapes.push(Shape {
                    name: (*copy).to_owned(),
                    far,
                    triangles: local.iter().map(|m| m.indices.len() / 3).sum(),
                    meshes: local,
                    frames: vec![placed],
                    members: vec![members],
                });
            }
        }
    }
    // The pieces that save the most first, while nodes are left.
    let mut order: Vec<usize> = (0..shapes.len())
        .filter(|&s| shapes[s].frames.len() >= 2 && shapes[s].triangles >= FEWEST_TRIANGLES)
        .collect();
    order.sort_by_key(|&s| {
        (
            std::cmp::Reverse(shapes[s].triangles * (shapes[s].frames.len() - 1)),
            s,
        )
    });
    let mut chosen = vec![false; shapes.len()];
    let mut nodes = 0;
    for s in order {
        let cost = shapes[s].frames.len() * if shapes[s].far.is_some() { 2 } else { 1 };
        if nodes + cost <= MOST_NODES {
            nodes += cost;
            chosen[s] = true;
        }
    }
    let mut used = vec![false; each.len()];
    let mut copies = Vec::new();
    for (shape, chosen) in shapes.into_iter().zip(chosen) {
        if !chosen {
            continue;
        }
        for &i in shape.members.iter().flatten() {
            used[i] = true;
        }
        copies.push(Copies {
            name: shape.name,
            far: shape.far,
            meshes: shape.meshes,
            frames: shape.frames,
        });
    }
    (copies, used)
}

/// What each piece draws at which distances, in its own frame: the near level
/// cleaned as generated meshes are, and with a far level, that simplified.
pub(super) fn shapes(copies: &[Copies]) -> Vec<Vec<(Level, Vec<EvaluatedMesh>)>> {
    levels::parallel(copies, |piece| {
        let level = |without: Detail, error: f32, smallest: f32| -> Vec<EvaluatedMesh> {
            let meshes: Vec<&EvaluatedMesh> = piece
                .meshes
                .iter()
                .filter(|m| m.detail != without)
                .collect();
            if meshes.is_empty() {
                return Vec::new();
            }
            let mut by = BTreeMap::new();
            for mesh in levels::reduce(&meshes, error, smallest) {
                levels::join(&mut by, &mesh, [0.; 3]);
            }
            by.into_values().collect()
        };
        let near = level(Detail::Far, levels::CLEAN_M, 0.);
        match piece.far {
            None => vec![(Level::Always, near)],
            Some(far) => vec![
                (Level::Near(far.from_m), near),
                (
                    Level::Far(far.from_m),
                    level(Detail::Near, far.error_m, far.smallest_m),
                ),
            ],
        }
    })
}

/// Materials drawn without a texture, whose UVs nothing reads.
fn untextured(material: &Option<String>) -> bool {
    material
        .as_deref()
        .is_none_or(|m| m.starts_with('#') || m.starts_with("glow:"))
}

/// Whether two copies' meshes, each in its own frame, are the same.
fn same(a: &[EvaluatedMesh], b: &[EvaluatedMesh]) -> bool {
    let near = |x: &[f32], y: &[f32], by: f32| {
        x.len() == y.len() && x.iter().zip(y).all(|(p, q)| (p - q).abs() <= by)
    };
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            a.material == b.material
                && a.natural_tile == b.natural_tile
                && a.detail == b.detail
                && a.indices == b.indices
                && near(
                    a.positions.as_flattened(),
                    b.positions.as_flattened(),
                    SAME_M,
                )
                && near(
                    a.normals.as_flattened(),
                    b.normals.as_flattened(),
                    SAME_NORMAL,
                )
                && (untextured(&a.material)
                    || near(a.uvs.as_flattened(), b.uvs.as_flattened(), SAME_M))
        })
}

/// A transform's turn, without its scale, as a unit quaternion `[x, y, z, w]`
/// and the matrix (columns) it makes.
fn frame(t: &Transform) -> ([f32; 4], [[f64; 3]; 3]) {
    let turn = Transform {
        rotation: t.rotation,
        ..Transform::default()
    };
    let columns =
        [[1., 0., 0.], [0., 1., 0.], [0., 0., 1.]].map(|a| transformed(a, &turn).map(f64::from));
    let q = quaternion(columns);
    (q.map(|v| v as f32), matrix(q))
}

/// The unit quaternion nearest a rotation matrix given by its columns.
fn quaternion(c: [[f64; 3]; 3]) -> [f64; 4] {
    let m = |row: usize, col: usize| c[col][row];
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let q = if trace > 0. {
        let s = (trace + 1.).sqrt() * 2.;
        [
            (m(2, 1) - m(1, 2)) / s,
            (m(0, 2) - m(2, 0)) / s,
            (m(1, 0) - m(0, 1)) / s,
            0.25 * s,
        ]
    } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
        let s = (1. + m(0, 0) - m(1, 1) - m(2, 2)).sqrt() * 2.;
        [
            0.25 * s,
            (m(0, 1) + m(1, 0)) / s,
            (m(0, 2) + m(2, 0)) / s,
            (m(2, 1) - m(1, 2)) / s,
        ]
    } else if m(1, 1) > m(2, 2) {
        let s = (1. + m(1, 1) - m(0, 0) - m(2, 2)).sqrt() * 2.;
        [
            (m(0, 1) + m(1, 0)) / s,
            0.25 * s,
            (m(1, 2) + m(2, 1)) / s,
            (m(0, 2) - m(2, 0)) / s,
        ]
    } else {
        let s = (1. + m(2, 2) - m(0, 0) - m(1, 1)).sqrt() * 2.;
        [
            (m(0, 2) + m(2, 0)) / s,
            (m(1, 2) + m(2, 1)) / s,
            0.25 * s,
            (m(1, 0) - m(0, 1)) / s,
        ]
    };
    let length = q.iter().map(|v| v * v).sum::<f64>().sqrt();
    q.map(|v| v / length)
}

/// The rotation matrix (columns) of a unit quaternion.
fn matrix([x, y, z, w]: [f64; 4]) -> [[f64; 3]; 3] {
    [
        [
            1. - 2. * (y * y + z * z),
            2. * (x * y + z * w),
            2. * (x * z - y * w),
        ],
        [
            2. * (x * y - z * w),
            1. - 2. * (x * x + z * z),
            2. * (y * z + x * w),
        ],
        [
            2. * (x * z + y * w),
            2. * (y * z - x * w),
            1. - 2. * (x * x + y * y),
        ],
    ]
}

/// `mesh` moved by `-at` and turned back by `turn`, named after its owner.
fn into_frame(mesh: &EvaluatedMesh, turn: &[[f64; 3]; 3], at: [f32; 3]) -> EvaluatedMesh {
    let back = |v: [f32; 3], from: [f32; 3]| -> [f32; 3] {
        let d: [f64; 3] = std::array::from_fn(|i| v[i] as f64 - from[i] as f64);
        std::array::from_fn(|c| (turn[c][0] * d[0] + turn[c][1] * d[1] + turn[c][2] * d[2]) as f32)
    };
    EvaluatedMesh {
        entity_id: crate::instance::owner(&mesh.entity_id).to_owned(),
        positions: mesh.positions.iter().map(|&p| back(p, at)).collect(),
        normals: mesh.normals.iter().map(|&n| back(n, [0.; 3])).collect(),
        uvs: mesh.uvs.clone(),
        indices: mesh.indices.clone(),
        material: mesh.material.clone(),
        natural_tile: mesh.natural_tile,
        detail: mesh.detail,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    /// A bumpy 4 m square, `#808080`, that no cleaning can thin: heights
    /// with no straight runs, 128 triangles.
    fn kit() -> crate::Entity {
        let n = 9;
        let mut vertices = Vec::new();
        for z in 0..n {
            for x in 0..n {
                let y = ((x * 7 + z * 13 + x * z * 5) % 11) as f32 * 0.07;
                vertices.push([x as f32 * 0.5, y, z as f32 * 0.5]);
            }
        }
        let mut indices: Vec<u32> = Vec::new();
        for z in 0..n - 1 {
            for x in 0..n - 1 {
                let (i, n) = ((z * n + x) as u32, n as u32);
                indices.extend([i, i + n, i + 1, i + 1, i + n, i + n + 1]);
            }
        }
        let mut patch = crate::Entity::new(
            "bumps",
            "bumps",
            EntityKind::MeshPatch {
                vertices,
                indices,
                uvs: vec![],
                material: Some("#808080".into()),
                uvs_in_meters: Default::default(),
                detail: Default::default(),
            },
        );
        patch.group = Some("kit".into());
        patch.transform.translation = [-50., 0., -50.];
        patch
    }

    /// The kit and 200 instances of it, turned every which way.
    fn two_hundred() -> Project {
        let mut p = Project::new("copies");
        let master = kit();
        p.entities.insert(master.id.clone(), master);
        for k in 0..200 {
            let mut copy = crate::Entity::new(
                format!("copy{k}"),
                format!("copy {k}"),
                EntityKind::Instance {
                    prefab: "kit".into(),
                    pivot: None,
                },
            );
            copy.transform.translation = [(k % 20) as f32 * 10., 0., (k / 20) as f32 * 10.];
            copy.transform.rotation = [
                0.1 * (k % 3) as f32,
                k as f32 * 0.37,
                -0.05 * (k % 2) as f32,
            ];
            p.entities.insert(copy.id.clone(), copy);
        }
        p
    }

    fn chunks(glb: &[u8]) -> (Value, Vec<u8>) {
        let n = u32::from_le_bytes(glb[12..16].try_into().unwrap()) as usize;
        let json = serde_json::from_slice(&glb[20..20 + n]).unwrap();
        (json, glb[20 + n + 8..].to_vec())
    }

    type Triangle = [[f32; 3]; 3];

    fn accessor<'a>(json: &'a Value, i: &Value) -> &'a Value {
        &json["accessors"][i.as_u64().unwrap() as usize]
    }

    fn bytes<'a>(json: &Value, bin: &'a [u8], accessor: &Value) -> &'a [u8] {
        let view = &json["bufferViews"][accessor["bufferView"].as_u64().unwrap() as usize];
        let start = view["byteOffset"].as_u64().unwrap_or(0) as usize;
        &bin[start..start + view["byteLength"].as_u64().unwrap() as usize]
    }

    fn numbers(v: &Value, or: &[f32]) -> Vec<f32> {
        v.as_array().map_or_else(
            || or.to_vec(),
            |a| a.iter().map(|x| x.as_f64().unwrap() as f32).collect(),
        )
    }

    fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
        [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]
    }

    /// Every triangle the scene draws, in world space.
    fn soup(json: &Value, bin: &[u8]) -> Vec<Triangle> {
        let mut out = Vec::new();
        for node in json["scenes"][0]["nodes"].as_array().unwrap() {
            let node = &json["nodes"][node.as_u64().unwrap() as usize];
            assert!(node["scale"].is_null());
            let t = numbers(&node["translation"], &[0., 0., 0.]);
            let q = numbers(&node["rotation"], &[0., 0., 0., 1.]);
            // v + 2w(u x v) + 2u x (u x v)
            let place = |v: [f32; 3]| -> [f32; 3] {
                let u = [q[0], q[1], q[2]];
                let uv = cross(u, v);
                let uuv = cross(u, uv);
                std::array::from_fn(|i| v[i] + 2. * q[3] * uv[i] + 2. * uuv[i] + t[i])
            };
            let mesh = &json["meshes"][node["mesh"].as_u64().unwrap() as usize];
            for primitive in mesh["primitives"].as_array().unwrap() {
                let at = accessor(json, &primitive["attributes"]["POSITION"]);
                let positions: Vec<[f32; 3]> = bytes(json, bin, at)
                    .as_chunks::<12>()
                    .0
                    .iter()
                    .map(|c| {
                        std::array::from_fn(|i| {
                            f32::from_le_bytes(c[i * 4..i * 4 + 4].try_into().unwrap())
                        })
                    })
                    .collect();
                let at = accessor(json, &primitive["indices"]);
                let raw = bytes(json, bin, at);
                let indices: Vec<usize> = if at["componentType"] == 5123 {
                    raw.as_chunks::<2>()
                        .0
                        .iter()
                        .map(|c| u16::from_le_bytes(*c) as usize)
                        .collect()
                } else {
                    raw.as_chunks::<4>()
                        .0
                        .iter()
                        .map(|c| u32::from_le_bytes(*c) as usize)
                        .collect()
                };
                for t in indices.as_chunks::<3>().0.iter() {
                    out.push([0, 1, 2].map(|k| place(positions[t[k]])));
                }
            }
        }
        out
    }

    /// Whether two triangles are the same, corners in the same turn.
    fn close(a: &Triangle, b: &Triangle) -> bool {
        (0..3).any(|r| (0..3).all(|k| (0..3).all(|i| (a[k][i] - b[(k + r) % 3][i]).abs() < 1e-4)))
    }

    fn lowest(t: &Triangle) -> f32 {
        t.iter().map(|p| p[0]).fold(f32::INFINITY, f32::min)
    }

    #[test]
    fn copies_of_a_prefab_are_stored_once_and_drawn_where_they_were() {
        let project = two_hundred();
        let (lowered, _) = crate::generate::lower(&project);
        let drawn = drawn(&project, lowered.as_ref(), true).unwrap();
        assert_eq!(drawn.copies.len(), 1);
        assert_eq!(drawn.copies[0].frames.len(), 200);
        let root = std::env::temp_dir();
        let before = super::super::glb::encode_glb(&project, &drawn.all, &[], &root, false)
            .unwrap()
            .0;
        let after =
            super::super::glb::encode_glb(&project, drawn.meshes(), &drawn.copies, &root, false)
                .unwrap()
                .0;
        let (bj, bb) = chunks(&before);
        let (aj, ab) = chunks(&after);
        // The kit itself and one shared copy, against 201.
        assert!(
            ab.len() * 201 < bb.len() * 4,
            "{} bytes of geometry, was {}",
            ab.len(),
            bb.len()
        );
        assert_eq!(aj["meshes"].as_array().unwrap().len(), 2);
        // Scene 0 draws the map: the kit and 200 copies. Then a scene for
        // the kit's part and one for the piece, each at its own origin.
        assert_eq!(aj["scenes"][0]["nodes"].as_array().unwrap().len(), 201);
        assert_eq!(aj["scenes"].as_array().unwrap().len(), 3);
        assert_eq!(aj["nodes"].as_array().unwrap().len(), 203);
        let piece = &aj["nodes"][aj["scenes"][2]["nodes"][0].as_u64().unwrap() as usize];
        assert!(piece["translation"].is_null() && piece["rotation"].is_null());
        assert_eq!(aj["accessors"].as_array().unwrap().len(), 8);
        let old = soup(&bj, &bb);
        let mut new = soup(&aj, &ab);
        assert_eq!(old.len(), 201 * 128);
        assert_eq!(old.len(), new.len());
        new.sort_by(|a, b| lowest(a).total_cmp(&lowest(b)));
        let mut used = vec![false; new.len()];
        for t in &old {
            let x = lowest(t);
            let start = new.partition_point(|u| lowest(u) < x - 1e-4);
            let found = (start..new.len())
                .take_while(|&k| lowest(&new[k]) <= x + 1e-4)
                .find(|&k| !used[k] && close(t, &new[k]));
            let k = found.unwrap_or_else(|| panic!("no instanced triangle matches {t:?}"));
            used[k] = true;
        }
    }

    #[test]
    fn small_pieces_and_single_copies_stay_joined() {
        let mut project = two_hundred();
        // Two copies only, of a piece under the threshold, are not worth it.
        project
            .entities
            .retain(|id, _| id == "bumps" || id == "copy0" || id == "copy1");
        if let EntityKind::MeshPatch { indices, .. } =
            &mut project.entities.get_mut("bumps").unwrap().kind
        {
            indices.truncate(3 * (FEWEST_TRIANGLES - 1));
        }
        let (lowered, _) = crate::generate::lower(&project);
        let drawn = drawn(&project, lowered.as_ref(), true).unwrap();
        assert!(drawn.copies.is_empty());
        assert_eq!(drawn.meshes().len(), drawn.all.len());
    }

    #[test]
    fn quaternions_turn_as_the_euler_angles_do() {
        let t = Transform {
            rotation: [0.4, -1.3, 2.2],
            ..Transform::default()
        };
        let (q, m) = frame(&t);
        let p = [0.3, -0.8, 0.6];
        let want = transformed(p, &t);
        let got: [f64; 3] = std::array::from_fn(|r| (0..3).map(|c| m[c][r] * p[c] as f64).sum());
        let length = q.iter().map(|v| v * v).sum::<f32>();
        assert!((length - 1.).abs() < 1e-5);
        for i in 0..3 {
            assert!((want[i] as f64 - got[i]).abs() < 1e-5, "{want:?} {got:?}");
        }
    }
}
