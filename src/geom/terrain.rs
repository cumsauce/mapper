//! `terrain`: heightfield natives. `terrain.level` flattens ground under
//! corridors, `terrain.carve` cuts a channel, `terrain.route` finds a gentle
//! way over it, and `terrain.ground` reads it.
//!
//! - `terrain.ground(x, z)`: the highest terrain under the point, or nil.
//! - `terrain.route(terrain, from, to, max_grade, water, favored)`: control
//!   points of a least-cost path that avoids steep grades and turns, after
//!   Galin et al., "Procedural generation of roads" (2010). Ground near the
//!   `favored` `[x, z]` points is cheaper; `water` is a height to stay above.
//! - `terrain.level(terrain, spec)`: see [`Level`].
//! - `terrain.carve(terrain, points, width, depth)`: a channel along points
//!   whose heights are the surface of what flows in it.
//! - `terrain.under(terrain, surfaces, drop)`: sinks a terrain below flat
//!   surfaces, never under their holes, see [`under`].
use crate::generate::draw::*;
use crate::script::{State, give, read};
use crate::{EntityKind, Project};
use mlua::{Lua, Scope};
use serde::Deserialize;
use std::{
    cmp::Reverse,
    collections::{BTreeSet, BinaryHeap, HashMap},
};

fn fail(error: impl ToString) -> mlua::Error {
    mlua::Error::runtime(error.to_string())
}

/// Steps to neighbours, in order round the compass.
const MOVES: [[i32; 2]; 16] = [
    [1, 0],
    [2, 1],
    [1, 1],
    [1, 2],
    [0, 1],
    [-1, 2],
    [-1, 1],
    [-2, 1],
    [-1, 0],
    [-2, -1],
    [-1, -1],
    [-1, -2],
    [0, -1],
    [1, -2],
    [1, -1],
    [2, -1],
];
const NONE: usize = MOVES.len();

fn simplify(points: &[V3], tolerance: f32, out: &mut Vec<V3>) {
    let (a, b) = (points[0], points[points.len() - 1]);
    let (p, q) = ([a[0], a[2]], [b[0], b[2]]);
    let line = unit(sub(q, p));
    let worst = (1..points.len().saturating_sub(1))
        .map(|i| (cross(line, sub([points[i][0], points[i][2]], p)).abs(), i))
        .max_by(|a, b| a.0.total_cmp(&b.0));
    match worst {
        Some((far, i)) if far > tolerance => {
            simplify(&points[..=i], tolerance, out);
            simplify(&points[i..], tolerance, out);
        }
        _ => out.push(b),
    }
}

/// The control points of a gentle way from `from` to `to` over a terrain;
/// ground near `favored` points, such as what is already built, costs less.
pub(crate) fn route(
    project: &Project,
    terrain: &str,
    from: V2,
    to: V2,
    max_grade: f32,
    water: Option<f32>,
    favored: &[V2],
) -> Result<Vec<V3>, String> {
    let entity = project
        .entities
        .get(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        ..
    } = &entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    let t = &entity.transform;
    if !(0.01..=0.5).contains(&max_grade) {
        return Err("max_grade is 0.01 to 0.5".into());
    }
    let span = [
        (*width - 1) as f32 * spacing * t.scale[0],
        (*depth - 1) as f32 * spacing * t.scale[2],
    ];
    let cell = (spacing * t.scale[0]).max(5.);
    let size = span.map(|s| (s / cell).floor() as i32 + 1);
    let height = |p: V2| -> f32 {
        let (w, d) = (*width as usize, *depth as usize);
        let x = ((p[0] - t.translation[0]) / (spacing * t.scale[0])).clamp(0., (w - 1) as f32);
        let z = ((p[1] - t.translation[2]) / (spacing * t.scale[2])).clamp(0., (d - 1) as f32);
        let (i, k) = ((x as usize).min(w - 2), (z as usize).min(d - 2));
        let (fx, fz) = (x - i as f32, z - k as f32);
        let h = |i: usize, k: usize| heights[k * w + i];
        let near = h(i, k) + (h(i + 1, k) - h(i, k)) * fx;
        let far = h(i, k + 1) + (h(i + 1, k + 1) - h(i, k + 1)) * fx;
        t.translation[1] + (near + (far - near) * fz) * t.scale[1]
    };
    let place = |c: [i32; 2]| {
        [
            t.translation[0] + c[0] as f32 * cell,
            t.translation[2] + c[1] as f32 * cell,
        ]
    };
    let cell_of = |p: V2| -> Result<[i32; 2], String> {
        let c = [
            ((p[0] - t.translation[0]) / cell).round() as i32,
            ((p[1] - t.translation[2]) / cell).round() as i32,
        ];
        ((0..size[0]).contains(&c[0]) && (0..size[1]).contains(&c[1]))
            .then_some(c)
            .ok_or_else(|| format!("({:.0}, {:.0}) is off the terrain", p[0], p[1]))
    };
    let (start, goal) = (cell_of(from)?, cell_of(to)?);
    let built: std::collections::HashSet<[i32; 2]> =
        favored.iter().filter_map(|p| cell_of(*p).ok()).collect();
    type State = ([i32; 2], usize);
    let mut best: HashMap<State, (f32, State)> = HashMap::new();
    let origin: State = (start, NONE);
    best.insert(origin, (0., origin));
    // Costs are kept as millimeters so the queue can order them.
    let mut queue = BinaryHeap::new();
    queue.push(Reverse((0_u64, 0_u64, start, NONE)));
    let mut end = None;
    while let Some(Reverse((_, spent, here, heading))) = queue.pop() {
        if here == goal {
            end = Some((here, heading));
            break;
        }
        let cost = best[&(here, heading)].0;
        if spent > (cost * 1000.) as u64 {
            continue;
        }
        for (next_heading, step) in MOVES.iter().enumerate() {
            // Turns of at most 60 degrees.
            let turn = if heading == NONE {
                0
            } else {
                let d = heading.abs_diff(next_heading);
                d.min(MOVES.len() - d)
            };
            if turn > 2 {
                continue;
            }
            let next = [here[0] + step[0], here[1] + step[1]];
            if !(0..size[0]).contains(&next[0]) || !(0..size[1]).contains(&next[1]) {
                continue;
            }
            let (a, b) = (place(here), place(next));
            let run = length(sub(b, a));
            let middle = scale(add(a, b), 0.5);
            let (ha, hm, hb) = (height(a), height(middle), height(b));
            let grade = ((hm - ha).abs().max((hb - hm).abs())) / (run / 2.);
            if grade > max_grade || water.is_some_and(|w| hm < w || hb < w) {
                continue;
            }
            let slope = grade / max_grade;
            let reuse = if built.contains(&next) { 0.5 } else { 1. };
            let total =
                cost + run * (1. + 3. * slope * slope) * reuse + (turn * turn) as f32 * cell;
            let state = (next, next_heading);
            if best.get(&state).is_none_or(|known| total < known.0) {
                best.insert(state, (total, (here, heading)));
                let left = length(sub(place(goal), b)) * 0.5;
                queue.push(Reverse((
                    ((total + left) * 1000.) as u64,
                    (total * 1000.) as u64,
                    next,
                    next_heading,
                )));
            }
        }
    }
    let mut state = end.ok_or("no way there within that grade; raise max_grade or move an end")?;
    let mut path = Vec::new();
    loop {
        let p = place(state.0);
        path.push(at(p, height(p)));
        if state == origin {
            break;
        }
        state = best[&state].1;
    }
    path.reverse();
    let first = path[0];
    let mut points = vec![first];
    simplify(&path, cell * 1.2, &mut points);
    let last = points.len() - 1;
    points[0] = at(from, height(from));
    points[last] = at(to, height(to));
    // Ease the heights so no leg is steeper than allowed.
    for pass in 0..8 {
        let order: Vec<usize> = if pass % 2 == 0 {
            (1..last).collect()
        } else {
            (1..last).rev().collect()
        };
        for i in order {
            let limit = |j: usize| {
                let run = length(sub(
                    [points[i][0], points[i][2]],
                    [points[j][0], points[j][2]],
                ));
                [
                    points[j][1] - run * max_grade,
                    points[j][1] + run * max_grade,
                ]
            };
            let (a, b) = (limit(i - 1), limit(i + 1));
            let (low, high) = (a[0].max(b[0]), a[1].min(b[1]));
            points[i][1] = if low <= high {
                points[i][1].clamp(low, high)
            } else {
                (low + high) / 2.
            };
        }
    }
    Ok(points)
}

/// What `terrain.level` takes: capsules to level the ground under, and the
/// corridors of what may pass beneath it.
#[derive(Deserialize)]
pub(crate) struct Level {
    /// How far the levelling eases back, in meters.
    pub margin: f32,
    /// Capsules `{a, b, half}`: end points and half width.
    pub pieces: Vec<Piece>,
    /// Corridors that tunnel where they run deep under the ground: each a list
    /// of capsules.
    #[serde(default)]
    pub corridors: Vec<Vec<Piece>>,
    /// Pieces this far apart in height cross without meeting.
    #[serde(default = "clear")]
    pub clear: f32,
    /// A piece this far under the ground goes through it, not into a cutting.
    #[serde(default = "tunnel")]
    pub tunnel: f32,
    /// Headroom inside a tunnel.
    #[serde(default = "bore")]
    pub bore: f32,
}

fn clear() -> f32 {
    3.
}
fn tunnel() -> f32 {
    6.
}
fn bore() -> f32 {
    5.
}

#[derive(Clone, Copy, Deserialize)]
pub(crate) struct Piece {
    pub a: V3,
    pub b: V3,
    pub half: f32,
}

/// Levels a terrain under the pieces and eases it back over `margin` meters.
/// Pieces well above the ground (bridges) leave it alone; ones deep under it
/// open holes where they run.
pub(crate) fn level(project: &mut Project, terrain: &str, spec: &Level) -> Result<(), String> {
    let Level {
        margin,
        pieces,
        corridors,
        clear,
        tunnel,
        bore,
    } = spec;
    let (margin, clear, tunnel, bore) = (*margin, *clear, *tunnel, *bore);
    let pieces: Vec<(V3, V3, f32)> = pieces.iter().map(|p| (p.a, p.b, p.half)).collect();
    let corridors: Vec<Vec<(V3, V3, f32)>> = corridors
        .iter()
        .map(|c| c.iter().map(|p| (p.a, p.b, p.half)).collect())
        .collect();
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        holes,
        ..
    } = &mut entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be levelled".into());
    }
    let (w, d) = (*width as usize, *depth as usize);
    let step = [*spacing * t.scale[0], *spacing * t.scale[2]];
    let margin = margin.max(0.);
    // Strongest pull at each sample, and the height it pulls to.
    let mut pull = vec![(0_f32, 0_f32); w * d];
    let ground_at = |p: V2| {
        let x = ((p[0] - t.translation[0]) / step[0]).round();
        let z = ((p[1] - t.translation[2]) / step[1]).round();
        (x >= 0. && z >= 0. && (x as usize) < w && (z as usize) < d)
            .then(|| t.translation[1] + heights[z as usize * w + x as usize] * t.scale[1])
    };
    // Only where it is deep, and a cell beyond each end for the mouth.
    let near = step[0].max(step[1]) * 1.5;
    let bores: Vec<(V3, V3, f32)> = corridors
        .iter()
        .flat_map(|surface| {
            let deep: Vec<V3> = surface
                .iter()
                .map(|(a, ..)| *a)
                .filter(|a| ground_at([a[0], a[2]]).is_some_and(|g| g - a[1] > tunnel))
                .collect();
            surface.iter().copied().filter(move |(a, ..)| {
                deep.iter()
                    .any(|d| length(sub([a[0], a[2]], [d[0], d[2]])) <= near)
            })
        })
        .collect();
    for (a, b, half) in pieces {
        let reach = half + margin;
        let range = |low: f32, high: f32, origin: f32, step: f32, count: usize| {
            let first = ((low - reach - origin) / step).floor().max(0.) as usize;
            let last = ((high + reach - origin) / step).ceil().max(-1.);
            first..((last + 1.) as usize).min(count)
        };
        let xs = range(a[0].min(b[0]), a[0].max(b[0]), t.translation[0], step[0], w);
        let zs = range(a[2].min(b[2]), a[2].max(b[2]), t.translation[2], step[1], d);
        for k in zs {
            for i in xs.clone() {
                let p = [
                    t.translation[0] + i as f32 * step[0],
                    t.translation[2] + k as f32 * step[1],
                ];
                let (distance, _, q) = crate::geom::nearest(&[a, b], p);
                let ground = t.translation[1] + heights[k * w + i] * t.scale[1];
                if distance > reach || q[1] - ground > clear || ground - q[1] > tunnel {
                    continue;
                }
                let x = ((distance - half) / margin.max(1e-3)).clamp(0., 1.);
                let weight = 1. - x * x * (3. - 2. * x);
                let target = q[1] - 0.1;
                let best = &mut pull[k * w + i];
                if weight > best.0 || (weight == best.0 && target < best.1) {
                    *best = (weight, target);
                }
            }
        }
    }
    for (height, (weight, target)) in heights.iter_mut().zip(pull) {
        let local = (target - t.translation[1]) / t.scale[1];
        *height += (local - *height) * weight;
    }
    // Open the ground where it would cross the inside of a tunnel.
    holes.clear();
    let mut open = BTreeSet::new();
    for (a, b, half) in bores {
        let reach = half + step[0].max(step[1]) * 0.5;
        let cells = |low: f32, high: f32, origin: f32, step: f32, count: usize| {
            let first = ((low - reach - origin) / step).floor().max(0.) as usize;
            let last = ((high + reach - origin) / step).floor().max(-1.);
            first..((last + 1.) as usize).min(count - 1)
        };
        let xs = cells(a[0].min(b[0]), a[0].max(b[0]), t.translation[0], step[0], w);
        let zs = cells(a[2].min(b[2]), a[2].max(b[2]), t.translation[2], step[1], d);
        for k in zs {
            for i in xs.clone() {
                let middle = [
                    t.translation[0] + (i as f32 + 0.5) * step[0],
                    t.translation[2] + (k as f32 + 0.5) * step[1],
                ];
                let (distance, _, q) = crate::geom::nearest(&[a, b], middle);
                let corners = [(i, k), (i + 1, k), (i, k + 1), (i + 1, k + 1)]
                    .map(|(x, z)| t.translation[1] + heights[z * w + x] * t.scale[1]);
                let low = corners.into_iter().fold(f32::MAX, f32::min);
                let high = corners.into_iter().fold(f32::MIN, f32::max);
                if distance <= reach && low < q[1] + bore && high > q[1] + 0.2 {
                    open.insert((k * (w - 1) + i) as u32);
                }
            }
        }
    }
    holes.extend(open);
    Ok(())
}

/// Cuts a channel into a terrain along the points, whose heights are the
/// water's surface. The bank climbs as far again as the water is deep, twice
/// over.
pub(crate) fn carve(
    project: &mut Project,
    terrain: &str,
    points: &[V3],
    width: f32,
    depth: f32,
) -> Result<(), String> {
    if points.len() < 2 || !(2. ..=500.).contains(&width) || !(0.3..=50.).contains(&depth) {
        return Err("a channel needs two points, width 2 to 500 and depth 0.3 to 50".into());
    }
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    let EntityKind::Terrain {
        width: columns,
        depth: rows,
        spacing,
        heights,
        ..
    } = &mut entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be carved".into());
    }
    // The bank climbs as far again as the water is deep, twice over.
    let bank = depth * 2.;
    let (w, d) = (*columns as usize, *rows as usize);
    for k in 0..d {
        for i in 0..w {
            let p = [
                t.translation[0] + i as f32 * *spacing * t.scale[0],
                t.translation[2] + k as f32 * *spacing * t.scale[2],
            ];
            let (distance, _, q) = crate::geom::nearest(points, p);
            let out = distance - width / 2.;
            if out > bank {
                continue;
            }
            let bed = if out <= 0. {
                // Deepest in the middle.
                q[1] - depth * (1. - (distance / (width / 2.)).powi(4)).max(0.25)
            } else {
                q[1] - depth * 0.25 + (depth * 0.25 + 1.) * out / bank
            };
            let ground = t.translation[1] + heights[k * w + i] * t.scale[1];
            if bed < ground {
                heights[k * w + i] = (bed - t.translation[1]) / t.scale[1];
            }
        }
    }
    Ok(())
}

/// A surface a terrain sinks under: an outline of `[x, y, z]` points and
/// rings of it left open (only their plan `[x, z]` counts).
#[derive(Clone, Debug, Default)]
pub(crate) struct Sunk {
    pub outline: Vec<V3>,
    pub holes: Vec<Vec<V2>>,
}

impl Sunk {
    /// Whether a plan point lies in one of the surface's holes.
    fn open(&self, p: V2) -> bool {
        self.holes
            .iter()
            .any(|h| h.len() >= 3 && super::inside(p, h))
    }
}

/// A surface as scripts give it: a ring of `[x, y, z]` points, or a table
/// `{ outline, holes }` whose holes are rings of `[x, y, z]` points.
fn sunk(lua: &Lua, value: mlua::Value) -> mlua::Result<Sunk> {
    let plan = |ring: Vec<V3>| ring.into_iter().map(|p| [p[0], p[2]]).collect::<Vec<V2>>();
    if let mlua::Value::Table(t) = &value
        && t.contains_key("outline")?
    {
        let outline: Vec<V3> = t.get("outline")?;
        let holes: Option<Vec<Vec<V3>>> = t.get("holes")?;
        return Ok(Sunk {
            outline,
            holes: holes.unwrap_or_default().into_iter().map(plan).collect(),
        });
    }
    Ok(Sunk {
        outline: mlua::FromLua::from_lua(value, lua)?,
        holes: Vec::new(),
    })
}

/// Sinks a terrain below surfaces drawn over it, so none shows through. Each
/// surface's outline is a ring of three or more `[x, y, z]` points, fanned
/// into triangles from its first point. Terrain samples inside a surface (and
/// in none of its holes) follow it `drop` meters beneath, and the samples
/// round any point of it outside its holes (looked at every meter) are never
/// above that. Returns how many samples it moved.
pub(crate) fn under(
    project: &mut Project,
    terrain: &str,
    surfaces: &[Sunk],
    drop: f32,
) -> Result<usize, String> {
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    let EntityKind::Terrain {
        width,
        depth,
        spacing,
        heights,
        ..
    } = &mut entity.kind
    else {
        return Err(format!("`{terrain}` is not a terrain"));
    };
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be sunk".into());
    }
    let (w, d) = (*width as usize, *depth as usize);
    let step = [*spacing * t.scale[0], *spacing * t.scale[2]];
    let mut follow = vec![f32::MAX; w * d];
    let mut ceiling = vec![f32::MAX; w * d];
    let weights = |p: V2, a: V3, b: V3, c: V3| {
        let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
        if det.abs() < 1e-9 {
            return None;
        }
        let u = ((b[2] - c[2]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[2])) / det;
        let v = ((c[2] - a[2]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[2])) / det;
        let w = 1. - u - v;
        (u >= -1e-4 && v >= -1e-4 && w >= -1e-4).then(|| u * a[1] + v * b[1] + w * c[1])
    };
    for surface in surfaces {
        let ring = &surface.outline;
        for i in 1..ring.len().saturating_sub(1) {
            let (a, b, c) = (ring[0], ring[i], ring[i + 1]);
            let low = [a[0].min(b[0]).min(c[0]), a[2].min(b[2]).min(c[2])];
            let high = [a[0].max(b[0]).max(c[0]), a[2].max(b[2]).max(c[2])];
            // Terrain samples inside follow the surface.
            let first = |v: f32, o: f32, s: f32| ((v - o) / s).floor().max(0.) as usize;
            let (x0, x1) = (
                first(low[0], t.translation[0], step[0]),
                first(high[0], t.translation[0], step[0]) + 1,
            );
            let (z0, z1) = (
                first(low[1], t.translation[2], step[1]),
                first(high[1], t.translation[2], step[1]) + 1,
            );
            for k in z0..=z1.min(d.saturating_sub(1)) {
                for n in x0..=x1.min(w.saturating_sub(1)) {
                    let p = [
                        t.translation[0] + n as f32 * step[0],
                        t.translation[2] + k as f32 * step[1],
                    ];
                    if let Some(y) = weights(p, a, b, c)
                        && !surface.open(p)
                    {
                        let at = &mut follow[k * w + n];
                        *at = at.min(y - drop);
                    }
                }
            }
            // And no sample next to any point of it stands above it.
            let (nx, nz) = (
                ((high[0] - low[0]).ceil() as usize).max(1),
                ((high[1] - low[1]).ceil() as usize).max(1),
            );
            for j in 0..=nz {
                for m in 0..=nx {
                    let p = [
                        low[0] + (high[0] - low[0]) * m as f32 / nx as f32,
                        low[1] + (high[1] - low[1]) * j as f32 / nz as f32,
                    ];
                    let Some(y) = weights(p, a, b, c) else {
                        continue;
                    };
                    if surface.open(p) {
                        continue;
                    }
                    let fx = (p[0] - t.translation[0]) / step[0];
                    let fz = (p[1] - t.translation[2]) / step[1];
                    for k in [fz.floor(), fz.ceil()] {
                        for n in [fx.floor(), fx.ceil()] {
                            if n >= 0. && k >= 0. && (n as usize) < w && (k as usize) < d {
                                let at = &mut ceiling[k as usize * w + n as usize];
                                *at = at.min(y - drop);
                            }
                        }
                    }
                }
            }
        }
    }
    let mut moved = 0;
    for ((height, follow), ceiling) in heights.iter_mut().zip(follow).zip(ceiling) {
        let mut target = if follow < f32::MAX { follow } else { f32::MAX };
        target = target.min(ceiling);
        if target == f32::MAX {
            continue;
        }
        let local = (target - t.translation[1]) / t.scale[1];
        // Samples only follow a surface down or where one was set to follow.
        if (local - *height).abs() > 1e-4 && (follow < f32::MAX || local < *height) {
            *height = local;
            moved += 1;
        }
    }
    Ok(moved)
}

/// The `terrain` natives of scripts (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "terrain.ground",
        "(x: number, z: number) -> number?",
        "The terrain height under a plan point, or nil.",
    ),
    crate::api::luau(
        "terrain.grid",
        "(x: number, z: number) -> TerrainGrid?",
        "The cells of the terrain under a plan point (the one `terrain.ground` reads), or nil.",
    ),
    crate::api::luau(
        "terrain.height",
        "(terrain: string, x: number, z: number) -> number?",
        "One terrain's height under a plan point, or nil off it.",
    ),
    crate::api::luau(
        "terrain.route",
        "(terrain: string, from: Vec2, to: Vec2, max_grade: number, water: number?, favored: {Vec2}?) -> {Vec3}",
        "A gentle way over a terrain; ground near `favored` points is cheaper.",
    ),
    crate::api::luau(
        "terrain.level",
        "(terrain: string, spec: Level) -> ()",
        "Level a terrain under capsules, tunnelling under deep corridors.",
    ),
    crate::api::luau(
        "terrain.carve",
        "(terrain: string, points: {Vec3}, width: number, depth: number) -> ()",
        "Cut a channel along points whose heights are the surface.",
    ),
    crate::api::luau(
        "terrain.under",
        "(terrain: string, surfaces: {{Vec3} | { outline: {Vec3}, holes: {{Vec3}}? }}, drop: number?) -> number",
        "Sink a terrain under surfaces (rings, or outlines with holes left alone) so none shows through; how many samples moved.",
    ),
];

/// What `terrain.grid` gives, for scripts and generators alike.
pub(crate) const GRID: &[crate::api::Shape] = &[crate::api::shape(
    "TerrainGrid",
    "{ origin: Vec2, cell: Vec2 }",
    "A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner.",
)];

/// Shapes the `terrain` natives take.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "Capsule",
        "{ a: Vec3, b: Vec3, half: number }",
        "A piece of levelled ground: end points and half width.",
    ),
    crate::api::shape(
        "Level",
        "{ margin: number, pieces: {Capsule}, corridors: {{Capsule}}?, clear: number?, tunnel: number?, bore: number? }",
        "How to level: ease back over `margin` m; corridors tunnel where deeper than `tunnel` m, with `bore` m of headroom.",
    ),
];

pub(crate) fn install<'scope, 'env, 'p>(
    lua: &Lua,
    scope: &'scope Scope<'scope, 'env>,
    state: &'env State<'p>,
) -> mlua::Result<()> {
    let terrain = lua.create_table()?;
    terrain.set(
        "ground",
        scope.create_function(|_, (x, z): (f32, f32)| {
            Ok(crate::geometry::ground(state.borrow().0, [x, z]))
        })?,
    )?;
    terrain.set(
        "grid",
        scope.create_function(|lua, (x, z): (f32, f32)| {
            match crate::geometry::ground_grid(state.borrow().0, [x, z]) {
                Some((origin, cell)) => {
                    let t = lua.create_table()?;
                    t.set("origin", origin)?;
                    t.set("cell", cell)?;
                    Ok(Some(t))
                }
                None => Ok(None),
            }
        })?,
    )?;
    terrain.set(
        "height",
        scope.create_function(|_, (id, x, z): (String, f32, f32)| {
            let state = state.borrow();
            let entity = state
                .0
                .entities
                .get(&id)
                .filter(|e| matches!(e.kind, crate::EntityKind::Terrain { .. }))
                .ok_or_else(|| fail(format!("no terrain `{id}`")))?;
            Ok(crate::geometry::terrain_height(entity, [x, z]))
        })?,
    )?;
    terrain.set(
        "route",
        scope.create_function(
            |_,
             (id, from, to, max_grade, water, favored): (
                String,
                V2,
                V2,
                f32,
                Option<f32>,
                Option<Vec<V2>>,
            )| {
                route(
                    state.borrow().0,
                    &id,
                    from,
                    to,
                    max_grade,
                    water,
                    &favored.unwrap_or_default(),
                )
                .map_err(fail)
            },
        )?,
    )?;
    terrain.set(
        "level",
        scope.create_function(|lua, (id, spec): (String, mlua::Value)| {
            let spec: Level = serde_json::from_value(read(lua, spec)?).map_err(fail)?;
            let mut state = state.borrow_mut();
            let (project, touched) = &mut *state;
            level(project, &id, &spec).map_err(fail)?;
            touched.insert(id);
            Ok(())
        })?,
    )?;
    terrain.set(
        "carve",
        scope.create_function(
            |_, (id, points, width, depth): (String, Vec<V3>, f32, f32)| {
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                carve(project, &id, &points, width, depth).map_err(fail)?;
                touched.insert(id);
                Ok(())
            },
        )?,
    )?;
    terrain.set(
        "under",
        scope.create_function(
            |lua, (id, surfaces, drop): (String, Vec<mlua::Value>, Option<f32>)| {
                let surfaces = surfaces
                    .into_iter()
                    .map(|s| sunk(lua, s))
                    .collect::<mlua::Result<Vec<_>>>()?;
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                let moved = under(project, &id, &surfaces, drop.unwrap_or(0.35)).map_err(fail)?;
                touched.insert(id);
                Ok(moved)
            },
        )?,
    )?;
    super::contour::add(scope, state, &terrain)?;
    let _ = give::<()>;
    lua.globals().set("terrain", terrain)
}
