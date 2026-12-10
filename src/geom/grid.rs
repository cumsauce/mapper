//! `grid.flood(spec)`: where a body can walk on a plan. A grid over
//! `[0, width] x [0, depth]` is flooded from `starts` through every cell
//! that keeps `clear` from each segment, stays inside `box`es' complement and
//! `edge` inside the plan; `targets` report whether they were reached.
//!
//! `spec` is `{width, depth, cell, edge, clear, margin, segments = {{a, b}},
//! boxes = {{u0, u1, v0, v1}}, starts, targets, bounds}`. A box blocks the
//! cells strictly inside it. Results: `reached` (a boolean per target) and,
//! when `bounds` is set, `bounds = {u0, u1, v0, v1}`: the plan area the
//! reached cells cover, grown by `margin`. Numbers are single precision, so
//! callers that need ties to fall one way round them first (`geo.f32`).
use mlua::{Lua, Value};
use serde::{Deserialize, Deserializer};

use crate::script::read;

type V2 = [f32; 2];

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
    /// How far inside the plan a cell must be.
    edge: f32,
    /// How far from a segment a cell must be.
    clear: f32,
    /// Added to the area the reached cells cover.
    margin: f32,
    #[serde(default, deserialize_with = "list")]
    segments: Vec<[V2; 2]>,
    #[serde(default, deserialize_with = "list")]
    boxes: Vec<[f32; 4]>,
    #[serde(default, deserialize_with = "list")]
    starts: Vec<V2>,
    #[serde(default, deserialize_with = "list")]
    targets: Vec<V2>,
    #[serde(default)]
    bounds: bool,
}

/// The `grid` natives (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[crate::api::luau(
    "grid.flood",
    "(spec: GridSpec) -> { reached: {boolean}, bounds: {number}? }",
    "Where a body can walk on a plan: which targets it reaches from the starts, and the area the reached cells cover.",
)];

/// Shapes the `grid` natives take.
pub(crate) const SHAPES: &[crate::api::Shape] = &[crate::api::shape(
    "GridSpec",
    "{ width: number, depth: number, cell: number, edge: number, clear: number, margin: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, bounds: boolean? }",
    "A plan of `width` by `depth` meters in cells; walls as `segments`, blocks as `boxes` `[x0, z0, x1, z1]`.",
)];

fn dot(a: V2, b: V2) -> f32 {
    a[0] * b[0] + a[1] * b[1]
}

struct Grid {
    seen: Vec<bool>,
    columns: usize,
    rows: usize,
    cell: f32,
    margin: f32,
}

impl Grid {
    fn at(&self, p: V2) -> (usize, usize) {
        let i = ((p[0] / self.cell).round().max(0.) as usize).min(self.columns - 1);
        let j = ((p[1] / self.cell).round().max(0.) as usize).min(self.rows - 1);
        (i, j)
    }

    fn bounds(&self) -> Option<[f32; 4]> {
        let mut out: Option<[usize; 4]> = None;
        for j in 0..self.rows {
            for i in 0..self.columns {
                if self.seen[j * self.columns + i] {
                    let r = out.get_or_insert([i, i, j, j]);
                    *r = [r[0].min(i), r[1].max(i), r[2].min(j), r[3].max(j)];
                }
            }
        }
        out.map(|r| {
            [
                r[0] as f32 * self.cell - self.margin,
                r[1] as f32 * self.cell + self.margin,
                r[2] as f32 * self.cell - self.margin,
                r[3] as f32 * self.cell + self.margin,
            ]
        })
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
        seen: vec![false; columns * rows],
        columns,
        rows,
        cell,
        margin: spec.margin,
    };
    let mut queue = Vec::new();
    for &start in &spec.starts {
        let (i, j) = grid.at(start);
        if free(i, j) {
            grid.seen[j * columns + i] = true;
            queue.push((i, j));
        }
    }
    while let Some((i, j)) = queue.pop() {
        for (x, y) in [
            (i + 1, j),
            (i.wrapping_sub(1), j),
            (i, j + 1),
            (i, j.wrapping_sub(1)),
        ] {
            if x < columns && y < rows && !grid.seen[y * columns + x] && free(x, y) {
                grid.seen[y * columns + x] = true;
                queue.push((x, y));
            }
        }
    }
    grid
}

pub(crate) fn install(lua: &Lua) -> mlua::Result<()> {
    let table = lua.create_table()?;
    table.set(
        "flood",
        lua.create_function(|lua, spec: Value| {
            let spec: Spec =
                serde_json::from_value(read(lua, spec)?).map_err(mlua::Error::external)?;
            if !(spec.cell > 0.) || spec.width / spec.cell > 1e5 || spec.depth / spec.cell > 1e5 {
                return Err(mlua::Error::runtime(
                    "a grid needs a cell that fits the plan",
                ));
            }
            let grid = flood(&spec);
            let out = lua.create_table()?;
            let reached = lua.create_table()?;
            for (n, &t) in spec.targets.iter().enumerate() {
                let (i, j) = grid.at(t);
                reached.set(n + 1, grid.seen[j * grid.columns + i])?;
            }
            out.set("reached", reached)?;
            if spec.bounds {
                if let Some(b) = grid.bounds() {
                    out.set("bounds", b.to_vec())?;
                }
            }
            Ok(out)
        })?,
    )?;
    lua.globals().set("grid", table)
}
