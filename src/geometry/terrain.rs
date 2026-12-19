//! A terrain's drawn mesh. Building it visits every cell of every level,
//! which for a large refined terrain takes seconds, and most edits leave the
//! terrain alone: the last meshes built are kept, by what they were built
//! from, so only an edit to the terrain itself builds one again.
use super::{EvaluatedMesh, Placing, sub};
use crate::{Entity, Transform, heightfield::Field};
use std::{
    hash::{Hash, Hasher},
    sync::{Arc, LazyLock, Mutex},
};

/// The kept meshes may hold this many bytes together; the one used last
/// stays whatever its size.
const KEEP_BYTES: usize = 384 << 20;

/// A mesh without the entity it is of.
struct Built {
    positions: Vec<[f32; 3]>,
    normals: Vec<[f32; 3]>,
    uvs: Vec<[f32; 2]>,
    indices: Vec<u32>,
}

impl Built {
    fn bytes(&self) -> usize {
        self.positions.len() * 12
            + self.normals.len() * 12
            + self.uvs.len() * 8
            + self.indices.len() * 4
    }
}

#[derive(Default)]
struct Kept {
    turn: u64,
    /// Key, when last used, the mesh.
    by: Vec<(u64, u64, Arc<Built>)>,
}

static KEPT: LazyLock<Mutex<Kept>> = LazyLock::new(Mutex::default);

/// What the mesh is built from: the heights and where the terrain stands.
fn key(field: &Field, t: &Transform) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    field.hash_into(&mut h);
    for v in t.translation.iter().chain(&t.rotation).chain(&t.scale) {
        v.to_bits().hash(&mut h);
    }
    h.finish()
}

/// The mesh of terrain `e`, whose heights are `field`, in the world.
pub(super) fn mesh(e: &Entity, field: Field, material: &Option<String>) -> EvaluatedMesh {
    let key = key(&field, &e.transform);
    let found = {
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        kept.turn += 1;
        let now = kept.turn;
        kept.by.iter_mut().find(|(k, ..)| *k == key).map(|entry| {
            entry.1 = now;
            entry.2.clone()
        })
    };
    let built = found.unwrap_or_else(|| {
        let built = Arc::new(build(field, &e.transform));
        let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
        kept.turn += 1;
        let now = kept.turn;
        kept.by.push((key, now, built.clone()));
        // The longest unused go first, while the rest are over the budget.
        kept.by.sort_by_key(|(_, used, _)| std::cmp::Reverse(*used));
        let mut held = 0;
        kept.by.retain(|(_, used, built)| {
            held += built.bytes();
            *used == now || held <= KEEP_BYTES
        });
        built
    });
    let mut mesh = EvaluatedMesh::new(e, material);
    mesh.natural_tile = true;
    mesh.positions.clone_from(&built.positions);
    mesh.normals.clone_from(&built.normals);
    mesh.uvs.clone_from(&built.uvs);
    mesh.indices.clone_from(&built.indices);
    mesh
}

fn build(field: Field, t: &Transform) -> Built {
    let drawn = field.mesh();
    let mut mesh = Built {
        positions: Vec::with_capacity(drawn.positions.len()),
        normals: Vec::with_capacity(drawn.positions.len()),
        uvs: Vec::with_capacity(drawn.positions.len()),
        indices: Vec::with_capacity(drawn.indices.len()),
    };
    let placing = Placing::of(t);
    let turning = Placing::of(&Transform {
        translation: [0.; 3],
        rotation: t.rotation,
        scale: [1.; 3],
    });
    let origin = placing.at([0.; 3]);
    let mirrored = t.scale.iter().product::<f32>() < 0.0;
    let up = sub(placing.at([0., 1., 0.]), origin);
    for (p, slope) in drawn.positions.iter().zip(&drawn.slopes) {
        mesh.positions.push(placing.at(*p));
        mesh.uvs.push([p[0], p[2]]);
        // Normals turn with the terrain and stretch against its scale.
        let n = sub(
            turning.at([
                slope[0] / t.scale[0],
                slope[1] / t.scale[1],
                slope[2] / t.scale[2],
            ]),
            [0.; 3],
        );
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
        let sign = if n[0] * up[0] + n[1] * up[1] + n[2] * up[2] < 0. {
            -1.
        } else {
            1.
        };
        mesh.normals
            .push([sign * n[0] / len, sign * n[1] / len, sign * n[2] / len]);
    }
    for tri in drawn.indices.chunks(3) {
        if mirrored {
            mesh.indices.extend([tri[0], tri[2], tri[1]]);
        } else {
            mesh.indices.extend_from_slice(tri);
        }
    }
    mesh
}
