//! A mesh under construction, one part per material, and flat polygons.
use crate::{Entity, EntityKind};
use std::collections::BTreeMap;

pub type V2 = [f32; 2];
pub type V3 = [f32; 3];

use crate::procedural::{self as paint, Sheet};
pub fn add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
pub fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
pub fn scale(a: V2, s: f32) -> V2 {
    [a[0] * s, a[1] * s]
}
pub fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
pub fn cross(a: V2, b: V2) -> f32 {
    a[0] * b[1] - a[1] * b[0]
}
pub fn length(a: V2) -> f32 {
    dot(a, a).sqrt()
}
pub fn unit(a: V2) -> V2 {
    let l = length(a);
    if l > 1e-6 { scale(a, 1. / l) } else { [1., 0.] }
}
/// To the right of a heading, seen from above with Y up.
pub fn right(d: V2) -> V2 {
    [-d[1], d[0]]
}
/// A ground point `[x, z]` at a height.
pub fn at(p: V2, y: f32) -> V3 {
    [p[0], y, p[1]]
}

#[derive(Default)]
struct Part {
    vertices: Vec<V3>,
    uvs: Vec<V2>,
    indices: Vec<u32>,
}

/// World-space triangles by material.
#[derive(Default)]
pub struct Drawing(BTreeMap<String, Part>);

impl Drawing {
    /// A triangle turned to face `toward`. UVs count meters, projected along
    /// the axis the triangle faces most.
    pub fn triangle(&mut self, material: &str, mut p: [V3; 3], toward: V3) {
        let e = |a: V3, b: V3| [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let (a, b) = (e(p[0], p[1]), e(p[0], p[2]));
        let n = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        if n.iter().map(|v| v * v).sum::<f32>() < 1e-9 {
            return;
        }
        if n[0] * toward[0] + n[1] * toward[1] + n[2] * toward[2] < 0. {
            p.swap(1, 2);
        }
        let part = self.0.entry(material.to_owned()).or_default();
        let base = part.vertices.len() as u32;
        for v in p {
            part.uvs.push(if n[1].abs() >= n[0].abs().max(n[2].abs()) {
                [v[0], v[2]]
            } else if n[0].abs() > n[2].abs() {
                [v[2], -v[1]]
            } else {
                [v[0], -v[1]]
            });
            part.vertices.push(v);
        }
        part.indices.extend([base, base + 1, base + 2]);
    }

    /// A quad with its own UVs.
    pub fn textured(&mut self, material: &str, p: [V3; 4], uvs: [V2; 4], toward: V3) {
        for corners in [[0, 1, 2], [0, 2, 3]] {
            let before = self.0.get(material).map_or(0, |part| part.uvs.len());
            self.triangle(material, corners.map(|i| p[i]), toward);
            let Some(part) = self.0.get_mut(material) else {
                continue;
            };
            // The winding may have swapped two corners.
            for n in before..part.vertices.len() {
                if let Some(i) = corners.iter().find(|&&i| p[i] == part.vertices[n]) {
                    part.uvs[n] = uvs[*i];
                }
            }
        }
    }

    /// Triangles by index: `uvs` a texture coordinate for each point,
    /// `indices` three one-based corners a triangle, each facing `toward`.
    pub fn indexed(
        &mut self,
        material: &str,
        points: &[V3],
        uvs: &[V2],
        indices: &[u32],
        toward: V3,
    ) -> Result<(), String> {
        if uvs.len() != points.len() {
            return Err("mesh needs a texture coordinate for each point".into());
        }
        if !indices.len().is_multiple_of(3) {
            return Err("mesh needs three indices a triangle".into());
        }
        if indices.iter().any(|&i| i == 0 || i as usize > points.len()) {
            return Err("mesh has an index with no point".into());
        }
        for t in indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize - 1);
            self.textured(
                material,
                [points[a], points[b], points[c], points[c]],
                [uvs[a], uvs[b], uvs[c], uvs[c]],
                toward,
            );
        }
        Ok(())
    }

    pub fn quad(&mut self, material: &str, [a, b, c, d]: [V3; 4], toward: V3) {
        self.triangle(material, [a, b, c], toward);
        self.triangle(material, [a, c, d], toward);
    }

    /// A flat polygon at height `y`, facing up. A ring that crosses itself
    /// is filled once wherever it winds round, never twice over a fold.
    pub fn floor(&mut self, material: &str, ring: &[V2], y: f32) {
        if crosses(ring) {
            let clean = crate::geom::rings::rings(&crate::geom::rings::section(&[ring.to_vec()]));
            let corners: Vec<V2> = clean.iter().flatten().copied().collect();
            let polygons: Vec<Vec<[f64; 2]>> = clean
                .iter()
                .map(|r| {
                    r.iter()
                        .map(|p| [f64::from(p[0]), f64::from(p[1])])
                        .collect()
                })
                .collect();
            for t in manifold_csg::triangulate_polygons(&polygons, 1e-9).unwrap_or_default() {
                let t = t.map(|i| at(corners[i as usize], y));
                self.triangle(material, t, [0., 1., 0.]);
            }
            return;
        }
        for t in triangulate(ring) {
            self.triangle(material, t.map(|i| at(ring[i], y)), [0., 1., 0.]);
        }
    }

    /// A vertical face under the line `a` to `b`, from `top` down to `bottom`.
    pub fn wall(&mut self, material: &str, a: V2, b: V2, [bottom, top]: [f32; 2], toward: V2) {
        self.quad(
            material,
            [at(a, bottom), at(b, bottom), at(b, top), at(a, top)],
            [toward[0], 0., toward[1]],
        );
    }

    /// Ages every part, flat and upright faces apart, except the textures
    /// already made and the materials in `clean`.
    pub fn weather(&mut self, seed: &str, amount: f32, grain: f32, clean: &[&str]) {
        if amount <= 0. && grain <= 0. {
            return;
        }
        let parts = std::mem::take(&mut self.0);
        for (material, part) in parts {
            if clean.contains(&material.as_str()) || !Sheet::accepts(&material) {
                self.0.insert(material, part);
                continue;
            }
            for t in part.indices.as_chunks::<3>().0 {
                let p = [0, 1, 2].map(|i| part.vertices[t[i] as usize]);
                let e = |k: usize| p[1][k] - p[0][k];
                let f = |k: usize| p[2][k] - p[0][k];
                let n = [
                    e(1) * f(2) - e(2) * f(1),
                    e(2) * f(0) - e(0) * f(2),
                    e(0) * f(1) - e(1) * f(0),
                ];
                let upright = n[1].abs() < n[0].hypot(n[2]);
                let mut sheet = Sheet::new(&material);
                sheet.recipe.age = amount;
                sheet.recipe.grain = grain;
                sheet.recipe.upright = upright;
                // A few looks, shared, so a city is not one material a wall.
                sheet.recipe.seed = paint::seed(seed) % 3;
                let name = sheet.material();
                let into = self.0.entry(name).or_default();
                let base = into.vertices.len() as u32;
                for i in 0..3 {
                    into.vertices.push(p[i]);
                    let uv = part.uvs[t[i] as usize];
                    into.uvs.push(uv);
                }
                into.indices.extend([base, base + 1, base + 2]);
            }
        }
    }

    /// The parts as mesh patches owned by `owner`, at the level of detail
    /// `detail`: `owner#n`, or `owner#far-n` for the far level, so both
    /// levels of one owner can be emitted.
    pub fn entities(self, owner: &Entity, detail: crate::Detail) -> impl Iterator<Item = Entity> {
        let prefix = if detail == crate::Detail::Far {
            "far-"
        } else {
            ""
        };
        self.0
            .into_iter()
            .enumerate()
            .map(move |(n, (material, part))| {
                let mut entity = Entity::new(
                    format!("{}#{prefix}{n}", owner.id),
                    owner.name.clone(),
                    EntityKind::MeshPatch {
                        vertices: part.vertices,
                        indices: part.indices,
                        uvs: part.uvs,
                        material: Some(material),
                        uvs_in_meters: true,
                        detail,
                    },
                );
                entity.group = owner.group.clone();
                entity
            })
    }
}

pub fn area(ring: &[V2]) -> f32 {
    (0..ring.len())
        .map(|i| cross(ring[i], ring[(i + 1) % ring.len()]))
        .sum::<f32>()
        / 2.
}

/// Ear clipping for a simple polygon of either winding.
/// The most corners a ring is checked for crossing itself.
const MOST_CHECKED: usize = 4096;

/// Whether two edges of `ring` that do not share a corner cross.
fn crosses(ring: &[V2]) -> bool {
    let n = ring.len();
    if !(4..=MOST_CHECKED).contains(&n) {
        return false;
    }
    let side = |a: V2, b: V2, p: V2| (b[0] - a[0]) * (p[1] - a[1]) - (b[1] - a[1]) * (p[0] - a[0]);
    let edge = |i: usize| (ring[i], ring[(i + 1) % n]);
    let (mut lo, mut hi) = (Vec::with_capacity(n), Vec::with_capacity(n));
    for i in 0..n {
        let (a, b) = edge(i);
        lo.push([a[0].min(b[0]), a[1].min(b[1])]);
        hi.push([a[0].max(b[0]), a[1].max(b[1])]);
    }
    for i in 0..n {
        let (a, b) = edge(i);
        for j in i + 2..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            if lo[i][0] > hi[j][0]
                || lo[j][0] > hi[i][0]
                || lo[i][1] > hi[j][1]
                || lo[j][1] > hi[i][1]
            {
                continue;
            }
            let (c, d) = edge(j);
            const E: f32 = 1e-6;
            let (s1, s2) = (side(a, b, c), side(a, b, d));
            let (s3, s4) = (side(c, d, a), side(c, d, b));
            if ((s1 > E && s2 < -E) || (s1 < -E && s2 > E))
                && ((s3 > E && s4 < -E) || (s3 < -E && s4 > E))
            {
                return true;
            }
        }
    }
    false
}

pub fn triangulate(ring: &[V2]) -> Vec<[usize; 3]> {
    let mut left: Vec<usize> = (0..ring.len()).collect();
    // Drop repeated points, which have no ear.
    left.dedup_by(|a, b| length(sub(ring[*a], ring[*b])) < 1e-4);
    if left.len() > 1 && length(sub(ring[left[0]], ring[left[left.len() - 1]])) < 1e-4 {
        left.pop();
    }
    let sign = area(ring).signum();
    let mut out = Vec::new();
    while left.len() > 3 {
        let n = left.len();
        let ear = (0..n).find(|&i| {
            let [a, b, c] = [left[(i + n - 1) % n], left[i], left[(i + 1) % n]];
            let (pa, pb, pc) = (ring[a], ring[b], ring[c]);
            cross(sub(pb, pa), sub(pc, pb)) * sign > 0.
                && !left.iter().any(|&other| {
                    let p = ring[other];
                    other != a
                        && other != b
                        && other != c
                        && cross(sub(pb, pa), sub(p, pa)) * sign >= 0.
                        && cross(sub(pc, pb), sub(p, pb)) * sign >= 0.
                        && cross(sub(pa, pc), sub(p, pc)) * sign >= 0.
                })
        });
        // A self-crossing or flat ring has no ear; cut one off and go on.
        let i = ear.unwrap_or(0);
        out.push([left[(i + n - 1) % n], left[i], left[(i + 1) % n]]);
        left.remove(i);
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::Drawing;

    #[test]
    fn an_indexed_mesh_is_its_triangles_drawn_one_by_one() {
        let points = [[0., 0., 0.], [2., 0.5, 0.], [2., 1., 3.], [0., 0., 3.]];
        let uvs = [[0., 0.], [1., 0.], [1., 1.], [0., 1.]];
        // The second is wound the other way; both face up.
        let indices = [1, 2, 3, 1, 3, 4];
        let mut all = Drawing::default();
        all.indexed("m", &points, &uvs, &indices, [0., 1., 0.])
            .unwrap();
        let mut each = Drawing::default();
        for t in indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|i| i as usize - 1);
            each.textured(
                "m",
                [points[a], points[b], points[c], points[c]],
                [uvs[a], uvs[b], uvs[c], uvs[c]],
                [0., 1., 0.],
            );
        }
        let (a, b) = (&all.0["m"], &each.0["m"]);
        assert_eq!(
            (&a.vertices, &a.uvs, &a.indices),
            (&b.vertices, &b.uvs, &b.indices)
        );
        assert_eq!(all.0["m"].indices.len(), 6);
        assert_eq!(all.0["m"].uvs[..3], [[0., 0.], [1., 1.], [1., 0.]]);
        for bad in [&[1, 2][..], &[0, 1, 2], &[1, 2, 5]] {
            assert!(all.indexed("m", &points, &uvs, bad, [0., 1., 0.]).is_err());
        }
        assert!(
            all.indexed("m", &points, &uvs[..3], &indices, [0., 1., 0.])
                .is_err()
        );
    }
}
