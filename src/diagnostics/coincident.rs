//! Coincident faces: triangles that face the same way, lie in one plane (to
//! within `GAP_M`) and overlap, so a renderer's depth test cannot tell which
//! is in front and draws them flickering (z-fighting). Whatever made them,
//! one of the two should move off the other or go.
use crate::{Detail, geometry::EvaluatedMesh};
use serde::Serialize;
use std::collections::HashMap;

/// Faces nearer than this to one plane count as coincident.
pub const GAP_M: f64 = 0.002;
/// Overlaps smaller than this are left out.
const MIN_AREA_M2: f64 = 0.0025;
/// Faces whose normals differ by more than about this many degrees are
/// crossing, not coincident.
const MAX_ANGLE_COS: f64 = 0.9994; // 2°
/// Plane buckets: normal and offset steps.
const NORMAL_STEP: f64 = 0.02;
const OFFSET_STEP: f64 = 0.01;
/// The in-plane grid that pairs candidates.
const CELL_M: f64 = 4.0;
const MAX_CELLS: i64 = 4096;

/// Two meshes (an entity's material each) whose faces coincide.
#[derive(Debug, Clone, Serialize)]
pub struct Coincidence {
    pub entity_a: String,
    pub material_a: Option<String>,
    pub entity_b: String,
    pub material_b: Option<String>,
    /// Overlapping area summed over the triangle pairs.
    pub area_m2: f64,
    pub triangles: usize,
    /// A point in the largest overlap.
    pub at: [f32; 3],
    /// The way the faces there face.
    pub facing: [f32; 3],
}

struct Face {
    mesh: usize,
    p: [[f64; 3]; 3],
    n: [f64; 3],
    d: f64,
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: [f64; 3]) -> [f64; 3] {
    let l = dot(a, a).sqrt().max(1e-12);
    [a[0] / l, a[1] / l, a[2] / l]
}

/// Two directions spanning the plane square to `n`.
fn basis(n: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let a = if n[1].abs() < 0.9 {
        [0., 1., 0.]
    } else {
        [1., 0., 0.]
    };
    let u = unit(cross(a, n));
    (u, cross(n, u))
}

/// Signed area of a 2D polygon.
fn area(poly: &[[f64; 2]]) -> f64 {
    let mut s = 0.;
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        s += a[0] * b[1] - a[1] * b[0];
    }
    s / 2.
}

/// The part of `subject` inside the convex counter-clockwise `clip`.
fn clip(subject: &[[f64; 2]], clip: &[[f64; 2]]) -> Vec<[f64; 2]> {
    let mut out = subject.to_vec();
    for i in 0..clip.len() {
        if out.is_empty() {
            break;
        }
        let (a, b) = (clip[i], clip[(i + 1) % clip.len()]);
        let side = |p: [f64; 2]| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
        let input = std::mem::take(&mut out);
        for k in 0..input.len() {
            let (p, q) = (input[k], input[(k + 1) % input.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0. {
                out.push(p);
            }
            if (sp >= 0.) != (sq >= 0.) {
                let t = sp / (sp - sq);
                out.push([p[0] + (q[0] - p[0]) * t, p[1] + (q[1] - p[1]) * t]);
            }
        }
    }
    out
}

/// Overlap area of two faces in `a`'s plane, and its middle, when they
/// coincide.
fn overlap(a: &Face, b: &Face) -> Option<(f64, [f64; 3])> {
    if dot(a.n, b.n) < MAX_ANGLE_COS {
        return None;
    }
    let off = |f: &Face, p: [f64; 3]| (dot(f.n, p) - f.d).abs();
    if b.p.iter().any(|&p| off(a, p) > GAP_M) && a.p.iter().any(|&p| off(b, p) > GAP_M) {
        return None;
    }
    let (u, v) = basis(a.n);
    let flat = |f: &Face| {
        let mut t: Vec<[f64; 2]> = f.p.iter().map(|&p| [dot(p, u), dot(p, v)]).collect();
        if area(&t) < 0. {
            t.reverse();
        }
        t
    };
    let (ta, tb) = (flat(a), flat(b));
    let common = clip(&ta, &tb);
    if common.len() < 3 {
        return None;
    }
    let size = area(&common).abs();
    if size < MIN_AREA_M2 {
        return None;
    }
    let c = common
        .iter()
        .fold([0., 0.], |s, p| [s[0] + p[0], s[1] + p[1]]);
    let (cu, cv) = (c[0] / common.len() as f64, c[1] / common.len() as f64);
    let w = a.d;
    let at = [
        u[0] * cu + v[0] * cv + a.n[0] * w,
        u[1] * cu + v[1] * cv + a.n[1] * w,
        u[2] * cu + v[2] * cv + a.n[2] * w,
    ];
    Some((size, at))
}

type Key = (i64, i64, i64, i64);

/// A pair of meshes' overlap so far: area, triangle pairs, the largest
/// overlap, its middle and its facing.
type Found = (f64, usize, f64, [f64; 3], [f64; 3]);

fn key(f: &Face) -> Key {
    let q = |x: f64, s: f64| (x / s).round() as i64;
    (
        q(f.n[0], NORMAL_STEP),
        q(f.n[1], NORMAL_STEP),
        q(f.n[2], NORMAL_STEP),
        q(f.d, OFFSET_STEP),
    )
}

/// The coinciding faces of one plane bucket `group` (its first `home` faces
/// from the bucket itself, the rest from neighbouring ones), per mesh pair.
fn pairs(
    faces: &[Face],
    meshes: &[EvaluatedMesh],
    group: &[usize],
    home: usize,
) -> HashMap<(usize, usize), Found> {
    let drawn_together = |a: &EvaluatedMesh, b: &EvaluatedMesh| {
        !matches!(
            (a.detail, b.detail),
            (Detail::Near, Detail::Far) | (Detail::Far, Detail::Near)
        )
    };
    let mut found: HashMap<(usize, usize), Found> = HashMap::new();
    // Pair them on a grid in the bucket's plane.
    let (u, v) = basis(faces[group[0]].n);
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    let mut boxes = Vec::with_capacity(group.len());
    let mut spans = Vec::with_capacity(group.len());
    for (slot, &i) in group.iter().enumerate() {
        let f = &faces[i];
        let (mut lo, mut hi) = ([f64::MAX; 2], [f64::MIN; 2]);
        for p in f.p {
            let q = [dot(p, u), dot(p, v)];
            for a in 0..2 {
                lo[a] = lo[a].min(q[a]);
                hi[a] = hi[a].max(q[a]);
            }
        }
        spans.push((lo, hi));
        let c = |x: f64| (x / CELL_M).floor() as i64;
        let (x0, x1, y0, y1) = (c(lo[0]), c(hi[0]), c(lo[1]), c(hi[1]));
        boxes.push((x0, y0, x1, y1));
        if (x1 - x0 + 1) * (y1 - y0 + 1) > MAX_CELLS {
            continue;
        }
        for x in x0..=x1 {
            for y in y0..=y1 {
                grid.entry((x, y)).or_default().push(slot);
            }
        }
    }
    // Boxes must overlap by more than a sliver to hold MIN_AREA_M2.
    let apart = |a: usize, b: usize| {
        let ((alo, ahi), (blo, bhi)) = (spans[a], spans[b]);
        (0..2).any(|k| ahi[k].min(bhi[k]) - alo[k].max(blo[k]) < 1e-3)
    };
    for (&(x, y), cell) in &grid {
        for (ai, &sa) in cell.iter().enumerate() {
            for &sb in &cell[ai + 1..] {
                // One of them from this bucket, so each pair of buckets is
                // looked at once.
                if sa >= home && sb >= home {
                    continue;
                }
                // Only in the first cell the two boxes share.
                let (a, b) = (boxes[sa], boxes[sb]);
                if (x, y) != (a.0.max(b.0), a.1.max(b.1)) || apart(sa, sb) {
                    continue;
                }
                let (fa, fb) = (&faces[group[sa]], &faces[group[sb]]);
                if !drawn_together(&meshes[fa.mesh], &meshes[fb.mesh]) {
                    continue;
                }
                if let Some((size, at)) = overlap(fa, fb) {
                    let pair = (fa.mesh.min(fb.mesh), fa.mesh.max(fb.mesh));
                    let e = found.entry(pair).or_insert((0., 0, 0., at, fa.n));
                    e.0 += size;
                    e.1 += 1;
                    if size > e.2 {
                        e.2 = size;
                        e.3 = at;
                        e.4 = fa.n;
                    }
                }
            }
        }
    }
    found
}

/// The last scene checked and what was found, so an audit of an unchanged
/// map does not look again.
static LAST: std::sync::Mutex<Option<(u64, Vec<Coincidence>)>> = std::sync::Mutex::new(None);

/// A fingerprint of everything the check reads.
fn fingerprint(meshes: &[EvaluatedMesh]) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    for m in meshes {
        m.entity_id.hash(&mut h);
        m.material.hash(&mut h);
        (m.detail as u8).hash(&mut h);
        m.indices.hash(&mut h);
        for p in &m.positions {
            p.map(f32::to_bits).hash(&mut h);
        }
    }
    h.finish()
}

/// Coincident faces among `meshes`, the pairs with the most overlap first.
/// An unchanged scene gives the last answer without looking again.
pub fn coincident(meshes: &[EvaluatedMesh]) -> Vec<Coincidence> {
    let print = fingerprint(meshes);
    if let Some((last, found)) = LAST.lock().ok().and_then(|l| l.clone())
        && last == print
    {
        return found;
    }
    let found = look(meshes);
    if let Ok(mut l) = LAST.lock() {
        *l = Some((print, found.clone()));
    }
    found
}

/// Coincident faces among `meshes`, the pairs with the most overlap first.
/// Patches of the near and the far level are never drawn together and are
/// not compared.
fn look(meshes: &[EvaluatedMesh]) -> Vec<Coincidence> {
    let mut faces = Vec::new();
    for (m, mesh) in meshes.iter().enumerate() {
        for t in mesh.indices.as_chunks::<3>().0 {
            let p = t.map(|i| mesh.positions[i as usize].map(f64::from));
            let n = cross(sub(p[1], p[0]), sub(p[2], p[0]));
            if dot(n, n).sqrt() / 2. < MIN_AREA_M2 {
                continue;
            }
            let n = unit(n);
            faces.push(Face {
                mesh: m,
                p,
                n,
                d: dot(n, p[0]),
            });
        }
    }
    let mut buckets: HashMap<Key, Vec<usize>> = HashMap::new();
    for (i, f) in faces.iter().enumerate() {
        buckets.entry(key(f)).or_default().push(i);
    }
    let mut keys: Vec<&Key> = buckets.keys().collect();
    keys.sort();
    // Each bucket with its neighbours that sort after it, the largest first
    // so the cores share the work evenly.
    let mut groups: Vec<(Vec<usize>, usize)> = keys
        .iter()
        .filter_map(|&k| {
            let mut group: Vec<usize> = buckets[k].clone();
            let home = group.len();
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for dz in -1..=1 {
                        for dd in -1..=1 {
                            let o = (k.0 + dx, k.1 + dy, k.2 + dz, k.3 + dd);
                            if o > *k
                                && let Some(more) = buckets.get(&o)
                            {
                                group.extend(more);
                            }
                        }
                    }
                }
            }
            (group.len() >= 2).then_some((group, home))
        })
        .collect();
    groups.sort_by_key(|(g, _)| std::cmp::Reverse(g.len()));
    let parts = crate::parallel::map(&groups, |(group, home)| pairs(&faces, meshes, group, *home));
    let mut found: HashMap<(usize, usize), Found> = HashMap::new();
    for part in parts {
        for (pair, f) in part {
            let e = found.entry(pair).or_insert((0., 0, 0., f.3, f.4));
            e.0 += f.0;
            e.1 += f.1;
            if f.2 > e.2 {
                e.2 = f.2;
                e.3 = f.3;
                e.4 = f.4;
            }
        }
    }
    let mut out: Vec<Coincidence> = found
        .into_iter()
        .map(|((a, b), (area_m2, triangles, _, at, n))| Coincidence {
            entity_a: meshes[a].entity_id.clone(),
            material_a: meshes[a].material.clone(),
            entity_b: meshes[b].entity_id.clone(),
            material_b: meshes[b].material.clone(),
            area_m2,
            triangles,
            at: at.map(|x| x as f32),
            facing: n.map(|x| x as f32),
        })
        .collect();
    out.sort_by(|a, b| b.area_m2.total_cmp(&a.area_m2));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(id: &str, y: f32, size: f32) -> EvaluatedMesh {
        EvaluatedMesh {
            entity_id: id.into(),
            positions: vec![[0., y, 0.], [size, y, 0.], [size, y, size], [0., y, size]],
            normals: vec![[0., 1., 0.]; 4],
            uvs: vec![],
            indices: vec![0, 2, 1, 0, 3, 2],
            material: None,
            detail: Detail::All,
            natural_tile: false,
        }
    }

    #[test]
    fn faces_in_one_plane_are_found_and_lifted_ones_are_not() {
        let found = coincident(&[quad("a", 0., 2.), quad("b", 0.001, 1.)]);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!((found[0].area_m2 - 1.).abs() < 1e-6, "{found:?}");
        assert!(coincident(&[quad("a", 0., 2.), quad("b", 0.01, 1.)]).is_empty());
    }

    #[test]
    fn back_to_back_faces_and_neighbours_are_not_coincident() {
        let mut flipped = quad("b", 0., 2.);
        flipped.indices = vec![0, 1, 2, 0, 2, 3];
        assert!(coincident(&[quad("a", 0., 2.), flipped]).is_empty());
        // One mesh's own neighbouring triangles share only an edge.
        assert!(coincident(&[quad("a", 0., 2.)]).is_empty());
    }

    #[test]
    fn near_and_far_levels_are_not_compared() {
        let (mut a, mut b) = (quad("a", 0., 2.), quad("a", 0., 2.));
        a.detail = Detail::Near;
        b.detail = Detail::Far;
        assert!(coincident(&[a, b]).is_empty());
    }
}
