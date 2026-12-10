//! `geo.skeleton(ring)`: the straight skeleton of a simple polygon, convex or
//! not, as the faces its wavefront sweeps. Every edge moves inwards at unit
//! speed; the face of an edge is the plan area it passes over before it is
//! used up, and the height of a face's corner is the time the wavefront
//! reached it, so each face is a plane rising at 1:1 from its edge. A caller
//! scales the heights by a pitch (a hipped roof is the skeleton itself).
//!
//! The wavefront is a set of closed lists of moving vertices. The run steps
//! from event to event: an edge event when an edge shrinks to nothing, and a
//! split event when a reflex vertex runs into an edge and cuts its list in
//! two. Events at one place and time (as in symmetric plans) are taken one
//! after another at no time apart, skeleton nodes at one place and time are
//! shared, and a list that goes flat (opposite edges meeting along a ridge)
//! ends there, so the faces close. Work is in f64 over the ring scaled to a
//! unit box.
use crate::script::give;
use mlua::{Lua, Table};
use serde::Serialize;

/// The `geo.skeleton` native (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "geo.skeleton",
    "(ring: Ring) -> {SkeletonFace}",
    "The straight skeleton of a simple ring: for each edge the face its wavefront sweeps, y being the distance from that edge.",
)];

/// Shapes `geo.skeleton` gives.
pub(crate) const SHAPES: &[crate::api::Shape] = &[crate::api::shape(
    "SkeletonFace",
    "{ edge: number, points: {Vec3} }",
    "A face of a straight skeleton: the one-based ring edge it rises from and its corners, the edge's two first; y is the distance from the edge's line.",
)];

type P = [f64; 2];

/// Times and lengths below this (in the unit box) are nothing.
const EPS: f64 = 1e-9;
/// Skeleton nodes closer than this, at the same time, are one.
const MERGE: f64 = 1e-7;

fn plus(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1]]
}
fn sub(a: P, b: P) -> P {
    [a[0] - b[0], a[1] - b[1]]
}
fn scale(a: P, s: f64) -> P {
    [a[0] * s, a[1] * s]
}
fn dot(a: P, b: P) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}
fn cross(a: P, b: P) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}
fn length(a: P) -> f64 {
    dot(a, a).sqrt()
}

/// One face: the edge it rises from (one-based, of the ring given) and its
/// corners `[x, height, z]`.
#[derive(Serialize, Debug, Clone)]
pub(crate) struct SkeletonFace {
    pub(crate) edge: usize,
    pub(crate) points: Vec<[f32; 3]>,
}

/// An edge's line: its direction and the inward normal it moves along.
struct Line {
    d: P,
    n: P,
}

/// A wavefront vertex: where it is now, how it moves, the node it started
/// from and the edges before and after it.
#[derive(Clone, Copy)]
struct Vert {
    p: P,
    v: P,
    node: usize,
    left: usize,
    right: usize,
}

enum Event {
    /// The edge after vertex `i` of a list shrinks to nothing.
    Edge { lav: usize, i: usize },
    /// Reflex vertex `i` runs into the edge after vertex `k`.
    Split { lav: usize, i: usize, k: usize },
}

struct Run {
    lines: Vec<Line>,
    /// Skeleton nodes: plan point and time.
    nodes: Vec<(P, f64)>,
    /// Skeleton arcs (node pairs) bounding each edge's face.
    arcs: Vec<Vec<(usize, usize)>>,
    time: f64,
}

impl Run {
    /// The velocity that keeps a vertex on both edges' moving lines.
    fn velocity(&self, left: usize, right: usize) -> P {
        let (a, b) = (self.lines[left].n, self.lines[right].n);
        let den = 1. + dot(a, b);
        if den < 1e-12 {
            [0., 0.]
        } else {
            scale(plus(a, b), 1. / den)
        }
    }

    fn vert(&self, p: P, node: usize, left: usize, right: usize) -> Vert {
        Vert {
            p,
            v: self.velocity(left, right),
            node,
            left,
            right,
        }
    }

    /// The node at `p` now, shared with one already there.
    fn node(&mut self, p: P) -> usize {
        let t = self.time;
        if let Some(i) = self
            .nodes
            .iter()
            .position(|&(q, s)| (s - t).abs() < MERGE && length(sub(p, q)) < MERGE)
        {
            return i;
        }
        self.nodes.push((p, t));
        self.nodes.len() - 1
    }

    fn arc(&mut self, a: usize, b: usize, faces: [usize; 2]) {
        if a == b {
            return;
        }
        self.arcs[faces[0]].push((a, b));
        if faces[1] != faces[0] {
            self.arcs[faces[1]].push((a, b));
        }
    }

    /// The soonest event over every list; edge events first among ties.
    fn next(&self, lavs: &[Vec<Vert>]) -> Option<(f64, Event)> {
        let mut best: Option<(f64, u8, Event)> = None;
        let mut offer = |dt: f64, rank: u8, event: Event| {
            let better = match &best {
                None => true,
                Some((t, r, _)) => dt < t - EPS || (dt <= t + EPS && rank < *r),
            };
            if better {
                best = Some((dt, rank, event));
            }
        };
        for (l, lav) in lavs.iter().enumerate() {
            let m = lav.len();
            for i in 0..m {
                let (a, b) = (lav[i], lav[(i + 1) % m]);
                let d = self.lines[a.right].d;
                let len = dot(sub(b.p, a.p), d);
                let rate = dot(sub(b.v, a.v), d);
                if rate < -1e-12 {
                    offer(len.max(0.) / -rate, 0, Event::Edge { lav: l, i });
                } else if len.abs() < EPS && rate < 1e-9 {
                    offer(0., 0, Event::Edge { lav: l, i });
                }
            }
            for i in 0..m {
                let r = lav[i];
                if cross(self.lines[r.left].d, self.lines[r.right].d) > -1e-9 {
                    continue;
                }
                for k in 0..m {
                    let k1 = (k + 1) % m;
                    if k == i || k1 == i {
                        continue;
                    }
                    let line = &self.lines[lav[k].right];
                    let s = dot(sub(r.p, lav[k].p), line.n);
                    let closing = 1. - dot(r.v, line.n);
                    if closing <= 1e-9 || s < -EPS {
                        continue;
                    }
                    let dt = s.max(0.) / closing;
                    let hit = plus(r.p, scale(r.v, dt));
                    let qa = plus(lav[k].p, scale(lav[k].v, dt));
                    let qb = plus(lav[k1].p, scale(lav[k1].v, dt));
                    let span = dot(sub(qb, qa), line.d);
                    let x = dot(sub(hit, qa), line.d);
                    if span < -EPS || x < -EPS || x > span + EPS {
                        continue;
                    }
                    offer(dt, 1, Event::Split { lav: l, i, k });
                }
            }
        }
        best.map(|(dt, _, event)| (dt, event))
    }

    /// Vertex `i` and the next meet: one vertex takes their place.
    fn collapse(&mut self, lav: &mut Vec<Vert>, i: usize) {
        let j = (i + 1) % lav.len();
        let (a, b) = (lav[i], lav[j]);
        let p = scale(plus(a.p, b.p), 0.5);
        let node = self.node(p);
        self.arc(a.node, node, [a.left, a.right]);
        self.arc(b.node, node, [b.left, b.right]);
        lav[i] = self.vert(p, node, a.left, b.right);
        lav.remove(j);
    }

    /// Reflex vertex `i` cuts the edge after `k`: the list becomes two.
    fn split(&mut self, lav: &[Vert], i: usize, k: usize) -> (Vec<Vert>, Vec<Vert>) {
        let m = lav.len();
        let r = lav[i];
        let e = lav[k].right;
        let node = self.node(r.p);
        self.arc(r.node, node, [r.left, r.right]);
        let mut one = vec![self.vert(r.p, node, r.left, e)];
        let mut x = (k + 1) % m;
        while x != i {
            one.push(lav[x]);
            x = (x + 1) % m;
        }
        let mut two = vec![self.vert(r.p, node, e, r.right)];
        let mut x = (i + 1) % m;
        loop {
            two.push(lav[x]);
            if x == k {
                break;
            }
            x = (x + 1) % m;
        }
        (one, two)
    }

    /// Keeps a list that still encloses something. A list that has closed
    /// to a point, or flat to segments where opposite edges met, ends: each
    /// vertex's path runs to where it is, and each edge left is a ridge of
    /// its face.
    fn settle(&mut self, lav: Vec<Vert>, out: &mut Vec<Vec<Vert>>) {
        let m = lav.len();
        if m >= 3 {
            let area: f64 = (0..m)
                .map(|i| cross(lav[i].p, lav[(i + 1) % m].p))
                .sum::<f64>()
                / 2.;
            let reach = lav
                .iter()
                .map(|x| length(sub(x.p, lav[0].p)))
                .fold(0., f64::max);
            if reach > MERGE && area > 1e-11 {
                out.push(lav);
                return;
            }
        }
        let ends: Vec<usize> = lav
            .iter()
            .map(|x| {
                let end = self.node(x.p);
                self.arc(x.node, end, [x.left, x.right]);
                end
            })
            .collect();
        if m >= 2 {
            for i in 0..m {
                let face = lav[i].right;
                self.arc(ends[i], ends[(i + 1) % m], [face, face]);
            }
        }
    }
}

/// The skeleton of `ring`, either winding. A ring of fewer than three
/// distinct corners or no area has no faces.
pub(crate) fn skeleton(ring: &[[f32; 2]]) -> Result<Vec<SkeletonFace>, String> {
    let n0 = ring.len();
    if n0 < 3 {
        return Ok(Vec::new());
    }
    let pts: Vec<P> = ring.iter().map(|p| [p[0] as f64, p[1] as f64]).collect();
    let area: f64 = (0..n0).map(|i| cross(pts[i], pts[(i + 1) % n0])).sum();
    // Corners counter-clockwise, each with the given edge that starts there.
    let mut list: Vec<(P, usize)> = if area >= 0. {
        (0..n0).map(|i| (pts[i], i)).collect()
    } else {
        (0..n0)
            .map(|k| (pts[n0 - 1 - k], (2 * n0 - 2 - k) % n0))
            .collect()
    };
    let mut low = [f64::INFINITY; 2];
    let mut high = [f64::NEG_INFINITY; 2];
    for (p, _) in &list {
        for k in 0..2 {
            low[k] = low[k].min(p[k]);
            high[k] = high[k].max(p[k]);
        }
    }
    let size = (high[0] - low[0]).max(high[1] - low[1]);
    if size.is_nan() || size <= 1e-9 || size.is_infinite() {
        return Ok(Vec::new());
    }
    for (p, _) in &mut list {
        *p = scale(sub(*p, low), 1. / size);
    }
    // Edges of no length have no face.
    loop {
        let m = list.len();
        if m < 3 {
            return Ok(Vec::new());
        }
        match (0..m).find(|&i| length(sub(list[(i + 1) % m].0, list[i].0)) < 1e-9) {
            Some(i) => {
                list.remove(i);
            }
            None => break,
        }
    }
    let n = list.len();
    let area: f64 = (0..n).map(|i| cross(list[i].0, list[(i + 1) % n].0)).sum();
    if area < 1e-12 {
        return Ok(Vec::new());
    }
    let lines: Vec<Line> = (0..n)
        .map(|i| {
            let d = sub(list[(i + 1) % n].0, list[i].0);
            let d = scale(d, 1. / length(d));
            Line {
                d,
                n: [-d[1], d[0]],
            }
        })
        .collect();
    let mut run = Run {
        lines,
        nodes: list.iter().map(|&(p, _)| (p, 0.)).collect(),
        arcs: vec![Vec::new(); n],
        time: 0.,
    };
    let first: Vec<Vert> = (0..n)
        .map(|i| run.vert(list[i].0, i, (i + n - 1) % n, i))
        .collect();
    let mut lavs = Vec::new();
    run.settle(first, &mut lavs);
    let mut steps = 0;
    while !lavs.is_empty() {
        steps += 1;
        if steps > 40 * n + 100 {
            return Err("the skeleton of this ring did not finish".into());
        }
        let Some((dt, event)) = run.next(&lavs) else {
            return Err("the skeleton of this ring stalled".into());
        };
        for lav in &mut lavs {
            for x in lav.iter_mut() {
                x.p = plus(x.p, scale(x.v, dt));
            }
        }
        run.time += dt;
        match event {
            Event::Edge { lav, i } => {
                let mut l = lavs.swap_remove(lav);
                run.collapse(&mut l, i);
                run.settle(l, &mut lavs);
            }
            Event::Split { lav, i, k } => {
                let l = lavs.swap_remove(lav);
                let (one, two) = run.split(&l, i, k);
                run.settle(one, &mut lavs);
                run.settle(two, &mut lavs);
            }
        }
    }
    let mut faces = Vec::with_capacity(n);
    for e in 0..n {
        let (a, b) = (e, (e + 1) % n);
        let mut segs: Vec<(usize, usize)> = run.arcs[e]
            .iter()
            .map(|&(x, y)| (x.min(y), x.max(y)))
            .collect();
        segs.sort_unstable();
        segs.dedup();
        let mut used = vec![false; segs.len()];
        let mut path = vec![a, b];
        let mut at = b;
        loop {
            let Some(s) =
                (0..segs.len()).find(|&s| !used[s] && (segs[s].0 == at || segs[s].1 == at))
            else {
                return Err(format!(
                    "the skeleton face of edge {} does not close",
                    list[e].1 + 1
                ));
            };
            used[s] = true;
            let next = if segs[s].0 == at {
                segs[s].1
            } else {
                segs[s].0
            };
            if next == a {
                break;
            }
            path.push(next);
            at = next;
            if path.len() > segs.len() + 2 {
                return Err(format!(
                    "the skeleton face of edge {} does not close",
                    list[e].1 + 1
                ));
            }
        }
        let points = path
            .iter()
            .map(|&i| {
                let (p, t) = run.nodes[i];
                [
                    (p[0] * size + low[0]) as f32,
                    (t * size) as f32,
                    (p[1] * size + low[1]) as f32,
                ]
            })
            .collect();
        faces.push(SkeletonFace {
            edge: list[e].1 + 1,
            points,
        });
    }
    Ok(faces)
}

/// Sets `geo.skeleton` on the `geo` table.
pub(crate) fn add(lua: &Lua, geo: &Table) -> mlua::Result<()> {
    geo.set(
        "skeleton",
        lua.create_function(|lua, ring: Vec<[f32; 2]>| {
            let faces = skeleton(&ring).map_err(mlua::Error::runtime)?;
            give(lua, &faces)
        })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan_area(points: &[[f32; 3]]) -> f32 {
        let n = points.len();
        (0..n)
            .map(|i| {
                let (a, b) = (points[i], points[(i + 1) % n]);
                a[0] * b[2] - b[0] * a[2]
            })
            .sum::<f32>()
            / 2.
    }

    fn ring_area(ring: &[[f32; 2]]) -> f32 {
        let n = ring.len();
        (0..n)
            .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
            .sum::<f32>()
            / 2.
    }

    /// Every face covers its share of the plan once, and every corner of a
    /// face is as high as it is far from the face's edge.
    fn check(ring: &[[f32; 2]]) -> Vec<SkeletonFace> {
        let faces = skeleton(ring).unwrap();
        assert_eq!(faces.len(), ring.len(), "one face an edge");
        let sign = ring_area(ring).signum();
        let mut total = 0.;
        for face in &faces {
            let (a, b) = (ring[face.edge - 1], ring[face.edge % ring.len()]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let len = (d[0] * d[0] + d[1] * d[1]).sqrt();
            let inward = [-d[1] / len * sign, d[0] / len * sign];
            for p in &face.points {
                let far = (p[0] - a[0]) * inward[0] + (p[2] - a[1]) * inward[1];
                assert!((far - p[1]).abs() < 1e-3, "{:?} off its plane", face);
                assert!(p[1] >= -1e-4);
            }
            let size = plan_area(&face.points).abs();
            assert!(size > 0., "{face:?}");
            total += size;
        }
        let whole = ring_area(ring).abs();
        assert!(
            (total - whole).abs() < 1e-2 * whole.max(1.),
            "{total} of {whole}"
        );
        faces
    }

    #[test]
    fn a_rectangle_has_two_hips_and_two_slopes_under_one_ridge() {
        let faces = check(&[[0., 0.], [10., 0.], [10., 6.], [0., 6.]]);
        let corners: Vec<usize> = faces.iter().map(|f| f.points.len()).collect();
        assert_eq!(corners, vec![4, 3, 4, 3]);
        for face in &faces {
            for p in face.points.iter().filter(|p| p[1] > 1e-4) {
                assert!((p[1] - 3.).abs() < 1e-4, "{p:?}");
            }
        }
        // Each face starts with its edge's corners.
        assert_eq!(faces[0].points[0], [0., 0., 0.]);
        assert_eq!(faces[0].points[1], [10., 0., 0.]);
    }

    #[test]
    fn concave_plans_cover_their_area() {
        // L, T, U and a plus, whose reflex corners meet in the middle.
        check(&[
            [0., 0.],
            [20., 0.],
            [20., 10.],
            [10., 10.],
            [10., 20.],
            [0., 20.],
        ]);
        check(&[
            [0., 0.],
            [24., 0.],
            [24., 8.],
            [16., 8.],
            [16., 20.],
            [8., 20.],
            [8., 8.],
            [0., 8.],
        ]);
        check(&[
            [0., 0.],
            [30., 0.],
            [30., 20.],
            [20., 20.],
            [20., 8.],
            [10., 8.],
            [10., 20.],
            [0., 20.],
        ]);
        check(&[
            [-1., -3.],
            [1., -3.],
            [1., -1.],
            [3., -1.],
            [3., 1.],
            [1., 1.],
            [1., 3.],
            [-1., 3.],
            [-1., 1.],
            [-3., 1.],
            [-3., -1.],
            [-1., -1.],
        ]);
        // Not symmetric, and with a corner that splits a far edge.
        check(&[
            [0., 0.],
            [17., 0.],
            [17., 13.],
            [11., 13.],
            [9.5, 4.],
            [6., 15.],
            [0., 11.],
        ]);
    }

    #[test]
    fn either_winding_gives_the_same_faces() {
        let ring = [
            [0., 0.],
            [20., 0.],
            [20., 10.],
            [10., 10.],
            [10., 20.],
            [0., 20.],
        ];
        let mut back = ring;
        back.reverse();
        let faces = check(&back);
        // Edge 1 of the reversed ring is the top end of the L's upright.
        let top = faces.iter().find(|f| f.edge == 1).unwrap();
        assert!(top.points.iter().take(2).all(|p| p[2] == 20.));
    }

    #[test]
    fn a_convex_ring_peaks_at_its_inner_circle() {
        let faces = check(&[[0., 0.], [6., 0.], [0., 8.]]);
        let top = faces
            .iter()
            .flat_map(|f| &f.points)
            .map(|p| p[1])
            .fold(0., f32::max);
        // A 6-8-10 triangle's inradius is 2.
        assert!((top - 2.).abs() < 1e-4, "{top}");
    }
}
