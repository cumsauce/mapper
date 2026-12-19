//! A terrain's heights at more than one resolution.
//!
//! A terrain keeps its dense base grid (`heights`, `spacing` apart, as it
//! always has) and, where an edit asked for more detail, sparse [`Tiles`] on
//! top: square tiles of [`TILE`] cells at level 1, 2, ... whose samples are
//! half, a quarter, ... of `spacing` apart. A point is drawn by the deepest
//! tile that covers it, or by the base grid where none does. Tiles line up
//! with the cells of every coarser level, so a cell of one level is either
//! drawn at that level or wholly covered by deeper tiles.
//!
//! Every edit goes through [`FieldMut`]: [`FieldMut::refine`] adds tiles fine
//! enough for an edit, sampled from the surface as drawn, so refining never
//! changes the ground; [`FieldMut::edit`] then changes every sample of every
//! level inside a rectangle, so the base grid (which routes, contours and the
//! paint layers read) follows the tiles. Tile heights lie on a lattice of
//! [`STEP`] so they survive being stored: each tile is kept as one string
//! of predicted, varint-coded, zstd-compressed samples, a field of its own
//! in the document, so an edit stores only the tiles it touched.
use crate::EntityKind;
use std::collections::HashMap;

mod draw;
mod edit;
mod store;
#[cfg(test)]
mod tests;

pub use draw::Mesh;
pub use edit::FieldMut;
pub use store::{Tile, TileKey, Tiles};

/// Cells along a tile's side.
pub const TILE: usize = 32;
/// Samples along a tile's side.
pub const SIDE: usize = TILE + 1;
/// The finest spacing tiles go down to, in the terrain's own units.
pub const FINEST: f32 = 0.25;
/// The deepest level: each level halves the spacing.
pub const MAX_LEVEL: u8 = 6;
/// The lattice tile heights are stored on.
pub const STEP: f32 = 0.002;

fn quantum(h: f32) -> i64 {
    (f64::from(h) / f64::from(STEP)).round() as i64
}
fn value(q: i64) -> f32 {
    (q as f64 * f64::from(STEP)) as f32
}
/// A height on the storage lattice.
pub fn snap(h: f32) -> f32 {
    value(quantum(h))
}

/// The deepest level a base grid `spacing` apart refines to.
fn deepest(spacing: f32) -> u8 {
    let mut level = 0;
    while level < MAX_LEVEL && spacing / f32::from(1_u16 << (level + 1)) >= FINEST - 1e-6 {
        level += 1;
    }
    level
}

/// Triangle interpolation on a cell drawn as two triangles split from its
/// +x corner to its +z corner.
fn on_cell(h00: f32, h10: f32, h01: f32, h11: f32, fx: f32, fz: f32) -> f32 {
    if fx + fz <= 1. {
        h00 + (h10 - h00) * fx + (h01 - h00) * fz
    } else {
        h11 + (h01 - h11) * (1. - fx) + (h10 - h11) * (1. - fz)
    }
}

/// A sample an edit visits: its level, its index on that level's grid
/// (from the terrain's first sample), where it is and its height, in the
/// terrain's own units.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub level: u8,
    pub i: i64,
    pub j: i64,
    pub p: [f32; 2],
    pub h: f32,
}

/// A cell [`FieldMut::set_holes`] visits: its level, index, middle and the
/// heights of its corners (`(i, j)`, `(i + 1, j)`, `(i, j + 1)`,
/// `(i + 1, j + 1)`).
#[derive(Clone, Copy, Debug)]
pub struct Cell {
    pub level: u8,
    pub i: i64,
    pub j: i64,
    pub middle: [f32; 2],
    pub corners: [f32; 4],
}

/// A terrain's heights, read.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub width: u32,
    pub depth: u32,
    pub spacing: f32,
    pub heights: &'a [f32],
    pub holes: &'a [u32],
    pub tiles: &'a Tiles,
}

impl<'a> Field<'a> {
    pub fn of(kind: &'a EntityKind) -> Option<Self> {
        match kind {
            EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                holes,
                tiles,
                ..
            } if *width >= 2
                && *depth >= 2
                && heights.len() == (*width as usize) * (*depth as usize) =>
            {
                Some(Self {
                    width: *width,
                    depth: *depth,
                    spacing: *spacing,
                    heights,
                    holes,
                    tiles,
                })
            }
            _ => None,
        }
    }
    /// Feeds everything the drawn surface depends on to `state`: two fields
    /// that hash differently are drawn differently.
    pub fn hash_into(&self, state: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        (self.width, self.depth, self.spacing.to_bits()).hash(state);
        crate::geometry::hash_floats(self.heights, state);
        self.holes.hash(state);
        for (key, tile) in &self.tiles.map {
            key.hash(state);
            crate::geometry::hash_floats(&tile.heights, state);
            tile.holes.hash(state);
        }
    }
    /// The far corner of the terrain, from its first sample.
    pub fn extent(&self) -> [f32; 2] {
        [
            (self.width - 1) as f32 * self.spacing,
            (self.depth - 1) as f32 * self.spacing,
        ]
    }
    /// The deepest level this terrain refines to.
    pub fn deepest(&self) -> u8 {
        deepest(self.spacing)
    }
    /// The spacing of a level's samples.
    pub fn spacing_of(&self, level: u8) -> f32 {
        self.spacing / f32::from(1_u16 << level)
    }
    fn span(&self, level: u8) -> f32 {
        self.spacing_of(level) * TILE as f32
    }
    fn key_at(&self, level: u8, p: [f32; 2]) -> TileKey {
        let span = self.span(level);
        TileKey {
            level,
            x: (p[0] / span).floor() as i32,
            z: (p[1] / span).floor() as i32,
        }
    }
    pub fn contains(&self, p: [f32; 2]) -> bool {
        let e = self.extent();
        p[0] >= -1e-4 && p[1] >= -1e-4 && p[0] <= e[0] + 1e-4 && p[1] <= e[1] + 1e-4
    }
    fn clamp(&self, p: [f32; 2]) -> [f32; 2] {
        let e = self.extent();
        [p[0].clamp(0., e[0]), p[1].clamp(0., e[1])]
    }
    /// The level the point is drawn at: the deepest tile over it, or 0.
    pub fn drawn_level(&self, p: [f32; 2]) -> u8 {
        if self.tiles.is_empty() {
            return 0;
        }
        (1..=self.deepest())
            .rev()
            .find(|&level| {
                self.tiles.has_level(level) && self.tiles.get(self.key_at(level, p)).is_some()
            })
            .unwrap_or(0)
    }
    /// The height one level gives at a point (base grid for 0), if it has
    /// samples there.
    pub fn level_height(&self, level: u8, p: [f32; 2]) -> Option<f32> {
        let s = self.spacing_of(level);
        if level == 0 {
            let (w, d) = (self.width as usize, self.depth as usize);
            let x = (p[0] / s).clamp(0., (w - 1) as f32);
            let z = (p[1] / s).clamp(0., (d - 1) as f32);
            let (i, k) = ((x as usize).min(w - 2), (z as usize).min(d - 2));
            let h = |i: usize, k: usize| self.heights[k * w + i];
            return Some(on_cell(
                h(i, k),
                h(i + 1, k),
                h(i, k + 1),
                h(i + 1, k + 1),
                x - i as f32,
                z - k as f32,
            ));
        }
        let key = self.key_at(level, p);
        let tile = self.tiles.get(key)?;
        let x = (p[0] / s - (key.x as f32 * TILE as f32)).clamp(0., TILE as f32);
        let z = (p[1] / s - (key.z as f32 * TILE as f32)).clamp(0., TILE as f32);
        let (a, b) = ((x as usize).min(TILE - 1), (z as usize).min(TILE - 1));
        Some(on_cell(
            tile.height(a, b),
            tile.height(a + 1, b),
            tile.height(a, b + 1),
            tile.height(a + 1, b + 1),
            x - a as f32,
            z - b as f32,
        ))
    }
    /// The height drawn at a point, or None off the terrain.
    pub fn height(&self, p: [f32; 2]) -> Option<f32> {
        if !self.contains(p) {
            return None;
        }
        let p = self.clamp(p);
        self.drawn_height(self.drawn_level(p), p)
    }
    /// Whether the cell drawn at a point is open.
    pub fn open(&self, p: [f32; 2]) -> bool {
        let level = self.drawn_level(p);
        let s = self.spacing_of(level);
        let (i, j) = ((p[0] / s).floor() as i64, (p[1] / s).floor() as i64);
        self.cell_open(level, i, j)
    }
    fn cell_open(&self, level: u8, i: i64, j: i64) -> bool {
        if level == 0 {
            let cells = i64::from(self.width) - 1;
            return i >= 0 && j >= 0 && i < cells && self.holes.contains(&((j * cells + i) as u32));
        }
        let key = TileKey {
            level,
            x: i.div_euclid(TILE as i64) as i32,
            z: j.div_euclid(TILE as i64) as i32,
        };
        self.tiles.get(key).is_some_and(|t| {
            t.open(
                i.rem_euclid(TILE as i64) as usize,
                j.rem_euclid(TILE as i64) as usize,
            )
        })
    }
    /// The stored height of a level's sample, if that level has it.
    pub fn sample(&self, level: u8, i: i64, j: i64) -> Option<f32> {
        if level == 0 {
            let (w, d) = (i64::from(self.width), i64::from(self.depth));
            return (i >= 0 && j >= 0 && i < w && j < d)
                .then(|| self.heights[(j * w + i) as usize]);
        }
        let t = TILE as i64;
        for x in tile_indices(i) {
            for z in tile_indices(j) {
                if let Some(tile) = self.tiles.get(TileKey { level, x, z }) {
                    return Some(tile.height(
                        (i - i64::from(x) * t) as usize,
                        (j - i64::from(z) * t) as usize,
                    ));
                }
            }
        }
        None
    }
    /// Visits every stored sample of every level inside the rectangle once.
    pub fn samples(&self, lo: [f32; 2], hi: [f32; 2], visit: &mut impl FnMut(Sample)) {
        let e = self.extent();
        let (lo, hi) = (
            [lo[0].max(0.), lo[1].max(0.)],
            [hi[0].min(e[0]), hi[1].min(e[1])],
        );
        if lo[0] > hi[0] || lo[1] > hi[1] {
            return;
        }
        let range =
            |s: f32, a: f32, b: f32| ((a / s - 1e-4).ceil() as i64, (b / s + 1e-4).floor() as i64);
        let (w, d) = (i64::from(self.width), i64::from(self.depth));
        let (i0, i1) = range(self.spacing, lo[0], hi[0]);
        let (j0, j1) = range(self.spacing, lo[1], hi[1]);
        for j in j0.max(0)..=j1.min(d - 1) {
            for i in i0.max(0)..=i1.min(w - 1) {
                let h = self.heights[(j * w + i) as usize];
                let p = [i as f32 * self.spacing, j as f32 * self.spacing];
                visit(Sample {
                    level: 0,
                    i,
                    j,
                    p,
                    h,
                });
            }
        }
        for level in 1..=self.deepest() {
            if !self.tiles.has_level(level) {
                continue;
            }
            let s = self.spacing_of(level);
            let (i0, i1) = range(s, lo[0], hi[0]);
            let (j0, j1) = range(s, lo[1], hi[1]);
            // Only the tiles the rectangle meets (and their neighbours below,
            // which share its first row and column).
            let t = TILE as i64;
            let keys = (j0.max(0).div_euclid(t) - 1..=j1.div_euclid(t)).flat_map(|z| {
                (i0.max(0).div_euclid(t) - 1..=i1.div_euclid(t)).map(move |x| TileKey {
                    level,
                    x: x as i32,
                    z: z as i32,
                })
            });
            for (key, tile) in keys.filter_map(|k| self.tiles.get(k).map(|t| (k, t))) {
                let (bx, bz) = (
                    i64::from(key.x) * TILE as i64,
                    i64::from(key.z) * TILE as i64,
                );
                for j in j0.max(bz)..=j1.min(bz + TILE as i64) {
                    for i in i0.max(bx)..=i1.min(bx + TILE as i64) {
                        let p = [i as f32 * s, j as f32 * s];
                        if !self.contains(p) || !self.owns(key, i, j) {
                            continue;
                        }
                        let h = tile.height((i - bx) as usize, (j - bz) as usize);
                        visit(Sample { level, i, j, p, h });
                    }
                }
            }
        }
    }
    /// Whether a tile is the one an edge sample it shares is visited from:
    /// the lowest of the tiles holding it.
    fn owns(&self, key: TileKey, i: i64, j: i64) -> bool {
        let t = TILE as i64;
        if i.rem_euclid(t) != 0 && j.rem_euclid(t) != 0 {
            return true;
        }
        let mut owner = None;
        for z in tile_indices(j) {
            for x in tile_indices(i) {
                let k = TileKey {
                    level: key.level,
                    x,
                    z,
                };
                if self.tiles.get(k).is_some() && owner.is_none_or(|o: TileKey| (z, x) < (o.z, o.x))
                {
                    owner = Some(k);
                }
            }
        }
        owner == Some(key)
    }
    /// The levels that have samples (0, the base grid, always).
    pub fn levels(&self) -> impl Iterator<Item = u8> + '_ {
        (0..=self.deepest()).filter(|&l| l == 0 || self.tiles.has_level(l))
    }
    /// A smooth surface through the samples of the level drawn at a point:
    /// Catmull-Rom across its cell, from the four by four samples round it.
    pub fn curved(&self, p: [f32; 2]) -> Option<f32> {
        if !self.contains(p) {
            return None;
        }
        let p = self.clamp(p);
        let level = self.drawn_level(p);
        let s = self.spacing_of(level);
        let (x, z) = (p[0] / s, p[1] / s);
        let (i, j) = (x.floor() as i64, z.floor() as i64);
        let (fx, fz) = (x - i as f32, z - j as f32);
        let (cols, rows) = if level == 0 {
            (i64::from(self.width) - 1, i64::from(self.depth) - 1)
        } else {
            self.cell_count(level)
        };
        let at = |a: i64, b: i64| {
            let (a, b) = (a.clamp(0, cols), b.clamp(0, rows));
            self.sample(level, a, b)
                .or_else(|| self.level_height(level, [a as f32 * s, b as f32 * s]))
        };
        let mut row = [0_f32; 4];
        for (k, dj) in (-1..=2).enumerate() {
            let q = [
                at(i - 1, j + dj)?,
                at(i, j + dj)?,
                at(i + 1, j + dj)?,
                at(i + 2, j + dj)?,
            ];
            row[k] = catmull_rom(q, fx);
        }
        Some(catmull_rom(row, fz))
    }
    /// The drawn heights on a grid from `lo`, `spacing` apart, `width` by
    /// `depth` samples, row by row with X fastest; None off the terrain.
    pub fn grid(&self, lo: [f32; 2], spacing: f32, width: usize, depth: usize) -> Vec<Option<f32>> {
        let mut out = Vec::with_capacity(width * depth);
        for b in 0..depth {
            for a in 0..width {
                out.push(self.height([lo[0] + a as f32 * spacing, lo[1] + b as f32 * spacing]));
            }
        }
        out
    }
    /// The finest spacing drawn anywhere within `reach` of a point.
    pub fn finest_near(&self, p: [f32; 2], reach: f32) -> f32 {
        let (lo, hi) = ([p[0] - reach, p[1] - reach], [p[0] + reach, p[1] + reach]);
        (1..=self.deepest())
            .rev()
            .find(|&level| {
                self.tiles.has_level(level)
                    && self
                        .tiles
                        .level(level)
                        .any(|(k, _)| self.overlaps(k, lo, hi))
            })
            .map_or(self.spacing, |level| self.spacing_of(level))
    }
    fn overlaps(&self, k: TileKey, lo: [f32; 2], hi: [f32; 2]) -> bool {
        let span = self.span(k.level);
        let (x0, z0) = (k.x as f32 * span, k.z as f32 * span);
        x0 <= hi[0] && x0 + span >= lo[0] && z0 <= hi[1] && z0 + span >= lo[1]
    }
    /// Visits every drawn cell meeting the rectangle, at the level it is
    /// drawn at: `(level, i, j)`.
    pub fn cells(&self, lo: [f32; 2], hi: [f32; 2], visit: &mut impl FnMut(u8, i64, i64)) {
        let s = self.spacing;
        let cols = i64::from(self.width) - 2;
        let rows = i64::from(self.depth) - 2;
        let (i0, i1) = (
            ((lo[0] / s).floor() as i64).max(0),
            ((hi[0] / s).floor() as i64).min(cols),
        );
        let (j0, j1) = (
            ((lo[1] / s).floor() as i64).max(0),
            ((hi[1] / s).floor() as i64).min(rows),
        );
        for j in j0..=j1 {
            for i in i0..=i1 {
                self.cell_tree(0, i, j, lo, hi, visit);
            }
        }
    }
    fn cell_tree(
        &self,
        level: u8,
        i: i64,
        j: i64,
        lo: [f32; 2],
        hi: [f32; 2],
        visit: &mut impl FnMut(u8, i64, i64),
    ) {
        let s = self.spacing_of(level);
        let (x0, z0) = (i as f32 * s, j as f32 * s);
        if x0 > hi[0] || x0 + s < lo[0] || z0 > hi[1] || z0 + s < lo[1] {
            return;
        }
        let drawn = self.drawn_level([x0 + s / 2., z0 + s / 2.]);
        if drawn <= level {
            visit(level, i, j);
            return;
        }
        for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            self.cell_tree(level + 1, i * 2 + di, j * 2 + dj, lo, hi, visit);
        }
    }

    /// The height a level draws at a point. A cell on its tile's border may
    /// have corners pinned to a coarser level beside it, as the mesh draws
    /// them.
    fn drawn_height(&self, level: u8, p: [f32; 2]) -> Option<f32> {
        if level == 0 {
            return self.level_height(0, p);
        }
        let s = self.spacing_of(level);
        let (x, z) = (p[0] / s, p[1] / s);
        let t = TILE as i64;
        let (i, j) = (
            (x.floor() as i64).min(self.cell_count(level).0 - 1),
            (z.floor() as i64).min(self.cell_count(level).1 - 1),
        );
        let (a, b) = (i.rem_euclid(t), j.rem_euclid(t));
        if a != 0 && b != 0 && a != t - 1 && b != t - 1 {
            return self.level_height(level, p);
        }
        Some(on_cell(
            self.vertex(level, i, j),
            self.vertex(level, i + 1, j),
            self.vertex(level, i, j + 1),
            self.vertex(level, i + 1, j + 1),
            x - i as f32,
            z - j as f32,
        ))
    }
    /// Cells across and along at a level.
    fn cell_count(&self, level: u8) -> (i64, i64) {
        (
            (i64::from(self.width) - 1) << level,
            (i64::from(self.depth) - 1) << level,
        )
    }
    /// The height a vertex of a level is drawn at: its own, or where a
    /// coarser level is drawn beside it, that level's surface there, so no
    /// crack opens between them.
    fn vertex(&self, level: u8, i: i64, j: i64) -> f32 {
        let s = self.spacing_of(level);
        let p = [i as f32 * s, j as f32 * s];
        let own = self
            .sample(level, i, j)
            .or_else(|| self.level_height(level, p))
            .unwrap_or(0.);
        // Only a vertex on its tile's border can meet a coarser level.
        let t = TILE as i64;
        if level == 0 || (i.rem_euclid(t) != 0 && j.rem_euclid(t) != 0) {
            return own;
        }
        let coarser = [(-0.5, -0.5), (0.5, -0.5), (-0.5, 0.5), (0.5, 0.5)]
            .into_iter()
            .map(|(dx, dz)| [p[0] + dx * s, p[1] + dz * s])
            .filter(|c| self.contains(*c))
            .map(|c| self.drawn_level(c))
            .filter(|&l| l < level)
            .min();
        match coarser {
            Some(l) => self.drawn_height(l, p).unwrap_or(own),
            None => own,
        }
    }
}

/// A map with small integer keys.
pub(crate) type QuickMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Quick>>;

/// The Catmull-Rom curve through four evenly spaced values, between the
/// middle two (`t` from 0 to 1).
fn catmull_rom(q: [f32; 4], t: f32) -> f32 {
    let [a, b, c, d] = q;
    b + 0.5 * t * (c - a + t * (2. * a - 5. * b + 4. * c - d + t * (3. * (b - c) + d - a)))
}

/// A quick hash for small integer keys.
#[derive(Default)]
pub(crate) struct Quick(u64);

impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        // The multiply leaves a key's high bits out of the hash's low ones,
        // and a hash map picks its slot by the low ones: keys alike in
        // their low bits (grid indices packed into one number) would share
        // a slot. Fold the high half down.
        self.0 ^ (self.0 >> 32)
    }
    fn write(&mut self, bytes: &[u8]) {
        for b in bytes {
            self.write_u64(u64::from(*b));
        }
    }
    fn write_u8(&mut self, v: u8) {
        self.write_u64(u64::from(v));
    }
    fn write_i64(&mut self, v: i64) {
        self.write_u64(v as u64);
    }
    fn write_u64(&mut self, v: u64) {
        self.0 = (self.0.rotate_left(5) ^ v).wrapping_mul(0x51_7c_c1_b7_27_22_0a_95);
    }
}

/// The tiles (along one axis) holding sample `i`: one, or two on an edge.
fn tile_indices(i: i64) -> impl Iterator<Item = i32> {
    let t = TILE as i64;
    let first = i.div_euclid(t) as i32;
    let edge = i.rem_euclid(t) == 0;
    std::iter::once(first).chain(edge.then_some(first - 1))
}
