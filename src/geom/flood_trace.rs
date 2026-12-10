//! `geo.flood_trace(spec)`: the walk grid of `grid.flood`, traced. A grid
//! over `[0, width] x [0, depth]` is flooded breadth first from `starts`
//! through every cell that keeps `clear` from each segment, stays out of the
//! `boxes` and `edge` inside the plan. For each target it reaches the result
//! holds a shortest way there from a start, as cell centres with the points
//! along straight runs left out; with `outline` it also holds the outlines of
//! the reached area: the reached cells, grown by `grow` meters (in whole
//! cells, square), traced round their edges and simplified within
//! `simplify` meters. Outer outlines wind with positive area, holes the
//! other way; the largest comes first.
use crate::script::{give, read};
use mlua::{Lua, Table, Value};
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::{HashMap, VecDeque};

type V2 = [f32; 2];

/// The `geo.flood_trace` native (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "geo.flood_trace",
    "(spec: TraceSpec) -> { reached: {boolean}, paths: {TracePath}, rings: {Ring} }",
    "The walk grid of `grid.flood` traced: a shortest way from a start to each target it reaches, and with `outline` the outlines of the reached area grown by `grow` and simplified within `simplify`.",
)];

/// Shapes `geo.flood_trace` takes and gives.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "TraceSpec",
        "{ width: number, depth: number, cell: number, edge: number, clear: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, outline: boolean?, grow: number?, simplify: number? }",
        "A walk grid as in `GridSpec` (boxes `[x0, x1, z0, z1]`), for `geo.flood_trace`.",
    ),
    crate::api::shape(
        "TracePath",
        "{ target: number, points: {Vec2} }",
        "The way to target number `target`, from a start's cell to its cell.",
    ),
];

/// A list that Luau may give as an empty table, which reads as a map.
fn list<'de, D, T>(de: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: serde::de::DeserializeOwned,
{
    let value = serde_json::Value::deserialize(de)?;
    match value {
        serde_json::Value::Object(map) if map.is_empty() => Ok(Vec::new()),
        serde_json::Value::Null => Ok(Vec::new()),
        other => serde_json::from_value(other).map_err(serde::de::Error::custom),
    }
}

#[derive(Deserialize)]
struct Spec {
    width: f32,
    depth: f32,
    cell: f32,
    edge: f32,
    clear: f32,
    #[serde(default, deserialize_with = "list")]
    segments: Vec<[V2; 2]>,
    #[serde(default, deserialize_with = "list")]
    boxes: Vec<[f32; 4]>,
    #[serde(default, deserialize_with = "list")]
    starts: Vec<V2>,
    #[serde(default, deserialize_with = "list")]
    targets: Vec<V2>,
    #[serde(default)]
    outline: bool,
    #[serde(default)]
    grow: f32,
    #[serde(default)]
    simplify: f32,
}

#[derive(Serialize, Debug)]
struct TracePath {
    target: usize,
    points: Vec<V2>,
}

#[derive(Serialize, Debug)]
struct Traced {
    reached: Vec<bool>,
    paths: Vec<TracePath>,
    rings: Vec<Vec<V2>>,
}

fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

const NONE: u32 = u32::MAX;

struct Grid {
    columns: usize,
    rows: usize,
    cell: f32,
    /// The cell each reached cell was reached from (itself for a start).
    from: Vec<u32>,
}

impl Grid {
    fn at(&self, p: V2) -> usize {
        let i = ((p[0] / self.cell).round().max(0.) as usize).min(self.columns - 1);
        let j = ((p[1] / self.cell).round().max(0.) as usize).min(self.rows - 1);
        j * self.columns + i
    }

    fn centre(&self, k: usize) -> V2 {
        [
            (k % self.columns) as f32 * self.cell,
            (k / self.columns) as f32 * self.cell,
        ]
    }

    fn seen(&self, k: usize) -> bool {
        self.from[k] != NONE
    }
}

fn flood(spec: &Spec) -> Grid {
    let cell = spec.cell;
    let columns = (spec.width / cell).ceil() as usize + 1;
    let rows = (spec.depth / cell).ceil() as usize + 1;
    let (edge, clear) = (spec.edge, spec.clear);
    let free = |i: usize, j: usize| {
        let p = [i as f32 * cell, j as f32 * cell];
        p[0] >= edge
            && p[1] >= edge
            && p[0] <= spec.width - edge
            && p[1] <= spec.depth - edge
            && !spec.segments.iter().any(|[a, b]| {
                let d = [b[0] - a[0], b[1] - a[1]];
                let t = (dot([p[0] - a[0], p[1] - a[1]], d) / dot(d, d).max(1e-6)).clamp(0., 1.);
                let q = [p[0] - (a[0] + d[0] * t), p[1] - (a[1] + d[1] * t)];
                dot(q, q).sqrt() < clear
            })
            && !spec
                .boxes
                .iter()
                .any(|b| p[0] > b[0] && p[0] < b[1] && p[1] > b[2] && p[1] < b[3])
    };
    let mut grid = Grid {
        columns,
        rows,
        cell,
        from: vec![NONE; columns * rows],
    };
    let mut queue = VecDeque::new();
    for &start in &spec.starts {
        let k = grid.at(start);
        if grid.from[k] == NONE && free(k % columns, k / columns) {
            grid.from[k] = k as u32;
            queue.push_back(k);
        }
    }
    while let Some(k) = queue.pop_front() {
        let (i, j) = (k % columns, k / columns);
        for (x, y) in [
            (i + 1, j),
            (i.wrapping_sub(1), j),
            (i, j + 1),
            (i, j.wrapping_sub(1)),
        ] {
            if x < columns && y < rows {
                let n = y * columns + x;
                if grid.from[n] == NONE && free(x, y) {
                    grid.from[n] = k as u32;
                    queue.push_back(n);
                }
            }
        }
    }
    grid
}

/// The way from a start to cell `k`, its straight runs' inner points left out.
fn way(grid: &Grid, mut k: usize) -> Vec<V2> {
    let mut cells = vec![k];
    while grid.from[k] as usize != k {
        k = grid.from[k] as usize;
        cells.push(k);
    }
    cells.reverse();
    let points: Vec<V2> = cells.iter().map(|&c| grid.centre(c)).collect();
    straighten(&points, false)
}

/// `points` less those on a straight line between their neighbours.
fn straighten(points: &[V2], closed: bool) -> Vec<V2> {
    let n = points.len();
    if n < 3 {
        return points.to_vec();
    }
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let ends = !closed && (i == 0 || i == n - 1);
        let (a, b, c) = (points[(i + n - 1) % n], points[i], points[(i + 1) % n]);
        let turn = (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]);
        if ends || turn.abs() > 1e-6 {
            out.push(b);
        }
    }
    out
}

/// How far `p` is from the segment a..b.
fn off(p: V2, a: V2, b: V2) -> f32 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let t = (dot([p[0] - a[0], p[1] - a[1]], d) / dot(d, d).max(1e-12)).clamp(0., 1.);
    let q = [p[0] - (a[0] + d[0] * t), p[1] - (a[1] + d[1] * t)];
    dot(q, q).sqrt()
}

/// Douglas-Peucker over the open chain `points`, its ends kept.
fn peucker(points: &[V2], tolerance: f32, out: &mut Vec<V2>) {
    let n = points.len();
    if n < 3 {
        out.extend_from_slice(&points[..n.saturating_sub(1)]);
        return;
    }
    let (a, b) = (points[0], points[n - 1]);
    let (mut far, mut at) = (0., 0);
    for (i, &p) in points.iter().enumerate().take(n - 1).skip(1) {
        let d = off(p, a, b);
        if d > far {
            far = d;
            at = i;
        }
    }
    if far <= tolerance {
        out.push(a);
        return;
    }
    peucker(&points[..=at], tolerance, out);
    peucker(&points[at..], tolerance, out);
}

/// A closed ring simplified within `tolerance`, split at its first point and
/// the point farthest from it.
fn simplify(ring: &[V2], tolerance: f32) -> Vec<V2> {
    let n = ring.len();
    if tolerance <= 0. || n < 4 {
        return ring.to_vec();
    }
    let mut far = 0;
    let mut most = 0.;
    for (i, p) in ring.iter().enumerate() {
        let d = dot(
            [p[0] - ring[0][0], p[1] - ring[0][1]],
            [p[0] - ring[0][0], p[1] - ring[0][1]],
        );
        if d > most {
            most = d;
            far = i;
        }
    }
    let first: Vec<V2> = ring[..=far].to_vec();
    let mut second: Vec<V2> = ring[far..].to_vec();
    second.push(ring[0]);
    let mut out = Vec::new();
    peucker(&first, tolerance, &mut out);
    peucker(&second, tolerance, &mut out);
    if out.len() < 3 { ring.to_vec() } else { out }
}

fn ring_area(ring: &[V2]) -> f32 {
    let n = ring.len();
    (0..n)
        .map(|i| ring[i][0] * ring[(i + 1) % n][1] - ring[(i + 1) % n][0] * ring[i][1])
        .sum::<f32>()
        / 2.
}

/// The outlines of the reached cells grown by `grow` whole cells: each
/// cell a square round its centre, the squares' outer sides linked into
/// rings (outer ones counter-clockwise with x right and z up).
fn outlines(grid: &Grid, grow: usize, tolerance: f32) -> Vec<Vec<V2>> {
    let (columns, rows) = (grid.columns, grid.rows);
    let mut filled = vec![false; columns * rows];
    for k in 0..columns * rows {
        if !grid.seen(k) {
            continue;
        }
        let (i, j) = (k % columns, k / columns);
        for y in j.saturating_sub(grow)..=(j + grow).min(rows - 1) {
            for x in i.saturating_sub(grow)..=(i + grow).min(columns - 1) {
                filled[y * columns + x] = true;
            }
        }
    }
    let on = |i: isize, j: isize| {
        i >= 0
            && j >= 0
            && (i as usize) < columns
            && (j as usize) < rows
            && filled[j as usize * columns + i as usize]
    };
    // Sides between a filled and an empty cell, on the lattice of cell
    // corners: corner (i, j) is the lower left of cell (i, j).
    type C = (isize, isize);
    let mut sides: Vec<(C, C)> = Vec::new();
    for j in 0..rows as isize {
        for i in 0..columns as isize {
            if !on(i, j) {
                continue;
            }
            if !on(i, j - 1) {
                sides.push(((i, j), (i + 1, j)));
            }
            if !on(i + 1, j) {
                sides.push(((i + 1, j), (i + 1, j + 1)));
            }
            if !on(i, j + 1) {
                sides.push(((i + 1, j + 1), (i, j + 1)));
            }
            if !on(i - 1, j) {
                sides.push(((i, j + 1), (i, j)));
            }
        }
    }
    let mut leaving: HashMap<C, Vec<usize>> = HashMap::new();
    for (n, s) in sides.iter().enumerate() {
        leaving.entry(s.0).or_default().push(n);
    }
    let mut used = vec![false; sides.len()];
    let cell = grid.cell;
    let corner = |c: C| [(c.0 as f32 - 0.5) * cell, (c.1 as f32 - 0.5) * cell];
    let mut rings = Vec::new();
    for first in 0..sides.len() {
        if used[first] {
            continue;
        }
        let mut lattice = Vec::new();
        let mut at = first;
        loop {
            used[at] = true;
            let (a, b) = sides[at];
            lattice.push(a);
            let came = (b.0 - a.0, b.1 - a.1);
            // Where two cells meet at a corner only, turn right, so each
            // stays a ring of its own.
            let next = leaving.get(&b).and_then(|outs| {
                let mut best: Option<(i32, usize)> = None;
                for &o in outs {
                    if used[o] {
                        continue;
                    }
                    let (c, d) = sides[o];
                    let go = (d.0 - c.0, d.1 - c.1);
                    let turn = came.0 * go.1 - came.1 * go.0;
                    let rank = match turn.signum() {
                        -1 => 0,
                        0 => 1,
                        _ => 2,
                    };
                    if best.is_none_or(|(r, _)| rank < r) {
                        best = Some((rank, o));
                    }
                }
                best.map(|(_, o)| o)
            });
            match next {
                Some(n) => at = n,
                None => break,
            }
        }
        let points: Vec<V2> = lattice.into_iter().map(corner).collect();
        let ring = simplify(&straighten(&points, true), tolerance);
        if ring.len() >= 3 {
            rings.push(ring);
        }
    }
    rings.sort_by(|a, b| ring_area(b).abs().total_cmp(&ring_area(a).abs()));
    rings
}

fn trace(spec: &Spec) -> Traced {
    let grid = flood(spec);
    let mut reached = Vec::with_capacity(spec.targets.len());
    let mut paths = Vec::new();
    for (n, &t) in spec.targets.iter().enumerate() {
        let k = grid.at(t);
        let seen = grid.seen(k);
        reached.push(seen);
        if seen {
            paths.push(TracePath {
                target: n + 1,
                points: way(&grid, k),
            });
        }
    }
    let rings = if spec.outline {
        let grow = (spec.grow.max(0.) / spec.cell).round() as usize;
        outlines(&grid, grow, spec.simplify.max(0.))
    } else {
        Vec::new()
    };
    Traced {
        reached,
        paths,
        rings,
    }
}

/// Sets `geo.flood_trace` on the `geo` table.
pub(crate) fn add(lua: &Lua, geo: &Table) -> mlua::Result<()> {
    geo.set(
        "flood_trace",
        lua.create_function(|lua, spec: Value| {
            let spec: Spec =
                serde_json::from_value(read(lua, spec)?).map_err(mlua::Error::external)?;
            if !(spec.cell > 0.) || spec.width / spec.cell > 1e4 || spec.depth / spec.cell > 1e4 {
                return Err(mlua::Error::runtime(
                    "a grid needs a cell that fits the plan",
                ));
            }
            give(lua, &trace(&spec))
        })?,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(width: f32, depth: f32, segments: Vec<[V2; 2]>) -> Spec {
        Spec {
            width,
            depth,
            cell: 0.25,
            edge: 0.,
            clear: 0.3,
            segments,
            boxes: Vec::new(),
            starts: vec![[1., 1.]],
            targets: Vec::new(),
            outline: true,
            grow: 0.,
            simplify: 0.1,
        }
    }

    #[test]
    fn an_l_is_traced_as_an_l() {
        // A 10 by 10 plan with a wall boxing off the top right quarter.
        let s = spec(10., 10., vec![[[5., 5.], [10., 5.]], [[5., 5.], [5., 10.]]]);
        let t = trace(&s);
        assert_eq!(t.rings.len(), 1);
        let ring = &t.rings[0];
        // An L, perhaps with a step where the clearance rounds its inner corner.
        assert!((6..=8).contains(&ring.len()), "{ring:?}");
        // About three quarters of the plan, less the strip kept clear of the wall.
        let area = ring_area(ring);
        assert!(area > 70. && area < 80., "{area}");
    }

    #[test]
    fn a_way_goes_round_a_wall_through_its_gap() {
        // A wall across the middle with a gap at its right end.
        let mut s = spec(10., 10., vec![[[0., 5.], [8., 5.]]]);
        s.targets = vec![[1., 9.], [1., 1.]];
        s.outline = false;
        let t = trace(&s);
        assert_eq!(t.reached, vec![true, true]);
        let way = &t.paths[0].points;
        assert_eq!(t.paths[0].target, 1);
        // It crosses the wall's line in the gap, and never comes near the wall.
        // The way runs along the grid, so a run across the wall's line is
        // upright.
        for w in way.windows(2) {
            let (a, b) = (w[0], w[1]);
            if (a[1] - 5.) * (b[1] - 5.) < 0. {
                assert!(a[0] > 8. && (a[0] - b[0]).abs() < 1e-6, "{way:?}");
            }
        }
        for &p in way {
            assert!(off(p, [0., 5.], [8., 5.]) >= 0.3 - 1e-4, "{p:?}");
        }
        assert!(t.rings.is_empty());
    }

    #[test]
    fn growing_reaches_the_walls() {
        let mut s = spec(6., 4., Vec::new());
        s.edge = 0.5;
        s.grow = 0.5;
        s.simplify = 0.05;
        let ring = &trace(&s).rings[0];
        assert_eq!(ring.len(), 4, "{ring:?}");
        // Cells from 0.5 to 5.5 by 0.5 to 3.5, grown by 0.5 and half a cell.
        let area = ring_area(ring);
        assert!((area - 6.25 * 4.25).abs() < 1e-3, "{area}");
    }
}
