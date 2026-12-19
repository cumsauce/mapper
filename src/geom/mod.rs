//! Generic geometry natives every script and generator gets. They know no
//! plugin: rings, paths, curves, terrains and grids. Plugins decide what to
//! build and call these for the heavy loops.
//!
//! - [`geo`]: `geo.transform`, `area`, `inside`, `length`, `longest`, `inset`,
//!   `nearest` and `faces`.
//! - `curve` ([`curve`]): alignments of straights, clothoids and arcs.
//! - `terrain` ([`terrain`]): `level`, `carve` and `route` over a heightfield.
//! - `grid` ([`grid`]): flood and walk over a plan.
use crate::{
    Transform,
    generate::draw::{self, V2, V3, add, cross, dot, length, right, scale, sub, unit},
    geometry::{transformed, untransformed},
    script::read,
};
use mlua::{Lua, Table, Value};

pub(crate) mod contour;
pub(crate) mod curve;
pub(crate) mod faces;
pub(crate) mod flood_trace;
pub(crate) mod grid;
pub(crate) mod rings;
pub(crate) mod simplify;
pub(crate) mod skeleton;
pub(crate) mod stone;
pub(crate) mod streets;
pub(crate) mod terrain;

/// The `geo` natives (see [`crate::api`]).
pub(crate) const GEO: &[crate::api::Luau] = &[
    crate::api::luau(
        "geo.transform",
        "(p: Vec3, t: Transform) -> Vec3",
        "A point moved by a transform.",
    ),
    crate::api::luau(
        "geo.untransform",
        "(p: Vec3, t: Transform) -> Vec3",
        "The local point a transform moves to `p`: world to local.",
    ),
    crate::api::luau(
        "geo.area",
        "(ring: Ring) -> number",
        "The plan area of a ring, in square meters.",
    ),
    crate::api::luau(
        "geo.inside",
        "(p: Vec2, ring: Ring) -> boolean",
        "Whether a plan point is inside a ring.",
    ),
    crate::api::luau(
        "geo.length",
        "(a: Vec2, b: Vec2) -> number",
        "The plan distance between two points.",
    ),
    crate::api::luau(
        "geo.longest",
        "(ring: Ring) -> number",
        "The one-based corner that starts the ring's longest side.",
    ),
    crate::api::luau(
        "geo.inset",
        "(ring: Ring, by: number) -> Ring?",
        "The ring moved inwards by `by` meters, or nil if it loses its shape.",
    ),
    crate::api::luau(
        "geo.nearest",
        "(points: {Vec3}, p: Vec2) -> (number, number, Vec3)",
        "The distance, segment plus fraction (from 0) and point of a path nearest a plan point.",
    ),
    crate::api::luau(
        "geo.near_ring",
        "(ring: {Vec2}, points: {Vec2}) -> ({number}, {number}, {number})",
        "For each plan point, the side of a closed ring nearest it: the one-based corner the side starts at, how far along it (0 to 1) and the distance. One call for thousands of points.",
    ),
    crate::api::luau(
        "geo.faces",
        "(edges: {FaceEdge}) -> {Face}",
        "The faces a planar graph encloses, largest first.",
    ),
];

/// Shapes the `geo` natives take and give.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "FaceEdge",
        "{ id: string, a: string, b: string, points: {Vec3}, inset: number? }",
        "An edge of a planar graph between nodes `a` and `b`, pulled in by `inset` on each side.",
    ),
    crate::api::shape(
        "Face",
        "{ corners: Ring, area_m2: number, y: number, ids: {string} }",
        "A face of a planar graph: its corners, area, height and the edges around it.",
    ),
];

/// The side of a closed ring nearest `p`: the corner it starts at, how far
/// along it and the distance. The first of equally near sides.
fn near_ring(ring: &[[f64; 2]], p: [f64; 2]) -> (usize, f64, f64) {
    let mut best = (0, 0., f64::INFINITY);
    for (i, a) in ring.iter().enumerate() {
        let b = ring[(i + 1) % ring.len()];
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len2 = dx * dx + dz * dz;
        let t = if len2 > 1e-12 {
            (((p[0] - a[0]) * dx + (p[1] - a[1]) * dz) / len2).clamp(0., 1.)
        } else {
            0.
        };
        let (ex, ez) = (a[0] + dx * t - p[0], a[1] + dz * t - p[1]);
        let gap = (ex * ex + ez * ez).sqrt();
        if gap < best.2 {
            best = (i, t, gap);
        }
    }
    best
}

fn fail(error: impl ToString) -> mlua::Error {
    mlua::Error::runtime(error.to_string())
}

pub(crate) fn inside(p: V2, ring: &[V2]) -> bool {
    let mut yes = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            yes = !yes;
        }
    }
    yes
}

/// Where `p` falls nearest on a path: distance, segment plus fraction and
/// the point there.
pub(crate) fn nearest(path: &[V3], p: V2) -> (f32, f32, V3) {
    let flat = |q: V3| [q[0], q[2]];
    let mut best = (f32::INFINITY, 0., path[0]);
    for (i, w) in path.windows(2).enumerate() {
        let (a, b) = (flat(w[0]), flat(w[1]));
        let ab = sub(b, a);
        let t = (dot(sub(p, a), ab) / dot(ab, ab).max(1e-9)).clamp(0., 1.);
        let q: V3 = std::array::from_fn(|k| w[0][k] + (w[1][k] - w[0][k]) * t);
        let d = length(sub(p, flat(q)));
        if d < best.0 {
            best = (d, i as f32 + t, q);
        }
    }
    best
}

/// The ring moved `by` meters inwards (to the right of its edges), if it
/// keeps its shape.
fn inset(ring: &[V2], by: f32) -> Option<Vec<V2>> {
    let n = ring.len();
    let moved: Vec<V2> = (0..n)
        .map(|i| {
            let (a, b, c) = (ring[(i + n - 1) % n], ring[i], ring[(i + 1) % n]);
            let (u, v) = (unit(sub(b, a)), unit(sub(c, b)));
            let (p, q) = (add(b, scale(right(u), by)), add(b, scale(right(v), by)));
            let turn = cross(u, v);
            if turn.abs() < 0.05 {
                p
            } else {
                add(p, scale(u, cross(sub(q, p), v) / turn))
            }
        })
        .collect();
    let kept = (0..n).all(|i| {
        let j = (i + 1) % n;
        dot(sub(moved[j], moved[i]), sub(ring[j], ring[i])) > 0.
    });
    (kept && draw::area(&moved) > 4.).then_some(moved)
}

/// One-based index of the corner that starts the longest side; ties go to
/// the last, with single-precision lengths.
fn longest(ring: &[V2]) -> usize {
    (0..ring.len())
        .max_by(|&a, &b| {
            let side = |i: usize| length(sub(ring[(i + 1) % ring.len()], ring[i]));
            side(a).total_cmp(&side(b))
        })
        .unwrap_or(0)
        + 1
}

/// Installs the globals that need no map: `curve` and `grid`.
pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    curve::install(lua)?;
    grid::install(lua)
}

/// The `geo` table: what needs no map.
pub(crate) fn geo(lua: &Lua) -> mlua::Result<Table> {
    let geo = lua.create_table()?;
    geo.set(
        "transform",
        lua.create_function(|lua, (p, transform): (V3, Value)| {
            let transform: Transform =
                serde_json::from_value(read(lua, transform)?).map_err(fail)?;
            Ok(transformed(p, &transform))
        })?,
    )?;
    geo.set(
        "untransform",
        lua.create_function(|lua, (p, transform): (V3, Value)| {
            let transform: Transform =
                serde_json::from_value(read(lua, transform)?).map_err(fail)?;
            Ok(untransformed(p, &transform))
        })?,
    )?;
    geo.set(
        "area",
        lua.create_function(|_, ring: Vec<V2>| Ok(draw::area(&ring)))?,
    )?;
    geo.set(
        "inside",
        lua.create_function(|_, (p, ring): (V2, Vec<V2>)| Ok(inside(p, &ring)))?,
    )?;
    // `geo.length(a, b)`: the distance between two plan points, single precision.
    geo.set(
        "length",
        lua.create_function(|_, (a, b): (V2, V2)| Ok(length(sub(b, a))))?,
    )?;
    // `geo.longest(ring)`: the one-based corner starting the longest side.
    geo.set(
        "longest",
        lua.create_function(|_, ring: Vec<V2>| Ok(longest(&ring)))?,
    )?;
    // `geo.inset(ring, by)`: the ring moved inwards, or nil if it loses its shape.
    geo.set(
        "inset",
        lua.create_function(|_, (ring, by): (Vec<V2>, f32)| Ok(inset(&ring, by)))?,
    )?;
    // `geo.nearest(points, p)`: distance, segment plus fraction and the point
    // on a path of `[x, y, z]` points nearest `[x, z]`.
    geo.set(
        "nearest",
        lua.create_function(|_, (points, p): (Vec<V3>, V2)| {
            if points.is_empty() {
                return Err(fail("nearest needs a path of at least one point"));
            }
            Ok(nearest(&points, p))
        })?,
    )?;
    geo.set(
        "near_ring",
        lua.create_function(|_, (ring, points): (Vec<[f64; 2]>, Vec<[f64; 2]>)| {
            if ring.is_empty() {
                return Err(fail("near_ring needs a ring of at least one point"));
            }
            let (mut sides, mut along, mut gaps) = (Vec::new(), Vec::new(), Vec::new());
            for p in points {
                let (side, t, gap) = near_ring(&ring, p);
                sides.push(side + 1);
                along.push(t);
                gaps.push(gap);
            }
            Ok((sides, along, gaps))
        })?,
    )?;
    geo.set(
        "faces",
        lua.create_function(|lua, edges: Value| faces::faces(lua, edges))?,
    )?;
    skeleton::add(lua, &geo)?;
    flood_trace::add(lua, &geo)?;
    streets::add_native(lua, &geo)?;
    rings::add(lua, &geo)?;
    Ok(geo)
}
