//! Where a triangle's texture coordinates come from, as an affine map of
//! its position. Triangles next to each other whose coordinates one map
//! gives are a group: simplifying may move corners inside a group, and the
//! group's map textures them the same as before. A road's straight stretch
//! or a flat wall is one group; a curve, whose coordinates bend, is many.

type V3 = [f32; 3];

/// How far apart, in texture units, two coordinates may be and be the same.
const SAME: f64 = 1e-3;

/// `uv = (u · p + u0, v · p + v0)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Map {
    u: [f64; 4],
    v: [f64; 4],
}

impl Map {
    /// The map that gives `uv` at the corners `p`, with no part across the
    /// triangle's plane; none for a triangle with no area.
    pub fn of(p: [V3; 3], uv: [[f32; 2]; 3]) -> Option<Map> {
        let p = p.map(|v| v.map(f64::from));
        let e1 = [0, 1, 2].map(|i| p[1][i] - p[0][i]);
        let e2 = [0, 1, 2].map(|i| p[2][i] - p[0][i]);
        let (a, b, c) = (dot(e1, e1), dot(e1, e2), dot(e2, e2));
        let det = a * c - b * b;
        if !(det.abs() > 1e-14 * (a * c).max(1e-30)) {
            return None;
        }
        let row = |k: usize| {
            let d1 = f64::from(uv[1][k] - uv[0][k]);
            let d2 = f64::from(uv[2][k] - uv[0][k]);
            let alpha = (c * d1 - b * d2) / det;
            let beta = (a * d2 - b * d1) / det;
            let g = [0, 1, 2].map(|i| alpha * e1[i] + beta * e2[i]);
            [g[0], g[1], g[2], f64::from(uv[0][k]) - dot(g, p[0])]
        };
        Some(Map {
            u: row(0),
            v: row(1),
        })
    }

    /// A map over all of space: the projection of `generate::draw`'s UVs.
    pub fn projection(u: [f64; 3], v: [f64; 3]) -> Map {
        Map {
            u: [u[0], u[1], u[2], 0.],
            v: [v[0], v[1], v[2], 0.],
        }
    }

    pub fn at(&self, p: V3) -> [f32; 2] {
        let p = p.map(f64::from);
        let f = |m: &[f64; 4]| (m[0] * p[0] + m[1] * p[1] + m[2] * p[2] + m[3]) as f32;
        [f(&self.u), f(&self.v)]
    }

    /// Whether this map gives `uv` at each of `p`.
    pub fn fits(&self, p: [V3; 3], uv: [[f32; 2]; 3]) -> bool {
        (0..3).all(|i| {
            let got = self.at(p[i]);
            (0..2).all(|k| f64::from((got[k] - uv[i][k]).abs()) < SAME)
        })
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// Groups of triangles (welded `indices`) that share an edge, a `kind`
/// (such as their mesh) and a map: each group starts at a triangle and takes
/// in the neighbours its first triangle's map fits, so maps that drift
/// slowly, round a curve, never chain into one. A triangle without a map is
/// a group of its own. Returns each triangle's group and each group's map.
pub(super) fn groups(
    positions: &[V3],
    indices: &[u32],
    kind: &[u32],
    maps: &[Option<Map>],
    uvs: &[[[f32; 2]; 3]],
) -> (Vec<u32>, Vec<Option<Map>>) {
    let triangles = indices.len() / 3;
    let corners = |t: usize| [0, 1, 2].map(|i| indices[t * 3 + i]);
    let mut by_edge: std::collections::HashMap<[u32; 2], Vec<u32>> =
        std::collections::HashMap::new();
    for t in 0..triangles {
        let c = corners(t);
        for k in 0..3 {
            let (a, b) = (c[k], c[(k + 1) % 3]);
            by_edge
                .entry([a.min(b), a.max(b)])
                .or_default()
                .push(t as u32);
        }
    }
    let mut group = vec![u32::MAX; triangles];
    let mut out = Vec::new();
    let mut queue = Vec::new();
    for seed in 0..triangles {
        if group[seed] != u32::MAX {
            continue;
        }
        let id = out.len() as u32;
        group[seed] = id;
        out.push(maps[seed]);
        let Some(map) = maps[seed] else { continue };
        queue.push(seed);
        while let Some(t) = queue.pop() {
            let c = corners(t);
            for k in 0..3 {
                let (a, b) = (c[k], c[(k + 1) % 3]);
                for &n in &by_edge[&[a.min(b), a.max(b)]] {
                    let n = n as usize;
                    if group[n] != u32::MAX || kind[n] != kind[seed] || maps[n].is_none() {
                        continue;
                    }
                    let p = corners(n).map(|v| positions[v as usize]);
                    if map.fits(p, uvs[n]) {
                        group[n] = id;
                        queue.push(n);
                    }
                }
            }
        }
    }
    (group, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_gives_back_the_coordinates_it_was_made_from() {
        let p = [[0., 0., 0.], [2., 1., 0.], [0., 3., 1.]];
        let uv = [[0.5, 0.25], [1.5, -2.], [3., 4.]];
        let map = Map::of(p, uv).unwrap();
        assert!(map.fits(p, uv));
        assert!(Map::of([[0.; 3]; 3], uv).is_none());
    }

    #[test]
    fn a_strip_with_one_map_is_one_group_and_a_bend_is_two() {
        // Two quads along X with u = x, then two along Z with u = 4 + z.
        let positions = [
            [0., 0., 0.],
            [0., 0., 1.],
            [2., 0., 0.],
            [2., 0., 1.],
            [4., 0., 0.],
            [4., 0., 1.],
        ];
        let indices = [0, 1, 2, 2, 1, 3, 2, 3, 4, 4, 3, 5];
        let uv = |p: V3| [p[0], p[2]];
        let tris: Vec<[[f32; 2]; 3]> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| t.map(|v: u32| uv(positions[v as usize])))
            .collect();
        let maps: Vec<_> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&tris)
            .map(|(t, uv)| Map::of(t.map(|v: u32| positions[v as usize]), *uv))
            .collect();
        let (group, _) = groups(&positions, &indices, &[0; 4], &maps, &tris);
        assert_eq!(group, vec![0; 4]);
        // The second quad's u runs the other way: its own group.
        let mut bent = tris.clone();
        for t in &mut bent[2..] {
            for c in t.iter_mut() {
                c[0] = 10. - c[0];
            }
        }
        let maps: Vec<_> = indices
            .as_chunks::<3>()
            .0
            .iter()
            .zip(&bent)
            .map(|(t, uv)| Map::of(t.map(|v: u32| positions[v as usize]), *uv))
            .collect();
        let (group, _) = groups(&positions, &indices, &[0; 4], &maps, &bent);
        assert_eq!(group, vec![0, 0, 1, 1]);
    }
}
