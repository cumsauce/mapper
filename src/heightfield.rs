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
use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    sync::{Arc, OnceLock},
};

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

/// Where a tile lies: its level and its place among that level's tiles.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TileKey {
    pub level: u8,
    pub x: i32,
    pub z: i32,
}

impl TileKey {
    fn name(self) -> String {
        format!("{}:{}:{}", self.level, self.x, self.z)
    }
    fn parse(name: &str) -> Option<Self> {
        let mut parts = name.split(':');
        let key = Self {
            level: parts.next()?.parse().ok()?,
            x: parts.next()?.parse().ok()?,
            z: parts.next()?.parse().ok()?,
        };
        parts.next().is_none().then_some(key)
    }
}

/// One tile: [`SIDE`] by [`SIDE`] heights, row by row with X fastest, and
/// which of its cells are open (tunnel mouths).
#[derive(Debug, Clone, Default)]
pub struct Tile {
    heights: Vec<f32>,
    /// A bit a cell, row by row; empty when none is open.
    holes: Vec<u64>,
    encoded: OnceLock<String>,
}

impl PartialEq for Tile {
    fn eq(&self, other: &Self) -> bool {
        self.heights == other.heights && self.holes == other.holes
    }
}

impl Tile {
    fn new(heights: Vec<f32>) -> Self {
        Self {
            heights: heights.into_iter().map(snap).collect(),
            holes: Vec::new(),
            encoded: OnceLock::new(),
        }
    }
    /// The height at sample `(a, b)` of the tile.
    pub fn height(&self, a: usize, b: usize) -> f32 {
        self.heights[b * SIDE + a]
    }
    /// Whether cell `(a, b)` of the tile is open.
    pub fn open(&self, a: usize, b: usize) -> bool {
        let i = b * TILE + a;
        self.holes
            .get(i / 64)
            .is_some_and(|w| w >> (i % 64) & 1 == 1)
    }
    fn set_open(&mut self, a: usize, b: usize, open: bool) {
        let i = b * TILE + a;
        if open && self.holes.is_empty() {
            self.holes = vec![0; TILE * TILE / 64];
        }
        if let Some(word) = self.holes.get_mut(i / 64) {
            if open {
                *word |= 1 << (i % 64);
            } else {
                *word &= !(1 << (i % 64));
            }
        }
        if self.holes.iter().all(|w| *w == 0) {
            self.holes.clear();
        }
    }

    fn encode(&self) -> &str {
        self.encoded.get_or_init(|| {
            let q: Vec<i64> = self.heights.iter().map(|h| quantum(*h)).collect();
            let mut bytes = vec![b'T', b'1', u8::from(!self.holes.is_empty())];
            for b in 0..SIDE {
                for a in 0..SIDE {
                    let at = |a: usize, b: usize| q[b * SIDE + a];
                    let guess = match (a, b) {
                        (0, 0) => 0,
                        (_, 0) => at(a - 1, 0),
                        (0, _) => at(0, b - 1),
                        _ => at(a - 1, b) + at(a, b - 1) - at(a - 1, b - 1),
                    };
                    varint(&mut bytes, zigzag(at(a, b) - guess));
                }
            }
            for word in &self.holes {
                bytes.extend_from_slice(&word.to_le_bytes());
            }
            let packed = ruzstd::encoding::compress_to_vec(
                bytes.as_slice(),
                ruzstd::encoding::CompressionLevel::Fastest,
            );
            base64::engine::general_purpose::STANDARD_NO_PAD.encode(packed)
        })
    }

    fn decode(text: &str) -> Result<Self, String> {
        use std::io::Read;
        let packed = base64::engine::general_purpose::STANDARD_NO_PAD
            .decode(text)
            .map_err(|e| format!("terrain tile is not base64: {e}"))?;
        let mut bytes = Vec::new();
        ruzstd::decoding::StreamingDecoder::new(packed.as_slice())
            .map_err(|e| format!("terrain tile is not zstd: {e}"))?
            .read_to_end(&mut bytes)
            .map_err(|e| format!("terrain tile is not zstd: {e}"))?;
        if bytes.len() < 3 || &bytes[..2] != b"T1" {
            return Err("terrain tile has an unknown format".into());
        }
        let has_holes = bytes[2] == 1;
        let mut at = 3;
        let mut q = vec![0_i64; SIDE * SIDE];
        for b in 0..SIDE {
            for a in 0..SIDE {
                let get = |q: &[i64], a: usize, b: usize| q[b * SIDE + a];
                let guess = match (a, b) {
                    (0, 0) => 0,
                    (_, 0) => get(&q, a - 1, 0),
                    (0, _) => get(&q, 0, b - 1),
                    _ => get(&q, a - 1, b) + get(&q, a, b - 1) - get(&q, a - 1, b - 1),
                };
                let r = read_varint(&bytes, &mut at).ok_or("terrain tile is cut short")?;
                q[b * SIDE + a] = guess + unzigzag(r);
            }
        }
        let mut holes = Vec::new();
        if has_holes {
            for _ in 0..TILE * TILE / 64 {
                let word = bytes
                    .get(at..at + 8)
                    .ok_or("terrain tile's holes are cut short")?;
                holes.push(u64::from_le_bytes(word.try_into().unwrap_or_default()));
                at += 8;
            }
        }
        if at != bytes.len() {
            return Err("terrain tile has trailing bytes".into());
        }
        let tile = Self {
            heights: q.into_iter().map(value).collect(),
            holes,
            encoded: OnceLock::new(),
        };
        let _ = tile.encoded.set(text.to_string());
        Ok(tile)
    }
}

fn zigzag(v: i64) -> u64 {
    ((v << 1) ^ (v >> 63)) as u64
}
fn unzigzag(v: u64) -> i64 {
    (v >> 1) as i64 ^ -((v & 1) as i64)
}
fn varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}
fn read_varint(bytes: &[u8], at: &mut usize) -> Option<u64> {
    let mut v = 0_u64;
    for shift in (0..64).step_by(7) {
        let b = *bytes.get(*at)?;
        *at += 1;
        v |= u64::from(b & 0x7f) << shift;
        if b < 0x80 {
            return Some(v);
        }
    }
    None
}

/// A terrain's finer tiles, by where they lie. Stored as a map from
/// `level:x:z` to the tile's compressed samples.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Tiles {
    map: BTreeMap<TileKey, Arc<Tile>>,
    /// A bit for each level that has a tile.
    levels: u8,
}

impl Tiles {
    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }
    pub fn len(&self) -> usize {
        self.map.len()
    }
    pub fn get(&self, key: TileKey) -> Option<&Tile> {
        self.map.get(&key).map(Arc::as_ref)
    }
    pub fn keys(&self) -> impl Iterator<Item = TileKey> + '_ {
        self.map.keys().copied()
    }
    fn has_level(&self, level: u8) -> bool {
        self.levels >> level & 1 == 1
    }
    fn insert(&mut self, key: TileKey, tile: Tile) {
        self.levels |= 1 << key.level;
        self.map.insert(key, Arc::new(tile));
    }
    fn get_mut(&mut self, key: TileKey) -> Option<&mut Tile> {
        let tile = Arc::make_mut(self.map.get_mut(&key)?);
        tile.encoded = OnceLock::new();
        Some(tile)
    }
    /// The tiles of one level, in order.
    fn level(&self, level: u8) -> impl Iterator<Item = (TileKey, &Tile)> {
        let from = TileKey {
            level,
            x: i32::MIN,
            z: i32::MIN,
        };
        let to = TileKey {
            level,
            x: i32::MAX,
            z: i32::MAX,
        };
        self.map.range(from..=to).map(|(k, t)| (*k, t.as_ref()))
    }
    /// Checks the tiles fit a base grid `spacing` apart.
    pub fn validate(&self, spacing: f32) -> Result<(), String> {
        let deepest = deepest(spacing);
        match self.map.keys().find(|k| k.level == 0 || k.level > deepest) {
            Some(k) => Err(format!(
                "terrain tile `{}` is not a level from 1 to {deepest} for spacing {spacing}",
                k.name()
            )),
            None => Ok(()),
        }
    }
}

impl Serialize for Tiles {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_map(self.map.iter().map(|(k, t)| (k.name(), t.encode())))
    }
}

impl<'de> Deserialize<'de> for Tiles {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let raw = BTreeMap::<String, String>::deserialize(d)?;
        let mut tiles = Tiles::default();
        for (name, text) in raw {
            let key = TileKey::parse(&name)
                .ok_or_else(|| D::Error::custom(format!("bad terrain tile name `{name}`")))?;
            tiles.insert(key, Tile::decode(&text).map_err(D::Error::custom)?);
        }
        Ok(tiles)
    }
}

impl schemars::JsonSchema for Tiles {
    fn schema_name() -> std::borrow::Cow<'static, str> {
        "TerrainTiles".into()
    }
    fn json_schema(_: &mut schemars::SchemaGenerator) -> schemars::Schema {
        schemars::json_schema!({
            "type": "object",
            "description": "Finer tiles over the base grid, written by terrain edits: `level:x:z` to compressed samples. Leave them as they are; edit heights with terrain ops.",
            "additionalProperties": { "type": "string" }
        })
    }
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

/// A terrain's mesh in its own units: positions, the slope at each (as
/// `[-dh/dx, 1, -dh/dz]`), and triangles.
#[derive(Default)]
pub struct Mesh {
    pub positions: Vec<[f32; 3]>,
    pub slopes: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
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

    /// The drawn mesh, every level at its own spacing, open cells left out.
    pub fn mesh(&self) -> Mesh {
        let mut mesh = Mesh::default();
        let mut index: HashMap<u64, u32, std::hash::BuildHasherDefault<Quick>> = HashMap::default();
        let mut vertex = |mesh: &mut Mesh, level: u8, i: i64, j: i64| -> u32 {
            let key =
                (u64::from(level) << 56) | ((i as u64 & 0xff_ffff) << 28) | (j as u64 & 0xfff_ffff);
            *index.entry(key).or_insert_with(|| {
                let s = self.spacing_of(level);
                mesh.positions
                    .push([i as f32 * s, self.vertex(level, i, j), j as f32 * s]);
                mesh.slopes.push([0.; 3]);
                (mesh.positions.len() - 1) as u32
            })
        };
        let mut cells = Vec::new();
        self.cells([0., 0.], self.extent(), &mut |level, i, j| {
            cells.push((level, i, j))
        });
        for (level, i, j) in cells {
            if self.cell_open(level, i, j) {
                continue;
            }
            let a = vertex(&mut mesh, level, i, j);
            let b = vertex(&mut mesh, level, i + 1, j);
            let c = vertex(&mut mesh, level, i, j + 1);
            let d = vertex(&mut mesh, level, i + 1, j + 1);
            mesh.indices.extend([a, c, b, b, c, d]);
        }
        // Each vertex leans as the faces round it do, weighted by their area.
        for t in mesh.indices.chunks_exact(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|v| mesh.positions[v as usize]);
            let (u, v) = (
                [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
            );
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            // Up, whichever way the face winds.
            let n = if n[1] < 0. { [-n[0], -n[1], -n[2]] } else { n };
            for v in t {
                let slope = &mut mesh.slopes[*v as usize];
                for k in 0..3 {
                    slope[k] += n[k];
                }
            }
        }
        for slope in &mut mesh.slopes {
            *slope = if slope[1] > 1e-12 {
                [slope[0] / slope[1], 1., slope[2] / slope[1]]
            } else {
                [0., 1., 0.]
            };
        }
        mesh
    }

    /// Plan triangles filling `ring` less `holes` (in the terrain's own
    /// units), cut along the triangles the terrain is drawn as, so each lies
    /// over one of them. Parts off the terrain are cut along its base grid.
    pub fn pieces(
        &self,
        ring: &[[f32; 2]],
        holes: &[Vec<[f32; 2]>],
    ) -> Result<Vec<[[f32; 2]; 3]>, String> {
        let triangles = crate::geom::rings::fill(ring, holes)?;
        let corners: Vec<[f32; 2]> = ring.iter().chain(holes.iter().flatten()).copied().collect();
        let mut out = Vec::new();
        for t in triangles {
            let tri = [corners[t[0]], corners[t[1]], corners[t[2]]];
            let lo = [
                tri.iter().map(|p| p[0]).fold(f32::MAX, f32::min),
                tri.iter().map(|p| p[1]).fold(f32::MAX, f32::min),
            ];
            let hi = [
                tri.iter().map(|p| p[0]).fold(f32::MIN, f32::max),
                tri.iter().map(|p| p[1]).fold(f32::MIN, f32::max),
            ];
            let s = self.spacing;
            let (i0, i1) = ((lo[0] / s).floor() as i64, (hi[0] / s).floor() as i64);
            let (j0, j1) = ((lo[1] / s).floor() as i64, (hi[1] / s).floor() as i64);
            for j in j0..=j1 {
                for i in i0..=i1 {
                    let piece = box_cut(&tri, i as f32 * s, j as f32 * s, s);
                    if piece.len() >= 3 {
                        self.piece_tree(0, i, j, piece, &mut out);
                    }
                }
            }
        }
        Ok(out)
    }
    fn piece_tree(
        &self,
        level: u8,
        i: i64,
        j: i64,
        piece: Vec<[f32; 2]>,
        out: &mut Vec<[[f32; 2]; 3]>,
    ) {
        let s = self.spacing_of(level);
        let middle = [(i as f32 + 0.5) * s, (j as f32 + 0.5) * s];
        let inside = level > 0 || self.contains(middle);
        let drawn = if inside { self.drawn_level(middle) } else { 0 };
        if drawn <= level || self.plain(level, i, j) {
            // The two triangles the cell is drawn as: u + w below and above
            // i + j + 1, in cells.
            let diagonal = (i + j + 1) as f32 * s;
            for keep_below in [true, false] {
                let half = half_cut(&piece, |p| p[0] + p[1] - diagonal, keep_below);
                fan(&half, out);
            }
            return;
        }
        for (di, dj) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            let (ci, cj) = (i * 2 + di, j * 2 + dj);
            let child = box_cut(&piece, ci as f32 * s / 2., cj as f32 * s / 2., s / 2.);
            if child.len() >= 3 {
                self.piece_tree(level + 1, ci, cj, child, out);
            }
        }
    }

    /// Whether every finer sample inside a cell lies on the two triangles
    /// the cell itself would be drawn as, so the finer levels add nothing
    /// there (refined but never edited).
    fn plain(&self, level: u8, i: i64, j: i64) -> bool {
        let corners =
            [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)].map(|(a, b)| self.sample(level, a, b));
        let [Some(c0), Some(c1), Some(c2), Some(c3)] = corners else {
            return false;
        };
        for deeper in (level + 1..=self.deepest()).filter(|&l| self.tiles.has_level(l)) {
            let f = 1_i64 << (deeper - level);
            for b in 0..=f {
                for a in 0..=f {
                    if let Some(h) = self.sample(deeper, i * f + a, j * f + b) {
                        let flat =
                            on_cell(c0, c1, c2, c3, a as f32 / f as f32, b as f32 / f as f32);
                        if (h - flat).abs() > 0.004 {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// The drawn surface sampled on one grid at the finest spacing drawn
    /// anywhere: `(width, depth, spacing, heights, open cells)`, as the base
    /// grid's fields are.
    pub fn resampled(&self) -> (u32, u32, f32, Vec<f32>, Vec<u32>) {
        if self.tiles.is_empty() {
            return (
                self.width,
                self.depth,
                self.spacing,
                self.heights.to_vec(),
                self.holes.to_vec(),
            );
        }
        let level = (1..=self.deepest())
            .rev()
            .find(|&l| self.tiles.has_level(l))
            .unwrap_or(0);
        let factor = 1_u32 << level;
        let (w, d) = ((self.width - 1) * factor + 1, (self.depth - 1) * factor + 1);
        let s = self.spacing_of(level);
        let mut heights = Vec::with_capacity((w * d) as usize);
        for j in 0..d {
            for i in 0..w {
                let p = [i as f32 * s, j as f32 * s];
                heights.push(self.height(p).unwrap_or(0.));
            }
        }
        let mut holes = Vec::new();
        for j in 0..d - 1 {
            for i in 0..w - 1 {
                if self.open([(i as f32 + 0.5) * s, (j as f32 + 0.5) * s]) {
                    holes.push(j * (w - 1) + i);
                }
            }
        }
        (w, d, s, heights, holes)
    }
}

/// A map with small integer keys.
pub(crate) type QuickMap<K, V> = HashMap<K, V, std::hash::BuildHasherDefault<Quick>>;

/// A quick hash for small integer keys.
#[derive(Default)]
pub(crate) struct Quick(u64);

impl std::hash::Hasher for Quick {
    fn finish(&self) -> u64 {
        self.0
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

/// A convex polygon cut to one side of the line where `f` is 0.
fn half_cut(poly: &[[f32; 2]], f: impl Fn([f32; 2]) -> f32, keep_below: bool) -> Vec<[f32; 2]> {
    let mut out = Vec::new();
    let side = |p: [f32; 2]| if keep_below { -f(p) } else { f(p) };
    for k in 0..poly.len() {
        let (a, b) = (poly[k], poly[(k + 1) % poly.len()]);
        let (da, db) = (side(a), side(b));
        if da >= 0. {
            out.push(a);
        }
        if (da >= 0.) != (db >= 0.) {
            let t = da / (da - db);
            out.push([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]);
        }
    }
    out
}

/// A convex polygon cut to the square at `(x, z)`, `s` a side.
fn box_cut(poly: &[[f32; 2]], x: f32, z: f32, s: f32) -> Vec<[f32; 2]> {
    let mut p = half_cut(poly, |q| q[0] - x, false);
    p = half_cut(&p, |q| q[0] - (x + s), true);
    p = half_cut(&p, |q| q[1] - z, false);
    half_cut(&p, |q| q[1] - (z + s), true)
}

fn fan(poly: &[[f32; 2]], out: &mut Vec<[[f32; 2]; 3]>) {
    for k in 1..poly.len().saturating_sub(1) {
        let (a, b, c) = (poly[0], poly[k], poly[k + 1]);
        let area = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
        if area.abs() > 1e-7 {
            out.push([a, b, c]);
        }
    }
}

/// A terrain's heights, to change.
pub struct FieldMut<'a> {
    pub width: u32,
    pub depth: u32,
    pub spacing: f32,
    pub heights: &'a mut Vec<f32>,
    pub holes: &'a mut Vec<u32>,
    pub tiles: &'a mut Tiles,
}

impl<'a> FieldMut<'a> {
    pub fn of(kind: &'a mut EntityKind) -> Option<Self> {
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
    pub fn view(&self) -> Field<'_> {
        Field {
            width: self.width,
            depth: self.depth,
            spacing: self.spacing,
            heights: self.heights,
            holes: self.holes,
            tiles: self.tiles,
        }
    }
    /// The coarsest level whose samples are at most `spacing` apart.
    pub fn level_for(&self, spacing: f32) -> u8 {
        let view = self.view();
        (0..=view.deepest())
            .find(|&l| view.spacing_of(l) <= spacing * 1.0001)
            .unwrap_or(view.deepest())
    }
    /// The rectangle clamped to the terrain, or None when it misses it.
    fn clip(&self, lo: [f32; 2], hi: [f32; 2]) -> Option<([f32; 2], [f32; 2])> {
        let e = self.view().extent();
        let lo = [lo[0].max(0.), lo[1].max(0.)];
        let hi = [hi[0].min(e[0]), hi[1].min(e[1])];
        (lo[0] <= hi[0] && lo[1] <= hi[1]).then_some((lo, hi))
    }
    /// Adds tiles with samples at most `spacing` apart over the rectangle,
    /// sampled from the surface as drawn. Returns how many it added.
    pub fn refine(&mut self, lo: [f32; 2], hi: [f32; 2], spacing: f32) -> usize {
        self.refine_where(lo, hi, spacing, |_, _| true)
    }
    /// As [`Self::refine`], only the tiles whose rectangle `keep` accepts.
    pub fn refine_where(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        spacing: f32,
        keep: impl Fn([f32; 2], [f32; 2]) -> bool,
    ) -> usize {
        let level = self.level_for(spacing);
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return 0;
        };
        if level == 0 {
            return 0;
        }
        let (span, s) = {
            let v = self.view();
            (v.span(level), v.spacing_of(level))
        };
        let (x0, x1) = (
            (lo[0] / span).floor() as i32,
            ((hi[0] - 1e-4).max(lo[0]) / span).floor() as i32,
        );
        let (z0, z1) = (
            (lo[1] / span).floor() as i32,
            ((hi[1] - 1e-4).max(lo[1]) / span).floor() as i32,
        );
        let mut added = 0;
        for z in z0..=z1 {
            for x in x0..=x1 {
                let key = TileKey { level, x, z };
                let origin = [x as f32 * span, z as f32 * span];
                if self.tiles.get(key).is_some()
                    || !keep(origin, [origin[0] + span, origin[1] + span])
                {
                    continue;
                }
                let tile = {
                    let view = self.view();
                    let origin = [x as f32 * span, z as f32 * span];
                    let mut heights = Vec::with_capacity(SIDE * SIDE);
                    for b in 0..SIDE {
                        for a in 0..SIDE {
                            let p =
                                view.clamp([origin[0] + a as f32 * s, origin[1] + b as f32 * s]);
                            heights.push(view.height(p).unwrap_or(0.));
                        }
                    }
                    let mut tile = Tile::new(heights);
                    for b in 0..TILE {
                        for a in 0..TILE {
                            let middle = [
                                origin[0] + (a as f32 + 0.5) * s,
                                origin[1] + (b as f32 + 0.5) * s,
                            ];
                            if view.contains(middle) && view.open(middle) {
                                tile.set_open(a, b, true);
                            }
                        }
                    }
                    tile
                };
                self.tiles.insert(key, tile);
                added += 1;
            }
        }
        added
    }
    /// Gives every sample of every level inside the rectangle the height `f`
    /// returns for it (given the terrain as it was before this edit).
    /// Returns how many samples changed.
    pub fn edit(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        mut f: impl FnMut(&Field, Sample) -> f32,
    ) -> usize {
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return 0;
        };
        let mut writes: Vec<(u8, i64, i64, f32)> = Vec::new();
        {
            let view = self.view();
            view.samples(lo, hi, &mut |sample| {
                let next = f(&view, sample);
                let next = if sample.level == 0 { next } else { snap(next) };
                if next != sample.h {
                    writes.push((sample.level, sample.i, sample.j, next));
                }
            });
        }
        let w = self.width as usize;
        for &(level, i, j, h) in &writes {
            if level == 0 {
                self.heights[j as usize * w + i as usize] = h;
                continue;
            }
            for x in tile_indices(i) {
                for z in tile_indices(j) {
                    if let Some(tile) = self.tiles.get_mut(TileKey { level, x, z }) {
                        let (a, b) = (
                            (i - i64::from(x) * TILE as i64) as usize,
                            (j - i64::from(z) * TILE as i64) as usize,
                        );
                        tile.heights[b * SIDE + a] = h;
                    }
                }
            }
        }
        writes.len()
    }
    /// Opens or closes the cells of every level inside the rectangle as `f`
    /// says (None leaves one as it is).
    pub fn set_holes(
        &mut self,
        lo: [f32; 2],
        hi: [f32; 2],
        mut f: impl FnMut(&Field, Cell) -> Option<bool>,
    ) {
        let Some((lo, hi)) = self.clip(lo, hi) else {
            return;
        };
        let mut changes: Vec<(u8, i64, i64, bool)> = Vec::new();
        {
            let view = self.view();
            for level in 0..=view.deepest() {
                if level > 0 && !view.tiles.has_level(level) {
                    continue;
                }
                let s = view.spacing_of(level);
                let cells_of = |a: f32, b: f32| ((a / s).floor() as i64, (b / s).floor() as i64);
                let (i0, i1) = cells_of(lo[0], hi[0]);
                let (j0, j1) = cells_of(lo[1], hi[1]);
                let (cols, rows) = (
                    (i64::from(self.width) - 1) << level,
                    (i64::from(self.depth) - 1) << level,
                );
                for j in j0.max(0)..=j1.min(rows - 1) {
                    for i in i0.max(0)..=i1.min(cols - 1) {
                        let corners = [(i, j), (i + 1, j), (i, j + 1), (i + 1, j + 1)]
                            .map(|(a, b)| view.sample(level, a, b));
                        let [Some(c0), Some(c1), Some(c2), Some(c3)] = corners else {
                            continue;
                        };
                        let middle = [(i as f32 + 0.5) * s, (j as f32 + 0.5) * s];
                        if let Some(open) = f(
                            &view,
                            Cell {
                                level,
                                i,
                                j,
                                middle,
                                corners: [c0, c1, c2, c3],
                            },
                        ) && open != view.cell_open(level, i, j)
                        {
                            changes.push((level, i, j, open));
                        }
                    }
                }
            }
        }
        let cells = i64::from(self.width) - 1;
        let mut base: BTreeSet<u32> = self.holes.iter().copied().collect();
        for (level, i, j, open) in changes {
            if level == 0 {
                let index = (j * cells + i) as u32;
                if open {
                    base.insert(index);
                } else {
                    base.remove(&index);
                }
                continue;
            }
            let key = TileKey {
                level,
                x: i.div_euclid(TILE as i64) as i32,
                z: j.div_euclid(TILE as i64) as i32,
            };
            if let Some(tile) = self.tiles.get_mut(key) {
                tile.set_open(
                    i.rem_euclid(TILE as i64) as usize,
                    j.rem_euclid(TILE as i64) as usize,
                    open,
                );
            }
        }
        *self.holes = base.into_iter().collect();
    }
    /// Closes every open cell.
    pub fn clear_holes(&mut self) {
        self.holes.clear();
        let open: Vec<TileKey> = self
            .tiles
            .map
            .iter()
            .filter(|(_, t)| !t.holes.is_empty())
            .map(|(k, _)| *k)
            .collect();
        for key in open {
            if let Some(tile) = self.tiles.get_mut(key) {
                tile.holes.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn terrain(width: u32, depth: u32, spacing: f32) -> EntityKind {
        EntityKind::Terrain {
            width,
            depth,
            spacing,
            heights: (0..width * depth)
                .map(|i| (i % width) as f32 * 0.5)
                .collect(),
            material: None,
            layers: vec![],
            holes: vec![],
            tiles: Tiles::default(),
        }
    }

    #[test]
    fn refining_keeps_the_surface_and_edits_reach_every_level() {
        let mut kind = terrain(33, 33, 4.);
        let before: Vec<f32> = (0..50)
            .map(|k| {
                Field::of(&kind)
                    .unwrap()
                    .height([k as f32 * 2.37, 40. + k as f32])
                    .unwrap()
            })
            .collect();
        let mut field = FieldMut::of(&mut kind).unwrap();
        assert!(field.refine([10., 10.], [60., 60.], 0.5) > 0);
        let view = field.view();
        assert_eq!(view.drawn_level([20., 20.]), 3);
        for (k, h) in before.iter().enumerate() {
            let after = view.height([k as f32 * 2.37, 40. + k as f32]).unwrap();
            assert!((after - h).abs() < 0.01, "{after} against {h}");
        }
        let changed = field.edit([20., 20.], [30., 30.], |_, s| s.h + 1.);
        assert!(changed > 400, "{changed}");
        let view = field.view();
        let lifted = view.height([25.3, 25.1]).unwrap();
        assert!((lifted - (25.3 / 8. + 1.)).abs() < 0.01, "{lifted}");
        // The base grid followed.
        assert!((view.level_height(0, [24., 24.]).unwrap() - (3. + 1.)).abs() < 1e-4);
    }

    #[test]
    fn tiles_survive_storage_exactly() {
        let mut kind = terrain(33, 33, 4.);
        let mut field = FieldMut::of(&mut kind).unwrap();
        field.refine([0., 0.], [40., 40.], 1.);
        field.edit([0., 0.], [40., 40.], |_, s| {
            s.h + (s.p[0] * 0.31).sin() * 3.
        });
        field.set_holes([8., 8.], [9.5, 9.5], |_, c| Some(c.level > 0));
        let json = serde_json::to_string(&kind).unwrap();
        let back: EntityKind = serde_json::from_str(&json).unwrap();
        assert_eq!(back, kind);
        let field = Field::of(&back).unwrap();
        assert!(field.open([8.6, 8.6]));
        assert!(!field.open([20., 20.]));
    }

    /// The mesh's height at a plan point, from the triangles whose middles
    /// pass `side`.
    fn mesh_height(mesh: &Mesh, p: [f32; 2], side: impl Fn([f32; 2]) -> bool) -> Option<f32> {
        for t in mesh.indices.chunks(3) {
            let [a, b, c] = [t[0], t[1], t[2]].map(|v| mesh.positions[v as usize]);
            if !side([(a[0] + b[0] + c[0]) / 3., (a[2] + b[2] + c[2]) / 3.]) {
                continue;
            }
            let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            let u = ((b[2] - c[2]) * (p[0] - c[0]) + (c[0] - b[0]) * (p[1] - c[2])) / det;
            let v = ((c[2] - a[2]) * (p[0] - c[0]) + (a[0] - c[0]) * (p[1] - c[2])) / det;
            if u >= -1e-4 && v >= -1e-4 && 1. - u - v >= -1e-4 {
                return Some(u * a[1] + v * b[1] + (1. - u - v) * c[1]);
            }
        }
        None
    }

    #[test]
    fn the_mesh_has_no_cracks_where_levels_meet() {
        let mut kind = terrain(17, 17, 4.);
        let mut field = FieldMut::of(&mut kind).unwrap();
        field.refine([16., 16.], [24., 24.], 0.5);
        // A bump inside the fine tile only, as an edit there leaves it.
        field.edit([16., 16.], [24., 24.], |_, s| {
            s.h + ((s.p[0] - 16.) * (24. - s.p[0]) * (s.p[1] - 16.) * (24. - s.p[1])).max(0.) / 64.
        });
        // And a fine wobble on the seam itself, which the coarse side cannot follow.
        field.edit([16., 16.], [16., 48.], |_, s| {
            s.h + if s.level > 0 {
                (s.p[1] * 3.).sin() * 0.3
            } else {
                0.
            }
        });
        let mesh = field.view().mesh();
        let mut z = 0.13;
        while z < 64. {
            let p = [16., z];
            let west = mesh_height(&mesh, p, |m| m[0] < 16.).unwrap();
            let east = mesh_height(&mesh, p, |m| m[0] > 16.).unwrap();
            assert!(
                (west - east).abs() < 1e-3,
                "a crack at z {z}: {west} against {east}"
            );
            z += 0.37;
        }
    }

    #[test]
    fn pieces_follow_every_level() {
        let mut kind = terrain(17, 17, 4.);
        let mut field = FieldMut::of(&mut kind).unwrap();
        field.refine([16., 16.], [24., 24.], 0.5);
        // Bumps on the fine tile in [16, 24]; the rest of it stays plain.
        field.edit([16., 16.], [24., 24.], |_, s| {
            if s.level > 0 {
                s.h + (s.p[0] * 2.1).sin() * 0.2
            } else {
                s.h
            }
        });
        let view = field.view();
        let ring = [[10., 10.], [30., 10.], [30., 30.], [10., 30.]];
        let pieces = view.pieces(&ring, &[]).unwrap();
        let area: f32 = pieces
            .iter()
            .map(|[a, b, c]| {
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.
            })
            .sum();
        assert!((area - 400.).abs() < 0.01, "{area}");
        // Pieces inside the fine tile are no larger than its cells' triangles.
        let s = view.spacing_of(view.drawn_level([20., 20.]));
        for [a, b, c] in &pieces {
            let m = [(a[0] + b[0] + c[0]) / 3., (a[1] + b[1] + c[1]) / 3.];
            if m[0] > 16.5 && m[0] < 23.5 && m[1] > 16.5 && m[1] < 23.5 {
                let size = [a, b, c]
                    .iter()
                    .map(|p| (p[0] - m[0]).hypot(p[1] - m[1]))
                    .fold(0., f32::max);
                assert!(size <= s, "a piece {size} m across in {s} m cells");
            }
        }
        // The refined tile's untouched cells are cut as the base cells.
        assert!(pieces.iter().any(|[a, b, c]| {
            let m = [(a[0] + b[0] + c[0]) / 3., (a[1] + b[1] + c[1]) / 3.];
            let area = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.;
            m[0] > 28. && m[1] > 28. && area > 0.5
        }));
    }
}
