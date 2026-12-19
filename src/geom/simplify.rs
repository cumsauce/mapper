//! Fewer triangles for the same shape: welding corners, collapsing edges
//! while the surface stays within a distance of where it was (quadric error,
//! after Garland and Heckbert), and dropping pieces too small to matter.
//! Export uses it for collision and distant levels of detail; it knows
//! nothing of what the triangles show.
use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};

type V3 = [f32; 3];

/// Indexed triangles.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Mesh {
    pub positions: Vec<V3>,
    pub indices: Vec<u32>,
}

impl Mesh {
    pub fn triangles(&self) -> usize {
        self.indices.len() / 3
    }
}

/// One vertex for corners within `eps` of each other (on a grid of that
/// size); triangles left with two equal corners are dropped. Also returns,
/// for each triangle kept, the index of the one it was.
pub fn weld(positions: &[V3], indices: &[u32], eps: f32) -> (Mesh, Vec<usize>) {
    let mut known = HashMap::new();
    let mut out = Mesh::default();
    let mut map = Vec::with_capacity(positions.len());
    for p in positions {
        let key = p.map(|v| (v / eps).round() as i64);
        let index = *known.entry(key).or_insert_with(|| {
            out.positions.push(*p);
            out.positions.len() as u32 - 1
        });
        map.push(index);
    }
    let mut origin = Vec::new();
    for (k, t) in indices.as_chunks::<3>().0.iter().enumerate() {
        let [a, b, c] = [0, 1, 2].map(|i| map[t[i] as usize]);
        if a != b && b != c && a != c {
            out.indices.extend([a, b, c]);
            origin.push(k);
        }
    }
    (out, origin)
}

/// A symmetric 4x4 matrix: the summed squared distances to planes.
#[derive(Clone, Copy, Default)]
struct Quadric([f64; 10]);

impl Quadric {
    fn plane([a, b, c]: [f64; 3], d: f64) -> Self {
        Self([
            a * a,
            a * b,
            a * c,
            a * d,
            b * b,
            b * c,
            b * d,
            c * c,
            c * d,
            d * d,
        ])
    }
    fn add(&mut self, other: &Self) {
        for (a, b) in self.0.iter_mut().zip(other.0) {
            *a += b;
        }
    }
    fn error(&self, p: V3) -> f64 {
        let [x, y, z] = p.map(f64::from);
        let q = &self.0;
        q[0] * x * x
            + 2. * q[1] * x * y
            + 2. * q[2] * x * z
            + 2. * q[3] * x
            + q[4] * y * y
            + 2. * q[5] * y * z
            + 2. * q[6] * y
            + q[7] * z * z
            + 2. * q[8] * z
            + q[9]
    }
}

fn sub(a: V3, b: V3) -> [f64; 3] {
    [0, 1, 2].map(|i| f64::from(a[i]) - f64::from(b[i]))
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn normal(p: [V3; 3]) -> [f64; 3] {
    cross(sub(p[1], p[0]), sub(p[2], p[0]))
}
fn unit(n: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(n, n).sqrt();
    (l > 1e-12).then(|| n.map(|v| v / l))
}

#[derive(PartialEq)]
struct Candidate {
    cost: f64,
    edge: [u32; 2],
    stamps: [u32; 2],
}
impl Eq for Candidate {}
impl Ord for Candidate {
    fn cmp(&self, other: &Self) -> Ordering {
        // Cheapest first; ties in a fixed order so results repeat.
        other
            .cost
            .total_cmp(&self.cost)
            .then_with(|| other.edge.cmp(&self.edge))
    }
}
impl PartialOrd for Candidate {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

/// Collapses edges of a welded mesh while no corner moves further than about
/// `error` meters from the planes of the triangles it came from. Open edges,
/// and edges between triangles of different `groups` (one a triangle, such
/// as its material; empty is all one group), may only slide along
/// themselves. `locked` corners (by index; shorter than the vertices means
/// the rest are free) never move, so triangles with three locked corners are
/// kept as they are. Returns the mesh, unused vertices removed, and for each
/// kept triangle the index of the one it was.
pub fn simplify(mesh: &Mesh, error: f32, locked: &[bool], groups: &[u32]) -> (Mesh, Vec<usize>) {
    let n = mesh.positions.len();
    let mut pos = mesh.positions.clone();
    let mut faces: Vec<[u32; 3]> = mesh
        .indices
        .as_chunks::<3>()
        .0
        .iter()
        .map(|t| [t[0], t[1], t[2]])
        .collect();
    let mut alive = vec![true; faces.len()];
    let mut around: Vec<Vec<u32>> = vec![Vec::new(); n];
    for (f, t) in faces.iter().enumerate() {
        for &v in t {
            around[v as usize].push(f as u32);
        }
    }
    let lock = |v: u32| locked.get(v as usize).copied().unwrap_or(false);
    let mut quadric = vec![Quadric::default(); n];
    let mut edges: HashMap<[u32; 2], Vec<u32>> = HashMap::new();
    for (f, t) in faces.iter().enumerate() {
        let p = t.map(|v| pos[v as usize]);
        let Some(u) = unit(normal(p)) else { continue };
        let q = Quadric::plane(u, -dot(u, p[0].map(f64::from)));
        for &v in t {
            quadric[v as usize].add(&q);
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            edges
                .entry([a.min(b), a.max(b)])
                .or_default()
                .push(f as u32);
        }
    }
    // Open edges and seams between groups get a plane across them, so they
    // keep their line.
    let group = |f: u32| groups.get(f as usize).copied().unwrap_or(0);
    let facing = |f: u32| unit(normal(faces[f as usize].map(|v| pos[v as usize])));
    // In the edges' own order, not the map's, which differs from run to run:
    // the sums below round differently in another order, and the result
    // must be the same every time.
    let mut keys: Vec<[u32; 2]> = edges.keys().copied().collect();
    keys.sort_unstable();
    for &[a, b] in &keys {
        let around_edge = &edges[&[a, b]];
        let seam = around_edge.len() == 1
            || around_edge
                .iter()
                .any(|&f| group(f) != group(around_edge[0]));
        if !seam {
            continue;
        }
        let along = sub(pos[b as usize], pos[a as usize]);
        for &f in around_edge {
            if let Some(across) = facing(f).and_then(|face| unit(cross(along, face))) {
                let q = Quadric::plane(across, -dot(across, pos[a as usize].map(f64::from)));
                quadric[a as usize].add(&q);
                quadric[b as usize].add(&q);
            }
        }
    }
    let limit = f64::from(error) * f64::from(error);
    let mut stamp = vec![0u32; n];
    let mut dead = vec![false; n];
    // The best collapse of an edge: (kept, removed, where the kept one goes).
    let best = |a: u32, b: u32, pos: &[V3], quadric: &[Quadric]| -> Option<(f64, u32, u32, V3)> {
        let (pa, pb) = (pos[a as usize], pos[b as usize]);
        let mut q = quadric[a as usize];
        q.add(&quadric[b as usize]);
        let options: Vec<(u32, u32, V3)> = match (lock(a), lock(b)) {
            (true, true) => return None,
            (true, false) => vec![(a, b, pa)],
            (false, true) => vec![(b, a, pb)],
            (false, false) => vec![
                (a, b, pa),
                (b, a, pb),
                (a, b, [0, 1, 2].map(|i| (pa[i] + pb[i]) / 2.)),
            ],
        };
        options
            .into_iter()
            .map(|(keep, gone, to)| (q.error(to).max(0.), keep, gone, to))
            .min_by(|x, y| x.0.total_cmp(&y.0))
    };
    let mut heap = BinaryHeap::new();
    let push = |heap: &mut BinaryHeap<Candidate>,
                a: u32,
                b: u32,
                pos: &[V3],
                q: &[Quadric],
                stamp: &[u32]| {
        if let Some((cost, ..)) = best(a, b, pos, q)
            && cost <= limit
        {
            heap.push(Candidate {
                cost,
                edge: [a, b],
                stamps: [stamp[a as usize], stamp[b as usize]],
            });
        }
    };
    for [a, b] in keys {
        push(&mut heap, a, b, &pos, &quadric, &stamp);
    }
    let neighbours = |v: u32, around: &[Vec<u32>], faces: &[[u32; 3]]| -> Vec<u32> {
        let mut out: Vec<u32> = around[v as usize]
            .iter()
            .flat_map(|&f| faces[f as usize])
            .filter(|&u| u != v)
            .collect();
        out.sort_unstable();
        out.dedup();
        out
    };
    while let Some(Candidate {
        edge: [a, b],
        stamps,
        ..
    }) = heap.pop()
    {
        if dead[a as usize] || dead[b as usize] || stamps != [stamp[a as usize], stamp[b as usize]]
        {
            continue;
        }
        let Some((cost, keep, gone, to)) = best(a, b, &pos, &quadric) else {
            continue;
        };
        if cost > limit {
            continue;
        }
        // Only where the surface stays a surface: the corners both ends see
        // are the far corners of the triangles on the edge.
        let shared: Vec<u32> = around[a as usize]
            .iter()
            .filter(|f| faces[**f as usize].contains(&b))
            .copied()
            .collect();
        if shared.is_empty() {
            continue;
        }
        let na = neighbours(a, &around, &faces);
        let nb = neighbours(b, &around, &faces);
        let common = na.iter().filter(|v| nb.binary_search(v).is_ok()).count();
        if common != shared.len() {
            continue;
        }
        // No triangle may turn over or flatten to nothing.
        let flips = [keep, gone].iter().any(|&v| {
            around[v as usize].iter().any(|&f| {
                let t = faces[f as usize];
                if t.contains(&keep) && t.contains(&gone) {
                    return false;
                }
                let before = normal(t.map(|u| pos[u as usize]));
                let after = normal(t.map(|u| {
                    if u == keep || u == gone {
                        to
                    } else {
                        pos[u as usize]
                    }
                }));
                let (lb, la) = (dot(before, before).sqrt(), dot(after, after).sqrt());
                la < 1e-12 || dot(before, after) < 0.2 * lb * la
            })
        });
        if flips {
            continue;
        }
        for &f in &shared {
            alive[f as usize] = false;
        }
        let moved = std::mem::take(&mut around[gone as usize]);
        for f in moved {
            if !alive[f as usize] {
                continue;
            }
            for v in faces[f as usize].iter_mut() {
                if *v == gone {
                    *v = keep;
                }
            }
            around[keep as usize].push(f);
        }
        around[keep as usize].retain(|&f| alive[f as usize]);
        let added = quadric[gone as usize];
        quadric[keep as usize].add(&added);
        pos[keep as usize] = to;
        dead[gone as usize] = true;
        stamp[keep as usize] += 1;
        for u in neighbours(keep, &around, &faces) {
            push(&mut heap, keep.min(u), keep.max(u), &pos, &quadric, &stamp);
        }
    }
    let mut out = Mesh::default();
    let mut origin = Vec::new();
    let mut map = vec![u32::MAX; n];
    for (f, t) in faces.iter().enumerate() {
        if !alive[f] {
            continue;
        }
        for &v in t {
            if map[v as usize] == u32::MAX {
                map[v as usize] = out.positions.len() as u32;
                out.positions.push(pos[v as usize]);
            }
            out.indices.push(map[v as usize]);
        }
        origin.push(f);
    }
    (out, origin)
}

/// The triangles of the pieces (joined through shared vertices) whose
/// bounding box reaches at least `size` meters along its longest diagonal.
pub fn without_small(mesh: &Mesh, size: f32) -> Vec<usize> {
    let n = mesh.positions.len();
    let mut parent: Vec<u32> = (0..n as u32).collect();
    fn root(parent: &mut [u32], mut v: u32) -> u32 {
        while parent[v as usize] != v {
            parent[v as usize] = parent[parent[v as usize] as usize];
            v = parent[v as usize];
        }
        v
    }
    for t in mesh.indices.as_chunks::<3>().0 {
        let r = root(&mut parent, t[0]);
        for &v in &t[1..] {
            let s = root(&mut parent, v);
            parent[s as usize] = r;
        }
    }
    let mut boxes: HashMap<u32, (V3, V3)> = HashMap::new();
    for v in 0..n as u32 {
        let r = root(&mut parent, v);
        let p = mesh.positions[v as usize];
        let b = boxes.entry(r).or_insert((p, p));
        for i in 0..3 {
            b.0[i] = b.0[i].min(p[i]);
            b.1[i] = b.1[i].max(p[i]);
        }
    }
    let big = |r: u32| {
        boxes.get(&r).is_some_and(|(lo, hi)| {
            let d: f32 = (0..3).map(|i| (hi[i] - lo[i]).powi(2)).sum();
            d >= size * size
        })
    };
    mesh.indices
        .as_chunks::<3>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, t)| big(root(&mut parent, t[0])))
        .map(|(i, _)| i)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A flat `n` by `n` grid of unit squares, two triangles each.
    fn grid(n: u32) -> Mesh {
        let mut m = Mesh::default();
        for z in 0..=n {
            for x in 0..=n {
                m.positions.push([x as f32, 0., z as f32]);
            }
        }
        let at = |x: u32, z: u32| z * (n + 1) + x;
        for z in 0..n {
            for x in 0..n {
                m.indices.extend([at(x, z), at(x, z + 1), at(x + 1, z)]);
                m.indices
                    .extend([at(x + 1, z), at(x, z + 1), at(x + 1, z + 1)]);
            }
        }
        m
    }

    fn area(m: &Mesh) -> f64 {
        m.indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| {
                let n = normal([0, 1, 2].map(|i| m.positions[t[i] as usize]));
                dot(n, n).sqrt() / 2.
            })
            .sum()
    }

    #[test]
    fn a_flat_grid_becomes_two_triangles_of_the_same_square() {
        let m = grid(8);
        let (s, origin) = simplify(&m, 0.001, &[], &[]);
        assert_eq!(s.triangles(), 2, "{s:?}");
        assert_eq!(origin.len(), 2);
        assert!((area(&s) - 64.).abs() < 1e-3);
        for p in &s.positions {
            assert!(p[1].abs() < 1e-6);
            assert!(p[0] == 0. || p[0] == 8.);
        }
    }

    #[test]
    fn the_same_mesh_simplifies_the_same_every_time() {
        // Bumpy, in two groups with a seam between them and open edges
        // round it: every sum the collapses are chosen by is in play.
        let mut m = grid(12);
        for (k, p) in m.positions.iter_mut().enumerate() {
            p[1] = ((k * 7919) % 97) as f32 * 0.013 + (p[0] * 0.37).sin() * 0.21;
        }
        let groups: Vec<u32> = (0..m.triangles() as u32).map(|t| t % 24 / 12).collect();
        let first = simplify(&m, 0.4, &[], &groups);
        assert!(first.0.triangles() < m.triangles());
        for _ in 0..24 {
            let again = simplify(&m, 0.4, &[], &groups);
            assert_eq!(again.1, first.1);
            assert_eq!(again.0.indices, first.0.indices);
            assert_eq!(again.0.positions, first.0.positions);
        }
    }

    #[test]
    fn a_fold_stays_when_the_error_is_smaller_than_it() {
        let mut m = grid(4);
        for p in &mut m.positions {
            if p[0] > 2. {
                p[1] = (p[0] - 2.) * 0.5;
            }
        }
        let (s, _) = simplify(&m, 0.01, &[], &[]);
        // The crease along x = 2 is kept: no corner leaves its planes.
        assert!(s.triangles() >= 4);
        for t in s.indices.as_chunks::<3>().0.iter() {
            let ps = [0, 1, 2].map(|i| s.positions[t[i] as usize]);
            let lo = ps.iter().map(|p| p[0]).fold(f32::MAX, f32::min);
            let hi = ps.iter().map(|p| p[0]).fold(f32::MIN, f32::max);
            assert!(
                hi <= 2. + 1e-4 || lo >= 2. - 1e-4,
                "a triangle spans the crease"
            );
        }
        let (flat, _) = simplify(&m, 5., &[], &[]);
        assert!(flat.triangles() < s.triangles());
    }

    #[test]
    fn locked_corners_keep_their_triangles() {
        let m = grid(4);
        let mut locked = vec![false; m.positions.len()];
        for &v in &m.indices[..3] {
            locked[v as usize] = true;
        }
        let (s, origin) = simplify(&m, 0.001, &locked, &[]);
        assert!(origin.contains(&0));
        let kept = origin.iter().position(|&o| o == 0).unwrap();
        let corners = [0, 1, 2].map(|i| s.positions[s.indices[kept * 3 + i] as usize]);
        assert_eq!(
            corners,
            [0, 1, 2].map(|i| m.positions[m.indices[i] as usize])
        );
    }

    #[test]
    fn a_sheet_drawn_from_both_sides_keeps_its_shape() {
        let mut m = grid(3);
        let back: Vec<u32> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .flat_map(|t| [t[0], t[2], t[1]])
            .collect();
        m.indices.extend(back);
        let (s, _) = simplify(&m, 0.001, &[], &[]);
        // Nothing folds away: the square's whole area on each side.
        assert!((area(&s) - 18.).abs() < 1e-3, "{s:?}");
    }

    #[test]
    fn a_seam_between_groups_stays_where_it_was() {
        let m = grid(4);
        // The left half is one material, the right another.
        let groups: Vec<u32> = m
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|t| u32::from(t.iter().any(|&v| m.positions[v as usize][0] > 2.)))
            .collect();
        let (s, origin) = simplify(&m, 0.001, &[], &groups);
        let mut halves = [0.; 2];
        for (k, t) in s.indices.as_chunks::<3>().0.iter().enumerate() {
            let n = normal([0, 1, 2].map(|i| s.positions[t[i] as usize]));
            halves[groups[origin[k]] as usize] += dot(n, n).sqrt() / 2.;
        }
        assert!(
            (halves[0] - 8.).abs() < 1e-3 && (halves[1] - 8.).abs() < 1e-3,
            "{halves:?}"
        );
        assert!(s.triangles() < m.triangles());
    }

    #[test]
    fn welding_joins_close_corners_and_drops_slivers() {
        let (w, origin) = weld(
            &[[0., 0., 0.], [1., 0., 0.], [0., 0., 1.], [1e-6, 0., 0.]],
            &[0, 1, 2, 3, 1, 2, 0, 3, 2],
            1e-4,
        );
        assert_eq!(w.positions.len(), 3);
        assert_eq!(w.indices, vec![0, 1, 2, 0, 1, 2]);
        assert_eq!(origin, vec![0, 1]);
    }

    #[test]
    fn small_pieces_are_dropped() {
        let mut m = grid(4);
        let base = m.positions.len() as u32;
        m.positions
            .extend([[10., 0., 10.], [10.2, 0., 10.], [10., 0., 10.2]]);
        m.indices.extend([base, base + 1, base + 2]);
        let kept = without_small(&m, 1.);
        assert_eq!(kept.len(), 32);
        assert!(!kept.contains(&32));
    }
}
