//! `geo.streamlines(spec)`: evenly spaced lines through a blended tensor
//! field, the way Chen, Esch, Wonka, Müller and Zhang lay out streets
//! ("Interactive Procedural Street Modeling", SIGGRAPH 2008), after Jobard and
//! Lefer's evenly spaced streamlines (1997).
//!
//! A symmetric tensor `[[a, b], [b, -a]]` at each plan point has two
//! perpendicular eigenvector directions, `major` and `minor`. Elements give
//! basis fields, blended by weights that decay away from them:
//!
//! - `grid`: one direction everywhere (`angle` degrees from +X toward +Z).
//! - `radial`: circles round `at` (the minor lines run out from it).
//! - `along`: the direction of the nearest segment of `line` (a shore, a
//!   wall, a highway the streets follow).
//! - `heights`: a sampled heightfield; major lines follow its contours and
//!   minor ones climb it, more strongly the steeper it is.
//!
//! `noise` turns the field by a smooth random angle. Lines are traced from
//! seeds with a midpoint step, alternating major and minor so each new line
//! seeds the other family along it, and stop at the bounds, in an `avoid`
//! ring, at a degenerate point, past `max_length`, or nearer than half the
//! level's spacing to a line of their own family. A line that stops for
//! spacing or length looks `lookahead` meters further for a line to end on.
//! `levels` trace coarser lines first (main streets), then finer ones
//! between them. Afterwards each line is simplified, tails past its last
//! crossing shorter than `stub` are cut and lines that cross nothing are
//! dropped. The result is plain data: lines with their level and family, and
//! every crossing, for a script to grade and draw.
use crate::script::{give, read};
use mlua::{Lua, Table, Value};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, VecDeque};

type V2 = [f32; 2];

/// The `geo.streamlines` native (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "geo.streamlines",
    "(spec: StreamSpec) -> { lines: {StreamLine}, crossings: {StreamCrossing} }",
    "Evenly spaced lines through a blended tensor field (grid, radial, along a line, a heightfield's contours, turned by noise), traced coarse level first: street layouts that bend, ring a centre and follow the land. Lines are simplified, short dead-end tails cut and lines crossing nothing dropped; every crossing is listed.",
)];

/// Shapes `geo.streamlines` takes and gives.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "StreamSpec",
        "{ bounds: Ring, avoid: {Ring}?, elements: {StreamElement}?, heights: StreamHeights?, noise: { amount: number, scale: number, seed: number? }?, levels: {{ spacing: number }}?, seeds: {Vec2}?, step: number?, lookahead: number?, min_length: number?, max_length: number?, stub: number?, min_gap: number?, join: number?, connect: number?, min_crossings: number?, simplify: number? }",
        "What `geo.streamlines` lays out. `levels` default to one of 60 m; `noise.amount` is the most it turns the field, in degrees, over `scale` meters. `min_gap` is the shortest stretch between two crossings: at a pair nearer, the finer line goes; dead-end tails shorter than `stub` (no less than `min_gap`) are cut; an end within `join` of another line is moved onto it; lines crossing fewer than `min_crossings` others are dropped; a dead end inside the area reaches up to `connect` meters on (or bends, within 0.6 of that) to meet a line. Defaults: step 1, lookahead 40, min_length 30, max_length 3000, min_gap 30, stub min_gap, join 6, min_crossings 1, connect 1.5 times the finest spacing, simplify 1.",
    ),
    crate::api::shape(
        "StreamElement",
        "{ kind: \"grid\" | \"radial\" | \"along\", at: Vec2?, angle: number?, line: {Vec2}?, decay: number?, weight: number? }",
        "A basis field: `grid` (`angle` degrees, everywhere or round `at`), `radial` (round `at`) or `along` (`line`). Its weight (default 1) falls off as exp(-(d / decay)^2) with distance from `at` or `line`; without `decay` it holds everywhere.",
    ),
    crate::api::shape(
        "StreamHeights",
        "{ origin: Vec2, spacing: number, width: number, depth: number, values: {number}, weight: number? }",
        "A heightfield as `terrain.samples` gives it; its field's strength is the slope times `weight` (default 10, so a 10% slope counts as much as one element).",
    ),
    crate::api::shape(
        "StreamLine",
        "{ points: {Vec2}, level: number, major: boolean }",
        "One traced line: its level (1 coarsest) and family.",
    ),
    crate::api::shape(
        "StreamCrossing",
        "{ a: number, b: number, at: Vec2, along_a: number, along_b: number }",
        "Where lines `a` and `b` (indices into `lines`) cross, and how far along each.",
    ),
];

fn list<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Either<T> {
        List(Vec<T>),
        Map(HashMap<String, serde_json::Value>),
    }
    Ok(match Either::deserialize(de)? {
        Either::List(list) => list,
        Either::Map(map) if map.is_empty() => Vec::new(),
        Either::Map(_) => return Err(serde::de::Error::custom("expected a list")),
    })
}

#[derive(Deserialize, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
enum Kind {
    Grid,
    Radial,
    Along,
}

#[derive(Deserialize)]
struct Element {
    kind: Kind,
    at: Option<V2>,
    #[serde(default)]
    angle: f32,
    #[serde(default, deserialize_with = "list")]
    line: Vec<V2>,
    decay: Option<f32>,
    weight: Option<f32>,
}

#[derive(Deserialize)]
struct Heights {
    origin: V2,
    spacing: f32,
    width: usize,
    depth: usize,
    #[serde(deserialize_with = "list")]
    values: Vec<f32>,
    weight: Option<f32>,
}

#[derive(Deserialize)]
struct Noise {
    amount: f32,
    scale: f32,
    #[serde(default)]
    seed: u32,
}

#[derive(Deserialize)]
struct LevelSpec {
    spacing: f32,
}

#[derive(Deserialize)]
pub(crate) struct Spec {
    #[serde(deserialize_with = "list")]
    bounds: Vec<V2>,
    #[serde(default, deserialize_with = "list")]
    avoid: Vec<Vec<V2>>,
    #[serde(default, deserialize_with = "list")]
    elements: Vec<Element>,
    heights: Option<Heights>,
    noise: Option<Noise>,
    #[serde(default, deserialize_with = "list")]
    levels: Vec<LevelSpec>,
    #[serde(default, deserialize_with = "list")]
    seeds: Vec<V2>,
    step: Option<f32>,
    lookahead: Option<f32>,
    min_length: Option<f32>,
    max_length: Option<f32>,
    stub: Option<f32>,
    min_gap: Option<f32>,
    join: Option<f32>,
    connect: Option<f32>,
    min_crossings: Option<usize>,
    simplify: Option<f32>,
}

#[derive(Serialize, Clone)]
pub(crate) struct Line {
    pub points: Vec<V2>,
    pub level: u32,
    pub major: bool,
}

#[derive(Serialize, Clone, Copy)]
pub(crate) struct Crossing {
    pub a: usize,
    pub b: usize,
    pub at: V2,
    pub along_a: f32,
    pub along_b: f32,
}

#[derive(Serialize)]
pub(crate) struct Layout {
    pub lines: Vec<Line>,
    pub crossings: Vec<Crossing>,
}

fn sub(a: V2, b: V2) -> V2 {
    [a[0] - b[0], a[1] - b[1]]
}
fn add(a: V2, b: V2) -> V2 {
    [a[0] + b[0], a[1] + b[1]]
}
fn scale(a: V2, s: f32) -> V2 {
    [a[0] * s, a[1] * s]
}
fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}
fn len(a: V2) -> f32 {
    a[0].hypot(a[1])
}

/// The plan distance from `p` to segment `a`-`b`, and the fraction along it.
fn to_segment(p: V2, a: V2, b: V2) -> (f32, f32) {
    let d = sub(b, a);
    let l2 = dot(d, d);
    let t = if l2 > 0. {
        (dot(sub(p, a), d) / l2).clamp(0., 1.)
    } else {
        0.
    };
    (len(sub(p, add(a, scale(d, t)))), t)
}

/// Where segments `a0`-`a1` and `b0`-`b1` cross: the fractions along each,
/// ends included.
fn cross(a0: V2, a1: V2, b0: V2, b1: V2) -> Option<(f32, f32)> {
    let r = sub(a1, a0);
    let s = sub(b1, b0);
    let denom = r[0] * s[1] - r[1] * s[0];
    if denom.abs() < 1e-9 {
        return None;
    }
    let q = sub(b0, a0);
    let t = (q[0] * s[1] - q[1] * s[0]) / denom;
    let u = (q[0] * r[1] - q[1] * r[0]) / denom;
    let e = 1e-4;
    (t >= -e && t <= 1. + e && u >= -e && u <= 1. + e).then_some((t.clamp(0., 1.), u.clamp(0., 1.)))
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h ^= h >> 13;
    h = h.wrapping_mul(0x5bd1_e995);
    h ^= h >> 15;
    (h as f32 / u32::MAX as f32) * 2. - 1.
}

/// Smooth value noise in [-1, 1].
fn noise(p: V2, seed: u32) -> f32 {
    let (fx, fz) = (p[0].floor(), p[1].floor());
    let (x, z) = (fx as i32, fz as i32);
    let (u, v) = (p[0] - fx, p[1] - fz);
    let (u, v) = (u * u * (3. - 2. * u), v * v * (3. - 2. * v));
    let a = hash(x, z, seed) + (hash(x + 1, z, seed) - hash(x, z, seed)) * u;
    let b = hash(x, z + 1, seed) + (hash(x + 1, z + 1, seed) - hash(x, z + 1, seed)) * u;
    a + (b - a) * v
}

fn inside(p: V2, ring: &[V2]) -> bool {
    crate::geom::inside(p, ring)
}

/// The blended field.
struct Field<'s> {
    spec: &'s Spec,
}

impl Field<'_> {
    /// The tensor `(a, b)` at `p`.
    fn tensor(&self, p: V2) -> V2 {
        let mut t = [0f32; 2];
        let grid = |angle: f32| [(2. * angle).cos(), (2. * angle).sin()];
        for e in &self.spec.elements {
            let weight = e.weight.unwrap_or(1.);
            let falloff = |d: f32| match e.decay {
                Some(decay) if decay > 0. => (-(d / decay).powi(2)).exp(),
                _ => 1.,
            };
            let (w, dir) = match e.kind {
                Kind::Grid => {
                    let d = e.at.map_or(0., |at| len(sub(p, at)));
                    (falloff(d), grid(e.angle.to_radians()))
                }
                Kind::Radial => {
                    let Some(at) = e.at else { continue };
                    let [x, y] = sub(p, at);
                    let r2 = x * x + y * y;
                    if r2 < 1e-6 {
                        continue;
                    }
                    (falloff(r2.sqrt()), [(y * y - x * x) / r2, -2. * x * y / r2])
                }
                Kind::Along => {
                    let mut best = (f32::MAX, [1., 0.]);
                    for s in e.line.windows(2) {
                        let (d, _) = to_segment(p, s[0], s[1]);
                        if d < best.0 {
                            let v = sub(s[1], s[0]);
                            best = (d, grid(v[1].atan2(v[0])));
                        }
                    }
                    if best.0 == f32::MAX {
                        continue;
                    }
                    (falloff(best.0), best.1)
                }
            };
            t = add(t, scale(dir, w * weight));
        }
        if let Some(h) = &self.spec.heights
            && let Some(g) = gradient(h, p)
        {
            let r = len(g) * h.weight.unwrap_or(10.);
            if r > 1e-6 {
                let theta = g[1].atan2(g[0]) + std::f32::consts::FRAC_PI_2;
                t = add(t, scale(grid(theta), r));
            }
        }
        if let Some(n) = &self.spec.noise
            && n.scale > 0.
        {
            let turn = 2. * n.amount.to_radians() * noise(scale(p, 1. / n.scale), n.seed);
            let (s, c) = turn.sin_cos();
            t = [t[0] * c - t[1] * s, t[0] * s + t[1] * c];
        }
        t
    }

    /// The unit direction of family `minor` at `p`, the one nearer `prev`.
    fn direction(&self, p: V2, minor: bool, prev: Option<V2>) -> Option<V2> {
        // A radial centre is degenerate: lines stop short of it.
        if self
            .spec
            .elements
            .iter()
            .any(|e| e.kind == Kind::Radial && e.at.is_some_and(|at| len(sub(p, at)) < 8.))
        {
            return None;
        }
        let t = self.tensor(p);
        if len(t) < 1e-4 {
            return None;
        }
        let mut angle = t[1].atan2(t[0]) / 2.;
        if minor {
            angle += std::f32::consts::FRAC_PI_2;
        }
        let d = [angle.cos(), angle.sin()];
        Some(match prev {
            Some(prev) if dot(d, prev) < 0. => scale(d, -1.),
            _ => d,
        })
    }
}

/// A heightfield's gradient at `p` (rise per meter), by central differences.
fn gradient(h: &Heights, p: V2) -> Option<V2> {
    if h.spacing <= 0. || h.width < 2 || h.depth < 2 || h.values.len() < h.width * h.depth {
        return None;
    }
    let at = |q: V2| -> Option<f32> {
        let fx = (q[0] - h.origin[0]) / h.spacing;
        let fz = (q[1] - h.origin[1]) / h.spacing;
        if fx < 0. || fz < 0. || fx > (h.width - 1) as f32 || fz > (h.depth - 1) as f32 {
            return None;
        }
        let (i, j) = (
            (fx as usize).min(h.width - 2),
            (fz as usize).min(h.depth - 2),
        );
        let (u, v) = (fx - i as f32, fz - j as f32);
        let v00 = h.values[j * h.width + i];
        let v10 = h.values[j * h.width + i + 1];
        let v01 = h.values[(j + 1) * h.width + i];
        let v11 = h.values[(j + 1) * h.width + i + 1];
        Some(v00 * (1. - u) * (1. - v) + v10 * u * (1. - v) + v01 * (1. - u) * v + v11 * u * v)
    };
    let e = h.spacing;
    let gx = (at([p[0] + e, p[1]])? - at([p[0] - e, p[1]])?) / (2. * e);
    let gz = (at([p[0], p[1] + e])? - at([p[0], p[1] - e])?) / (2. * e);
    Some([gx, gz])
}

/// Points of traced lines filed by cell, per family, for spacing tests.
struct Points {
    cell: f32,
    cells: HashMap<(i32, i32), Vec<(V2, usize)>>,
}

impl Points {
    fn new(cell: f32) -> Self {
        Points {
            cell,
            cells: HashMap::new(),
        }
    }
    fn key(&self, p: V2) -> (i32, i32) {
        (
            (p[0] / self.cell).floor() as i32,
            (p[1] / self.cell).floor() as i32,
        )
    }
    fn add(&mut self, p: V2, line: usize) {
        let k = self.key(p);
        self.cells.entry(k).or_default().push((p, line));
    }
    /// Whether a point of a line other than `skip` lies within `d` of `p`.
    fn near(&self, p: V2, d: f32, skip: Option<usize>) -> bool {
        let r = (d / self.cell).ceil() as i32;
        let (cx, cz) = self.key(p);
        for i in cx - r..=cx + r {
            for j in cz - r..=cz + r {
                if let Some(list) = self.cells.get(&(i, j)) {
                    for (q, line) in list {
                        if Some(*line) != skip && len(sub(*q, p)) < d {
                            return true;
                        }
                    }
                }
            }
        }
        false
    }
}

/// Segments of accepted lines by cell, for lookahead and crossings.
struct Segments {
    cell: f32,
    cells: HashMap<(i32, i32), Vec<(usize, usize)>>,
}

impl Segments {
    fn new(cell: f32) -> Self {
        Segments {
            cell,
            cells: HashMap::new(),
        }
    }
    fn keys(&self, a: V2, b: V2) -> impl Iterator<Item = (i32, i32)> + use<> {
        let c = self.cell;
        let (x0, x1) = (
            (a[0].min(b[0]) / c).floor() as i32,
            (a[0].max(b[0]) / c).floor() as i32,
        );
        let (z0, z1) = (
            (a[1].min(b[1]) / c).floor() as i32,
            (a[1].max(b[1]) / c).floor() as i32,
        );
        (x0..=x1).flat_map(move |i| (z0..=z1).map(move |j| (i, j)))
    }
    fn add_line(&mut self, line: usize, points: &[V2]) {
        for k in 0..points.len().saturating_sub(1) {
            for key in self.keys(points[k], points[k + 1]) {
                self.cells.entry(key).or_default().push((line, k));
            }
        }
    }
    /// The first crossing of `a`-`b` with an accepted segment: fraction along
    /// `a`-`b` and the point.
    fn first_crossing(&self, lines: &[Line], a: V2, b: V2) -> Option<(f32, V2)> {
        let mut best: Option<(f32, V2)> = None;
        for key in self.keys(a, b) {
            for &(line, k) in self.cells.get(&key).into_iter().flatten() {
                let (p, q) = (lines[line].points[k], lines[line].points[k + 1]);
                if let Some((t, _)) = cross(a, b, p, q)
                    && t > 1e-3
                    && best.is_none_or(|(bt, _)| t < bt)
                {
                    best = Some((t, add(a, scale(sub(b, a), t))));
                }
            }
        }
        best
    }
}

impl Segments {
    /// As `first_crossing`, leaving out line `skip`.
    fn first_crossing_skip(&self, lines: &[Line], a: V2, b: V2, skip: usize) -> Option<(f32, V2)> {
        let mut best: Option<(f32, V2)> = None;
        for key in self.keys(a, b) {
            for &(line, k) in self.cells.get(&key).into_iter().flatten() {
                if line == skip {
                    continue;
                }
                let (p, q) = (lines[line].points[k], lines[line].points[k + 1]);
                if let Some((t, _)) = cross(a, b, p, q)
                    && best.is_none_or(|(bt, _)| t < bt)
                {
                    best = Some((t, add(a, scale(sub(b, a), t))));
                }
            }
        }
        best
    }
}

/// Whether a line other than `skip` passes within `d` of `p`.
fn segments_near(segments: &Segments, lines: &[Line], p: V2, d: f32, skip: usize) -> bool {
    let lo = sub(p, [d, d]);
    let hi = add(p, [d, d]);
    segments.keys(lo, hi).any(|key| {
        segments
            .cells
            .get(&key)
            .into_iter()
            .flatten()
            .any(|&(line, k)| {
                line != skip
                    && to_segment(p, lines[line].points[k], lines[line].points[k + 1]).0 < d
            })
    })
}

/// The nearest point within `d` of `p` on a line other than `skip`, not
/// behind `dir`.
fn nearest_on(
    segments: &Segments,
    lines: &[Line],
    p: V2,
    d: f32,
    skip: usize,
    dir: V2,
) -> Option<V2> {
    let lo = sub(p, [d, d]);
    let hi = add(p, [d, d]);
    let mut best: Option<(f32, V2)> = None;
    for key in segments.keys(lo, hi) {
        for &(line, k) in segments.cells.get(&key).into_iter().flatten() {
            if line == skip {
                continue;
            }
            let (a, b) = (lines[line].points[k], lines[line].points[k + 1]);
            let (dist, t) = to_segment(p, a, b);
            let at = add(a, scale(sub(b, a), t));
            if dist < d && dot(sub(at, p), dir) > 0.5 * dist && best.is_none_or(|(bd, _)| dist < bd)
            {
                best = Some((dist, at));
            }
        }
    }
    best.map(|(_, at)| at)
}

#[derive(PartialEq)]
enum Stop {
    Bounds,
    Blocked,
    Spaced,
}

struct Tracer<'s> {
    spec: &'s Spec,
    field: Field<'s>,
    step: f32,
    lookahead: f32,
    max_length: f32,
}

impl Tracer<'_> {
    fn open(&self, p: V2) -> bool {
        inside(p, &self.spec.bounds) && !self.spec.avoid.iter().any(|r| inside(p, r))
    }

    /// One way from `seed`: the points after it and why it stopped.
    #[allow(clippy::too_many_arguments)]
    fn half(
        &self,
        seed: V2,
        minor: bool,
        start: V2,
        own: &mut Points,
        family: &Points,
        segments: &Segments,
        lines: &[Line],
        test: f32,
    ) -> Vec<V2> {
        let mut out = Vec::new();
        let mut p = seed;
        let mut prev = Some(start);
        let mut travelled = 0.;
        let h = self.step;
        // Its own points count once they are this many steps behind.
        let lag = (test / h).ceil() as usize + 2;
        let stop = loop {
            let Some(d1) = self.field.direction(p, minor, prev) else {
                break Stop::Blocked;
            };
            let mid = add(p, scale(d1, h / 2.));
            let Some(d2) = self.field.direction(mid, minor, Some(d1)) else {
                break Stop::Blocked;
            };
            let next = add(p, scale(d2, h));
            if !self.open(next) {
                break Stop::Bounds;
            }
            // Its own older points, behind a window, count as another line:
            // a loop closes there.
            if family.near(next, test, None) || own.near(next, test, None) {
                break Stop::Spaced;
            }
            travelled += h;
            if travelled > self.max_length {
                break Stop::Spaced;
            }
            out.push(next);
            if out.len() > lag {
                own.add(out[out.len() - 1 - lag], 0);
            }
            prev = Some(d2);
            p = next;
        };
        // Look on for a line to end on.
        if stop == Stop::Spaced && self.lookahead > 0. {
            let mut q = p;
            let mut dir = prev;
            let mut gone = 0.;
            let mut extra = Vec::new();
            while gone < self.lookahead {
                let Some(d) = self.field.direction(q, minor, dir) else {
                    break;
                };
                let next = add(q, scale(d, h));
                if !self.open(next) {
                    break;
                }
                if let Some((_, at)) = segments.first_crossing(lines, q, next) {
                    extra.push(at);
                    out.extend(extra);
                    return out;
                }
                extra.push(next);
                q = next;
                dir = Some(d);
                gone += h;
            }
        }
        out
    }
}

fn length_of(points: &[V2]) -> f32 {
    points.windows(2).map(|w| len(sub(w[1], w[0]))).sum()
}

/// Douglas-Peucker within `tolerance`.
fn simplify(points: &[V2], tolerance: f32) -> Vec<V2> {
    if points.len() < 3 {
        return points.to_vec();
    }
    let mut keep = vec![false; points.len()];
    keep[0] = true;
    keep[points.len() - 1] = true;
    let mut stack = vec![(0, points.len() - 1)];
    while let Some((a, b)) = stack.pop() {
        let mut far = (0., a);
        for k in a + 1..b {
            let (d, _) = to_segment(points[k], points[a], points[b]);
            if d > far.0 {
                far = (d, k);
            }
        }
        if far.0 > tolerance {
            keep[far.1] = true;
            stack.push((a, far.1));
            stack.push((far.1, b));
        }
    }
    points
        .iter()
        .zip(keep)
        .filter_map(|(p, k)| k.then_some(*p))
        .collect()
}

/// The part of a path from `from` to `to` meters along it.
fn cut(points: &[V2], from: f32, to: f32) -> Vec<V2> {
    let mut out = Vec::new();
    let mut s = 0.;
    for w in points.windows(2) {
        let l = len(sub(w[1], w[0]));
        let (s0, s1) = (s, s + l);
        let at = |x: f32| {
            add(
                w[0],
                scale(sub(w[1], w[0]), if l > 0. { (x - s0) / l } else { 0. }),
            )
        };
        if s1 >= from && s0 <= to {
            if out.is_empty() {
                out.push(at(from.max(s0)));
            }
            if s1 <= to {
                out.push(w[1]);
            } else {
                out.push(at(to));
            }
        }
        s = s1;
    }
    out.dedup_by(|a, b| len(sub(*a, *b)) < 1e-4);
    out
}

/// Every crossing between lines, with how far along each.
fn crossings(lines: &[Line]) -> Vec<Crossing> {
    let mut segments = Segments::new(25.);
    for (n, line) in lines.iter().enumerate() {
        segments.add_line(n, &line.points);
    }
    let along: Vec<Vec<f32>> = lines
        .iter()
        .map(|l| {
            let mut s = vec![0.];
            for w in l.points.windows(2) {
                s.push(s.last().unwrap() + len(sub(w[1], w[0])));
            }
            s
        })
        .collect();
    let mut found: Vec<Crossing> = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for (a, line) in lines.iter().enumerate() {
        for k in 0..line.points.len().saturating_sub(1) {
            let (p, q) = (line.points[k], line.points[k + 1]);
            for key in segments.keys(p, q) {
                for &(b, m) in segments.cells.get(&key).into_iter().flatten() {
                    if b <= a || !seen.insert((a, k, b, m)) {
                        continue;
                    }
                    let (r, s) = (lines[b].points[m], lines[b].points[m + 1]);
                    if let Some((t, u)) = cross(p, q, r, s) {
                        let at = add(p, scale(sub(q, p), t));
                        let sa = along[a][k] + len(sub(q, p)) * t;
                        let sb = along[b][m] + len(sub(s, r)) * u;
                        // A crossing on a shared vertex shows up twice.
                        if found
                            .iter()
                            .any(|c| c.a == a && c.b == b && len(sub(c.at, at)) < 0.5)
                        {
                            continue;
                        }
                        found.push(Crossing {
                            a,
                            b,
                            at,
                            along_a: sa,
                            along_b: sb,
                        });
                    }
                }
            }
        }
    }
    found
}

pub(crate) fn layout(spec: &Spec) -> Layout {
    let step = spec.step.unwrap_or(1.).max(0.25);
    let levels: Vec<f32> = if spec.levels.is_empty() {
        vec![60.]
    } else {
        spec.levels
            .iter()
            .map(|l| l.spacing.max(step * 4.))
            .collect()
    };
    let finest = levels.iter().copied().fold(f32::MAX, f32::min);
    let tracer = Tracer {
        spec,
        field: Field { spec },
        step,
        lookahead: spec.lookahead.unwrap_or(40.),
        max_length: spec.max_length.unwrap_or(3000.),
    };
    let min_length = spec.min_length.unwrap_or(30.);
    let mut lines: Vec<Line> = Vec::new();
    let mut families = [Points::new(finest / 2.), Points::new(finest / 2.)];
    let mut segments = Segments::new(25.);
    let mut seeds: VecDeque<(V2, bool)> = VecDeque::new();
    let first: Vec<V2> = if spec.seeds.is_empty() {
        let mut found: Vec<V2> = spec.elements.iter().filter_map(|e| e.at).collect();
        let n = spec.bounds.len().max(1) as f32;
        let middle = spec
            .bounds
            .iter()
            .fold([0., 0.], |m, p| add(m, scale(*p, 1. / n)));
        found.insert(0, middle);
        found
    } else {
        spec.seeds.clone()
    };
    for (n, level) in levels.iter().enumerate() {
        let test = level / 2.;
        if n == 0 {
            for s in &first {
                seeds.push_back((*s, false));
                seeds.push_back((*s, true));
            }
        } else {
            // Finer lines start along every line so far, across it.
            for line in &lines {
                for s in along_every(&line.points, *level) {
                    seeds.push_back((s, line.major));
                }
            }
        }
        let mut tries = 0;
        let mut filled = false;
        loop {
            let Some((seed, minor)) = seeds.pop_front() else {
                // Fill what the lines so far did not reach from a lattice.
                if filled {
                    break;
                }
                filled = true;
                for p in lattice(&spec.bounds, *level) {
                    seeds.push_back((p, false));
                    seeds.push_back((p, true));
                }
                continue;
            };
            tries += 1;
            if tries > 20_000 || lines.len() > 2_000 {
                break;
            }
            let family = &families[usize::from(minor)];
            if !tracer.open(seed) || family.near(seed, level * 0.9, None) {
                continue;
            }
            let Some(d0) = tracer.field.direction(seed, minor, None) else {
                continue;
            };
            // Trace forward, then back, against the points so far and its
            // own forward half, so the two halves do not count each other.
            let mut own = Points::new(finest / 2.);
            let fwd = tracer.half(seed, minor, d0, &mut own, family, &segments, &lines, test);
            // The back half also keeps off the forward half, past the seed.
            let skip = (test / step).ceil() as usize + 2;
            let mut own = Points::new(finest / 2.);
            for p in fwd.iter().skip(skip) {
                own.add(*p, 0);
            }
            let back = tracer.half(
                seed,
                minor,
                scale(d0, -1.),
                &mut own,
                family,
                &segments,
                &lines,
                test,
            );
            let mut points: Vec<V2> = back.into_iter().rev().collect();
            points.push(seed);
            points.extend(fwd);
            if length_of(&points) < min_length {
                continue;
            }
            let id = lines.len();
            for p in &points {
                families[usize::from(minor)].add(*p, id);
            }
            segments.add_line(id, &points);
            for s in along_every(&points, *level) {
                seeds.push_back((s, !minor));
            }
            lines.push(Line {
                points,
                level: n as u32 + 1,
                major: !minor,
            });
        }
        seeds.clear();
    }
    // Dead ends inside the area reach on to the line ahead of them, or
    // bend to the nearest one within reach.
    let reach = spec.connect.unwrap_or(finest * 1.5);
    if reach > 0. {
        let mut segments = Segments::new(25.);
        for (n, line) in lines.iter().enumerate() {
            segments.add_line(n, &line.points);
        }
        for n in 0..lines.len() {
            for end in [false, true] {
                let pts = &lines[n].points;
                if pts.len() < 2 {
                    continue;
                }
                let (p, q) = if end {
                    (pts[pts.len() - 1], pts[pts.len() - 2])
                } else {
                    (pts[0], pts[1])
                };
                let ahead = sub(p, q);
                let l = len(ahead);
                if l < 1e-4 {
                    continue;
                }
                let dir = scale(ahead, 1. / l);
                // Already ending on a line, or at the edge.
                if !tracer.open(add(p, scale(dir, step * 2.)))
                    || segments_near(&segments, &lines, p, step * 1.5, n)
                {
                    continue;
                }
                let far = add(p, scale(dir, reach));
                let hit = segments
                    .first_crossing_skip(&lines, add(p, scale(dir, 0.1)), far, n)
                    .map(|(_, at)| at)
                    .or_else(|| nearest_on(&segments, &lines, p, reach * 0.6, n, dir));
                if let Some(at) = hit
                    && tracer.open(scale(add(p, at), 0.5))
                {
                    let line = &mut lines[n].points;
                    if end {
                        line.push(at);
                    } else {
                        line.insert(0, at);
                    }
                }
            }
        }
    }
    let tolerance = spec.simplify.unwrap_or(1.);
    for line in &mut lines {
        line.points = simplify(&line.points, tolerance);
    }
    // An end that stops just short of another line meets it, as drawing
    // would snap it there.
    let join = spec.join.unwrap_or(6.);
    for n in 0..lines.len() {
        for end in [0, 1] {
            let k = if end == 0 {
                0
            } else {
                lines[n].points.len() - 1
            };
            let p = lines[n].points[k];
            let mut best: Option<(f32, V2)> = None;
            for (m, other) in lines.iter().enumerate() {
                if m == n {
                    continue;
                }
                for w in other.points.windows(2) {
                    let (d, t) = to_segment(p, w[0], w[1]);
                    if d > 1e-3 && d < join && best.is_none_or(|(b, _)| d < b) {
                        best = Some((d, add(w[0], scale(sub(w[1], w[0]), t))));
                    }
                }
            }
            if let Some((_, q)) = best {
                lines[n].points[k] = q;
            }
        }
    }
    // Tidy until every piece between two crossings, and every dead-end
    // tail, is long enough for the intersections at its ends: cut short
    // tails, drop the finer line at a crossing too near another, and drop
    // lines crossing nothing.
    let gap = spec.min_gap.unwrap_or(30.);
    let stub = spec.stub.unwrap_or(gap).max(gap);
    let least = spec.min_crossings.unwrap_or(1);
    for _ in 0..200 {
        let found = crossings(&lines);
        let mut stops: Vec<Vec<(f32, usize)>> = vec![Vec::new(); lines.len()];
        for (k, c) in found.iter().enumerate() {
            stops[c.a].push((c.along_a, k));
            stops[c.b].push((c.along_b, k));
        }
        let mut changed = false;
        // A line crossing too few others goes; the shortest first.
        let mut drop: Option<usize> = (0..lines.len())
            .filter(|n| stops[*n].len() < least.max(1))
            .min_by(|a, b| length_of(&lines[*a].points).total_cmp(&length_of(&lines[*b].points)));
        if drop.is_none() {
            'look: for (n, list) in stops.iter_mut().enumerate() {
                list.sort_by(|a, b| a.0.total_cmp(&b.0));
                for w in list.windows(2) {
                    if w[1].0 - w[0].0 < gap {
                        // The finer, then shorter, line of the three goes.
                        let (c0, c1) = (&found[w[0].1], &found[w[1].1]);
                        let mut pick = [n, c0.a + c0.b - n, c1.a + c1.b - n];
                        pick.sort_by(|x, y| {
                            lines[*y].level.cmp(&lines[*x].level).then(
                                length_of(&lines[*x].points)
                                    .total_cmp(&length_of(&lines[*y].points)),
                            )
                        });
                        drop = Some(pick[0]);
                        break 'look;
                    }
                }
            }
        }
        if let Some(n) = drop {
            lines.remove(n);
            continue;
        }
        for (n, list) in stops.iter().enumerate() {
            let total = length_of(&lines[n].points);
            let first = list[0].0;
            let last = list[list.len() - 1].0;
            let from = if first > 0.5 && first < stub {
                first
            } else {
                0.
            };
            let to = if total - last > 0.5 && total - last < stub {
                last
            } else {
                total
            };
            if from > 0. || to < total {
                lines[n].points = cut(&lines[n].points, from, to);
                changed = true;
            }
        }
        if !changed {
            return Layout {
                lines,
                crossings: found,
            };
        }
    }
    let crossings = crossings(&lines);
    Layout { lines, crossings }
}

/// Points `every` meters apart over a ring's box, nearest its middle first.
fn lattice(ring: &[V2], every: f32) -> Vec<V2> {
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in ring {
        lo = [lo[0].min(p[0]), lo[1].min(p[1])];
        hi = [hi[0].max(p[0]), hi[1].max(p[1])];
    }
    let middle = scale(add(lo, hi), 0.5);
    let mut out = Vec::new();
    let mut x = lo[0] + every / 2.;
    while x < hi[0] {
        let mut z = lo[1] + every / 2.;
        while z < hi[1] {
            out.push([x, z]);
            z += every;
        }
        x += every;
    }
    out.sort_by(|a, b| len(sub(*a, middle)).total_cmp(&len(sub(*b, middle))));
    out
}

/// Points every `every` meters along a path, its ends left out.
fn along_every(points: &[V2], every: f32) -> Vec<V2> {
    let total = length_of(points);
    let mut out = Vec::new();
    let mut s = every;
    while s < total - every * 0.5 {
        if let Some(p) = cut(points, s, s).first() {
            out.push(*p);
        }
        s += every;
    }
    out
}

pub(crate) fn add_native(lua: &Lua, geo: &Table) -> mlua::Result<()> {
    geo.set(
        "streamlines",
        lua.create_function(|lua, spec: Value| {
            let spec: Spec =
                serde_json::from_value(read(lua, spec)?).map_err(mlua::Error::external)?;
            if spec.bounds.len() < 3 {
                return Err(mlua::Error::runtime("streamlines need a bounds ring"));
            }
            let mut out = layout(&spec);
            // One-based, as Luau indexes the lines.
            for c in &mut out.crossings {
                c.a += 1;
                c.b += 1;
            }
            give(lua, &out)
        })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(half: f32) -> Vec<V2> {
        vec![[-half, -half], [half, -half], [half, half], [-half, half]]
    }

    fn spec(elements: serde_json::Value) -> Spec {
        serde_json::from_value(serde_json::json!({
            "bounds": square(300.),
            "elements": elements,
            "levels": [{"spacing": 120}, {"spacing": 60}],
        }))
        .unwrap()
    }

    #[test]
    fn a_grid_field_gives_crossing_straight_lines() {
        let out = layout(&spec(serde_json::json!([{"kind": "grid", "angle": 0}])));
        assert!(out.lines.len() >= 8, "{} lines", out.lines.len());
        // Straight: simplified to their ends.
        assert!(out.lines.iter().all(|l| l.points.len() <= 3));
        assert!(out.crossings.len() >= 16, "{}", out.crossings.len());
        // Every line crosses something.
        for n in 0..out.lines.len() {
            assert!(out.crossings.iter().any(|c| c.a == n || c.b == n));
        }
        // Lines of one family keep apart.
        for (i, a) in out.lines.iter().enumerate() {
            for b in &out.lines[i + 1..] {
                if a.major == b.major {
                    let gap = a
                        .points
                        .iter()
                        .map(|p| {
                            b.points
                                .windows(2)
                                .map(|w| to_segment(*p, w[0], w[1]).0)
                                .fold(f32::MAX, f32::min)
                        })
                        .fold(f32::MAX, f32::min);
                    assert!(gap > 25., "{gap}");
                }
            }
        }
    }

    #[test]
    fn a_radial_field_rings_its_centre() {
        let out = layout(&spec(
            serde_json::json!([{"kind": "radial", "at": [0, 0], "decay": 400}]),
        ));
        // Some major line curves round the centre at a steady distance.
        let ring = out.lines.iter().filter(|l| l.major).any(|l| {
            let r: Vec<f32> = l.points.iter().map(|p| len(*p)).collect();
            let (lo, hi) = r
                .iter()
                .fold((f32::MAX, 0f32), |(a, b), x| (a.min(*x), b.max(*x)));
            l.points.len() > 5 && lo > 30. && hi - lo < 0.15 * hi
        });
        assert!(ring, "no ring among {} lines", out.lines.len());
    }

    #[test]
    fn contour_lines_follow_a_slope() {
        // Rising to +X: major lines run along Z, across the slope.
        let (w, d) = (61, 61);
        let values: Vec<f32> = (0..w * d).map(|i| (i % w) as f32 * 1.0).collect();
        let spec: Spec = serde_json::from_value(serde_json::json!({
            "bounds": square(100.),
            "heights": {"origin": [-120, -120], "spacing": 4, "width": w, "depth": d, "values": values},
            "levels": [{"spacing": 50}],
        }))
        .unwrap();
        let out = layout(&spec);
        let major: Vec<&Line> = out.lines.iter().filter(|l| l.major).collect();
        assert!(!major.is_empty());
        for l in major {
            let v = sub(*l.points.last().unwrap(), l.points[0]);
            assert!(v[0].abs() < 0.05 * len(v), "{v:?}");
        }
    }

    #[test]
    fn crossings_lie_on_both_lines() {
        let mut s = spec(serde_json::json!([{"kind": "grid", "angle": 20}]));
        s.noise = Some(Noise {
            amount: 25.,
            scale: 150.,
            seed: 4,
        });
        let out = layout(&s);
        for c in &out.crossings {
            for (n, along) in [(c.a, c.along_a), (c.b, c.along_b)] {
                let p = cut(&out.lines[n].points, along, along)[0];
                assert!(len(sub(p, c.at)) < 0.05, "{p:?} {:?}", c.at);
            }
        }
    }
}
