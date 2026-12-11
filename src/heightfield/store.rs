//! How tiles are kept: their samples, compressed, as one string each.
use super::{SIDE, TILE, deepest, quantum, snap, value};
use base64::Engine;
use serde::{Deserialize, Deserializer, Serialize, Serializer, de::Error as _};
use std::{
    collections::BTreeMap,
    sync::{Arc, OnceLock},
};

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
    pub(super) heights: Vec<f32>,
    /// A bit a cell, row by row; empty when none is open.
    pub(super) holes: Vec<u64>,
    pub(super) encoded: OnceLock<String>,
}

impl PartialEq for Tile {
    fn eq(&self, other: &Self) -> bool {
        self.heights == other.heights && self.holes == other.holes
    }
}

impl Tile {
    pub(super) fn new(heights: Vec<f32>) -> Self {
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
    pub(super) fn set_open(&mut self, a: usize, b: usize, open: bool) {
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

    pub(super) fn encode(&self) -> &str {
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

    pub(super) fn decode(text: &str) -> Result<Self, String> {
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
    pub(super) map: BTreeMap<TileKey, Arc<Tile>>,
    /// A bit for each level that has a tile.
    pub(super) levels: u8,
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
    pub(super) fn has_level(&self, level: u8) -> bool {
        self.levels >> level & 1 == 1
    }
    pub(super) fn insert(&mut self, key: TileKey, tile: Tile) {
        self.levels |= 1 << key.level;
        self.map.insert(key, Arc::new(tile));
    }
    pub(super) fn remove(&mut self, key: TileKey) -> Option<Arc<Tile>> {
        let tile = self.map.remove(&key)?;
        self.levels = self.map.keys().fold(0, |l, k| l | 1 << k.level);
        Some(tile)
    }
    pub(super) fn get_mut(&mut self, key: TileKey) -> Option<&mut Tile> {
        let tile = Arc::make_mut(self.map.get_mut(&key)?);
        tile.encoded = OnceLock::new();
        Some(tile)
    }
    /// The tiles of one level, in order.
    pub(super) fn level(&self, level: u8) -> impl Iterator<Item = (TileKey, &Tile)> {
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
