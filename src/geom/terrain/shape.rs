//! Shaping a terrain under what is built on it: levelling under roads,
//! carving channels and sinking it under surfaces.
use crate::Project;
use crate::generate::draw::*;
use crate::heightfield::FieldMut;
use mlua::Lua;
use serde::Deserialize;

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
    /// Where the ground opens at every level of detail whatever its depth (a pit cut in a road):
    /// rings of world `[x, z]` corners, cells whose middle is inside one open.
    #[serde(default)]
    pub openings: Vec<Vec<V2>>,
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
        openings,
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
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be levelled".into());
    }
    let mut field =
        FieldMut::of(&mut entity.kind).ok_or_else(|| format!("`{terrain}` is not a terrain"))?;
    let frame = Frame(&t);
    let margin = margin.max(0.);
    // Levelled ground gets samples LEVEL_DETAIL apart, so cuttings and
    // embankments are sharp where they meet the road.
    for (a, b, half) in &pieces {
        let reach = half + margin;
        let (lo, hi) = frame.rect(
            [a[0].min(b[0]) - reach, a[2].min(b[2]) - reach],
            [a[0].max(b[0]) + reach, a[2].max(b[2]) + reach],
        );
        // Only the tiles the road's reach meets.
        let (a, b) = (frame.local([a[0], a[2]]), frame.local([b[0], b[2]]));
        let reach = reach / t.scale[0].abs();
        field.refine_where(lo, hi, LEVEL_DETAIL / t.scale[0].abs(), |l, h| {
            segment_meets_box(a, b, l, h, reach)
        });
    }
    let near = field.view().spacing * t.scale[0].abs() * 1.5;
    // Only where it is deep, and a cell beyond each end for the mouth.
    let bores: Vec<(V3, V3, f32)> = {
        let view = field.view();
        let ground_at = |p: V2| view.height(frame.local(p)).map(|h| frame.up(h));
        corridors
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
            .collect()
    };
    // Each sample is pulled by the piece that pulls it hardest: pieces are
    // looked up in buckets as wide as the farthest reach.
    let size = pieces
        .iter()
        .map(|(.., half)| half + margin)
        .fold(1_f32, f32::max);
    let cell = |x: f32, z: f32| ((x / size).floor() as i64, (z / size).floor() as i64);
    let mut buckets: crate::heightfield::QuickMap<(i64, i64), Vec<usize>> = Default::default();
    let mut whole: Option<(V2, V2)> = None;
    for (n, (a, b, half)) in pieces.iter().enumerate() {
        let reach = half + margin;
        let (low, high) = (
            [a[0].min(b[0]) - reach, a[2].min(b[2]) - reach],
            [a[0].max(b[0]) + reach, a[2].max(b[2]) + reach],
        );
        let ((x0, z0), (x1, z1)) = (cell(low[0], low[1]), cell(high[0], high[1]));
        for z in z0..=z1 {
            for x in x0..=x1 {
                buckets.entry((x, z)).or_default().push(n);
            }
        }
        let (lo, hi) = frame.rect(low, high);
        whole = Some(match whole {
            None => (lo, hi),
            Some((l, h)) => (
                [l[0].min(lo[0]), l[1].min(lo[1])],
                [h[0].max(hi[0]), h[1].max(hi[1])],
            ),
        });
    }
    if let Some((lo, hi)) = whole {
        field.edit(lo, hi, |_, sample| {
            let p = frame.world(sample.p);
            let ground = frame.up(sample.h);
            let mut best: Option<(f32, f32)> = None;
            for &n in buckets.get(&cell(p[0], p[1])).into_iter().flatten() {
                let (a, b, half) = pieces[n];
                let reach = half + margin;
                let (distance, _, q) = crate::geom::nearest(&[a, b], p);
                if distance > reach || q[1] - ground > clear || ground - q[1] > tunnel {
                    continue;
                }
                let x = ((distance - half) / margin.max(1e-3)).clamp(0., 1.);
                let weight = 1. - x * x * (3. - 2. * x);
                let target = q[1] - 0.1;
                if best.is_none_or(|(w, t)| weight > w || (weight == w && target < t)) {
                    best = Some((weight, target));
                }
            }
            match best {
                Some((weight, target)) => sample.h + (frame.down(target) - sample.h) * weight,
                None => sample.h,
            }
        });
    }
    // Open the ground where it would cross the inside of a tunnel.
    field.clear_holes();
    for (a, b, half) in bores {
        let reach = half + near / 3.;
        let (lo, hi) = frame.rect(
            [a[0].min(b[0]) - reach, a[2].min(b[2]) - reach],
            [a[0].max(b[0]) + reach, a[2].max(b[2]) + reach],
        );
        field.set_holes(lo, hi, |view, cell| {
            let s = view.spacing_of(cell.level) * t.scale[0].abs();
            let (distance, _, q) = crate::geom::nearest(&[a, b], frame.world(cell.middle));
            let corners = cell.corners.map(|h| frame.up(h));
            let low = corners.into_iter().fold(f32::MAX, f32::min);
            let high = corners.into_iter().fold(f32::MIN, f32::max);
            (distance <= half + s * 0.5 && low < q[1] + bore && high > q[1] + 0.2).then_some(true)
        });
    }
    // And where something is cut into it.
    open_rings(&mut field, &frame, openings);
    Ok(())
}

fn open_rings(field: &mut FieldMut, frame: &Frame, rings: &[Vec<V2>]) {
    for ring in rings {
        if ring.len() < 3 {
            continue;
        }
        let lo = ring
            .iter()
            .fold([f32::MAX; 2], |m, p| [m[0].min(p[0]), m[1].min(p[1])]);
        let hi = ring
            .iter()
            .fold([f32::MIN; 2], |m, p| [m[0].max(p[0]), m[1].max(p[1])]);
        let (lo, hi) = frame.rect(lo, hi);
        field.set_holes(lo, hi, |_, cell| {
            let p = frame.world(cell.middle);
            inside(ring, p).then_some(true)
        });
    }
}

/// Opens a terrain at every level of detail inside the rings (world `[x, z]` corners), leaving
/// its heights and other openings as they are: what `terrain.level` does with its `openings`.
pub(crate) fn open(project: &mut Project, terrain: &str, rings: &[Vec<V2>]) -> Result<(), String> {
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be opened".into());
    }
    let mut field =
        FieldMut::of(&mut entity.kind).ok_or_else(|| format!("`{terrain}` is not a terrain"))?;
    open_rings(&mut field, &Frame(&t), rings);
    Ok(())
}

/// Whether `p` is inside the ring (even-odd).
fn inside(ring: &[V2], p: V2) -> bool {
    let mut odd = false;
    let mut j = ring.len() - 1;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[j]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
        {
            odd = !odd;
        }
        j = i;
    }
    odd
}

/// Meters between the samples of ground levelled under a road.
const LEVEL_DETAIL: f32 = 0.5;
/// Whether the segment from `a` to `b` comes within `reach` of the box.
fn segment_meets_box(a: V2, b: V2, lo: V2, hi: V2, reach: f32) -> bool {
    let (lo, hi) = (
        [lo[0] - reach, lo[1] - reach],
        [hi[0] + reach, hi[1] + reach],
    );
    // Clip the segment to the grown box (Liang-Barsky); close enough near
    // the box's corners.
    let d = [b[0] - a[0], b[1] - a[1]];
    let (mut t0, mut t1) = (0_f32, 1_f32);
    for axis in 0..2 {
        if d[axis].abs() < 1e-9 {
            if a[axis] < lo[axis] || a[axis] > hi[axis] {
                return false;
            }
            continue;
        }
        let (mut u, mut v) = (
            (lo[axis] - a[axis]) / d[axis],
            (hi[axis] - a[axis]) / d[axis],
        );
        if u > v {
            std::mem::swap(&mut u, &mut v);
        }
        t0 = t0.max(u);
        t1 = t1.min(v);
    }
    t0 <= t1
}

/// A terrain's frame: plan and height conversions between the world and
/// the terrain's own units (it is never rotated here).
#[derive(Clone, Copy)]
struct Frame<'t>(&'t crate::Transform);

impl Frame<'_> {
    fn local(&self, p: V2) -> V2 {
        let t = self.0;
        [
            (p[0] - t.translation[0]) / t.scale[0],
            (p[1] - t.translation[2]) / t.scale[2],
        ]
    }
    fn world(&self, p: V2) -> V2 {
        let t = self.0;
        [
            t.translation[0] + p[0] * t.scale[0],
            t.translation[2] + p[1] * t.scale[2],
        ]
    }
    fn up(&self, h: f32) -> f32 {
        self.0.translation[1] + h * self.0.scale[1]
    }
    fn down(&self, y: f32) -> f32 {
        (y - self.0.translation[1]) / self.0.scale[1]
    }
    /// A world plan rectangle in the terrain's own units.
    fn rect(&self, lo: V2, hi: V2) -> (V2, V2) {
        let (a, b) = (self.local(lo), self.local(hi));
        (
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        )
    }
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
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be carved".into());
    }
    let mut field =
        FieldMut::of(&mut entity.kind).ok_or_else(|| format!("`{terrain}` is not a terrain"))?;
    let frame = Frame(&t);
    // The bank climbs as far again as the water is deep, twice over.
    let bank = depth * 2.;
    let reach = width / 2. + bank;
    let lo = [
        points.iter().map(|p| p[0]).fold(f32::MAX, f32::min) - reach,
        points.iter().map(|p| p[2]).fold(f32::MAX, f32::min) - reach,
    ];
    let hi = [
        points.iter().map(|p| p[0]).fold(f32::MIN, f32::max) + reach,
        points.iter().map(|p| p[2]).fold(f32::MIN, f32::max) + reach,
    ];
    let (lo, hi) = frame.rect(lo, hi);
    field.refine(
        lo,
        hi,
        (width / 8.).clamp(LEVEL_DETAIL, 2.) / t.scale[0].abs(),
    );
    field.edit(lo, hi, |_, sample| {
        let (distance, _, q) = crate::geom::nearest(points, frame.world(sample.p));
        let out = distance - width / 2.;
        if out > bank {
            return sample.h;
        }
        let bed = if out <= 0. {
            // Deepest in the middle.
            q[1] - depth * (1. - (distance / (width / 2.)).powi(4)).max(0.25)
        } else {
            q[1] - depth * 0.25 + (depth * 0.25 + 1.) * out / bank
        };
        if bed < frame.up(sample.h) {
            frame.down(bed)
        } else {
            sample.h
        }
    });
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
            .any(|h| h.len() >= 3 && crate::geom::inside(p, h))
    }
}

/// A surface as scripts give it: a ring of `[x, y, z]` points, or a table
/// `{ outline, holes }` whose holes are rings of `[x, y, z]` points.
pub(crate) fn sunk(lua: &Lua, value: mlua::Value) -> mlua::Result<Sunk> {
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
/// surface's outline is a ring of three or more `[x, y, z]` points, filled
/// with triangles. Terrain samples inside a surface (and
/// in none of its holes) follow it `drop` meters beneath, and the samples
/// round any point of it outside its holes (looked at as finely as the
/// terrain is drawn there, at least every meter) are never above that. Returns how many samples it moved.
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
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be sunk".into());
    }
    let mut field =
        FieldMut::of(&mut entity.kind).ok_or_else(|| format!("`{terrain}` is not a terrain"))?;
    let frame = Frame(&t);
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
    // Sinking keeps the detail the terrain has: it adds none.
    let pad = field.view().spacing * t.scale[0].abs();
    let mut follow: crate::heightfield::QuickMap<(u8, i64, i64), f32> = Default::default();
    let mut ceiling: crate::heightfield::QuickMap<(u8, i64, i64), f32> = Default::default();
    let mut whole: Option<(V2, V2)> = None;
    {
        let view = field.view();
        let levels: Vec<u8> = view.levels().collect();
        for surface in surfaces {
            let ring = &surface.outline;
            let plan: Vec<V2> = ring.iter().map(|p| [p[0], p[2]]).collect();
            let triangles = crate::geom::rings::fill(&plan, &[]).unwrap_or_default();
            for [i, j, k] in triangles {
                let (a, b, c) = (ring[i], ring[j], ring[k]);
                let low = [a[0].min(b[0]).min(c[0]), a[2].min(b[2]).min(c[2])];
                let high = [a[0].max(b[0]).max(c[0]), a[2].max(b[2]).max(c[2])];
                let (lo, hi) = frame.rect(low, high);
                let reach = pad;
                let (wlo, whi) = frame.rect(
                    [low[0] - reach, low[1] - reach],
                    [high[0] + reach, high[1] + reach],
                );
                whole = Some(match whole {
                    None => (wlo, whi),
                    Some((l, h)) => (
                        [l[0].min(wlo[0]), l[1].min(wlo[1])],
                        [h[0].max(whi[0]), h[1].max(whi[1])],
                    ),
                });
                // Terrain samples inside follow the surface.
                view.samples(lo, hi, &mut |sample| {
                    let p = frame.world(sample.p);
                    if let Some(y) = weights(p, a, b, c)
                        && !surface.open(p)
                    {
                        let at = follow
                            .entry((sample.level, sample.i, sample.j))
                            .or_insert(f32::MAX);
                        *at = at.min(y - drop);
                    }
                });
                // And no sample next to any point of it stands above it:
                // points at most a cell of the finest level here apart.
                let middle = frame.local([(low[0] + high[0]) / 2., (low[1] + high[1]) / 2.]);
                let radius = (high[0] - low[0]).hypot(high[1] - low[1]) / 2. / t.scale[0].abs();
                let step = (view.finest_near(middle, radius) * t.scale[0].abs()).min(1.);
                let (nx, nz) = (
                    (((high[0] - low[0]) / step).ceil() as usize).max(1),
                    (((high[1] - low[1]) / step).ceil() as usize).max(1),
                );
                // A grid over it, and its edges, so no cell along them is missed.
                let mut points = Vec::new();
                for j in 0..=nz {
                    for m in 0..=nx {
                        points.push([
                            low[0] + (high[0] - low[0]) * m as f32 / nx as f32,
                            low[1] + (high[1] - low[1]) * j as f32 / nz as f32,
                        ]);
                    }
                }
                for (u, v) in [(a, b), (b, c), (c, a)] {
                    let n = ((u[0] - v[0]).hypot(u[2] - v[2]) / step * 2.)
                        .ceil()
                        .max(1.) as usize;
                    for k in 0..=n {
                        let f = k as f32 / n as f32;
                        points.push([u[0] + (v[0] - u[0]) * f, u[2] + (v[2] - u[2]) * f]);
                    }
                }
                for p in points {
                    let Some(y) = weights(p, a, b, c) else {
                        continue;
                    };
                    if surface.open(p) {
                        continue;
                    }
                    let q = frame.local(p);
                    for &level in &levels {
                        let s = view.spacing_of(level);
                        let (fx, fz) = (q[0] / s, q[1] / s);
                        for k in [fz.floor(), fz.ceil()] {
                            for n in [fx.floor(), fx.ceil()] {
                                let key = (level, n as i64, k as i64);
                                if view.sample(level, key.1, key.2).is_some() {
                                    let at = ceiling.entry(key).or_insert(f32::MAX);
                                    *at = at.min(y - drop);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    let Some((lo, hi)) = whole else {
        return Ok(0);
    };
    let moved = field.edit(lo, hi, |_, sample| {
        let key = (sample.level, sample.i, sample.j);
        let follow = follow.get(&key).copied().unwrap_or(f32::MAX);
        let target = follow.min(ceiling.get(&key).copied().unwrap_or(f32::MAX));
        if target == f32::MAX {
            return sample.h;
        }
        let local = frame.down(target);
        // Samples only follow a surface down or where one was set to follow.
        if (local - sample.h).abs() > 1e-4 && (follow < f32::MAX || local < sample.h) {
            local
        } else {
            sample.h
        }
    });
    Ok(moved)
}

/// Grades a terrain onto sloping surfaces: samples inside one (not in its
/// holes) take its height, and samples within `margin` of its outline ease
/// back from the height of its nearest edge to their own, the surface that
/// pulls a sample hardest winning. A beach or a bank laid as a ground with
/// heights at its corners grades the land under it this way. Returns the
/// samples moved; adds no detail.
pub(crate) fn grade(
    project: &mut Project,
    terrain: &str,
    surfaces: &[Sunk],
    margin: f32,
) -> Result<usize, String> {
    let entity = project
        .entities
        .get_mut(terrain)
        .ok_or_else(|| format!("no entity `{terrain}`"))?;
    let t = entity.transform.clone();
    if t.rotation != [0.; 3] {
        return Err("rotated terrain cannot be graded".into());
    }
    let mut field =
        FieldMut::of(&mut entity.kind).ok_or_else(|| format!("`{terrain}` is not a terrain"))?;
    let frame = Frame(&t);
    let margin = margin.max(0.);
    struct Prepared<'s> {
        surface: &'s Sunk,
        plan: Vec<V2>,
        triangles: Vec<[usize; 3]>,
        low: V2,
        high: V2,
    }
    let prepared: Vec<Prepared> = surfaces
        .iter()
        .filter(|s| s.outline.len() >= 3)
        .map(|surface| {
            let plan: Vec<V2> = surface.outline.iter().map(|p| [p[0], p[2]]).collect();
            let triangles = crate::geom::rings::fill(&plan, &[]).unwrap_or_default();
            let mut low = [f32::MAX; 2];
            let mut high = [f32::MIN; 2];
            for p in &plan {
                low = [low[0].min(p[0]), low[1].min(p[1])];
                high = [high[0].max(p[0]), high[1].max(p[1])];
            }
            Prepared {
                surface,
                plan,
                triangles,
                low,
                high,
            }
        })
        .collect();
    if prepared.is_empty() {
        return Ok(0);
    }
    let mut lo = [f32::MAX; 2];
    let mut hi = [f32::MIN; 2];
    for p in &prepared {
        let (a, b) = frame.rect(
            [p.low[0] - margin, p.low[1] - margin],
            [p.high[0] + margin, p.high[1] + margin],
        );
        lo = [lo[0].min(a[0]), lo[1].min(a[1])];
        hi = [hi[0].max(b[0]), hi[1].max(b[1])];
    }
    // The surface's height at a plan point inside it.
    let height_in = |s: &Prepared, p: V2| -> Option<f32> {
        let ring = &s.surface.outline;
        s.triangles.iter().find_map(|&[i, j, k]| {
            let (a, b, c) = (ring[i], ring[j], ring[k]);
            let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = ((b[2] - c[2]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[2])) / det;
            let v = ((c[2] - a[2]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[2])) / det;
            let w = 1. - u - v;
            (u >= -1e-4 && v >= -1e-4 && w >= -1e-4).then(|| u * a[1] + v * b[1] + w * c[1])
        })
    };
    // The nearest point of the outline: its plan distance and height.
    let edge = |s: &Prepared, p: V2| -> (f32, f32) {
        let ring = &s.surface.outline;
        let mut best = (f32::MAX, 0.);
        for i in 0..ring.len() {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let d = [b[0] - a[0], b[2] - a[2]];
            let len2 = d[0] * d[0] + d[1] * d[1];
            let f = if len2 > 0. {
                (((p[0] - a[0]) * d[0] + (p[1] - a[2]) * d[1]) / len2).clamp(0., 1.)
            } else {
                0.
            };
            let q = [a[0] + d[0] * f, a[2] + d[1] * f];
            let gap = (p[0] - q[0]).hypot(p[1] - q[1]);
            if gap < best.0 {
                best = (gap, a[1] + (b[1] - a[1]) * f);
            }
        }
        best
    };
    let moved = field.edit(lo, hi, |_, sample| {
        let p = frame.world(sample.p);
        // (pull from 0 to 1, height pulled to)
        let mut strongest: Option<(f32, f32)> = None;
        for s in &prepared {
            if p[0] < s.low[0] - margin
                || p[1] < s.low[1] - margin
                || p[0] > s.high[0] + margin
                || p[1] > s.high[1] + margin
                || s.surface.open(p)
            {
                continue;
            }
            let pull = if crate::geom::inside(p, &s.plan) {
                height_in(s, p).map(|y| (1., y))
            } else if margin > 0. {
                let (gap, y) = edge(s, p);
                (gap < margin).then(|| {
                    let x = 1. - gap / margin;
                    (x * x * (3. - 2. * x), y)
                })
            } else {
                None
            };
            if let Some(pull) = pull
                && strongest.is_none_or(|(w, _)| pull.0 > w)
            {
                strongest = Some(pull);
            }
        }
        match strongest {
            Some((w, y)) => sample.h + (frame.down(y) - sample.h) * w,
            None => sample.h,
        }
    });
    Ok(moved)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Entity, EntityKind};

    fn flat() -> Project {
        let mut p = Project::new("t");
        let n = 41;
        let kind = EntityKind::from_value(serde_json::json!({
            "type": "terrain", "width": n, "depth": n, "spacing": 1.0,
            "heights": vec![0.0; n * n],
        }))
        .unwrap();
        p.entities
            .insert("land".into(), Entity::new("land", "land", kind));
        p
    }

    fn height(p: &Project, x: f32, z: f32) -> f32 {
        crate::geometry::terrain_height(&p.entities["land"], [x, z]).expect("on the terrain")
    }

    #[test]
    fn grading_follows_a_sloping_surface_and_eases_back_round_it() {
        let mut p = flat();
        // A square from x 10 to 30 sloping from -1 to -5 along x.
        let square = Sunk {
            outline: vec![
                [10., -1., 10.],
                [30., -5., 10.],
                [30., -5., 30.],
                [10., -1., 30.],
            ],
            holes: Vec::new(),
        };
        let moved = grade(&mut p, "land", &[square], 3.).unwrap();
        assert!(moved > 400, "{moved}");
        assert!(
            (height(&p, 20., 20.) + 3.).abs() < 0.05,
            "{}",
            height(&p, 20., 20.)
        );
        assert!((height(&p, 15., 20.) + 2.).abs() < 0.05);
        // Halfway out across the margin, halfway back up.
        let eased = height(&p, 8.5, 20.);
        assert!(eased < -0.2 && eased > -0.8, "{eased}");
        assert!(height(&p, 5., 20.).abs() < 1e-3);
    }
}
