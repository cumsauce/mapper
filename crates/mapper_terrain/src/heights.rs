//! A terrain's heights as Mapper exports them (`NAME.terrain-N.heights`,
//! `MHT2`, or `MHT1` from older exports), and the quadtree of grid patches that draws them with
//! continuous levels of detail (CDLOD, Strugar 2010): patches near the
//! camera are small and dense, far ones large and coarse, and each vertex
//! morphs to the next coarser grid before its patch gives way to a larger one,
//! so nothing pops or cracks.
//!
//! [`Heights::read`] parses the file, [`Pyramid`] keeps the lowest and highest
//! ground under every patch, and [`select`] picks the patches for a camera.

/// The samples of an `MHT2` file, after its 32-byte header: each height as
/// its zigzagged difference from the one before it in its row, all the low
/// bytes, then all the high bytes, then the flags, deflated together. Ground
/// changes little from sample to sample, so this is around a tenth of the
/// plain size.
pub fn pack(width: usize, samples: &[u16], flags: &[u8]) -> Vec<u8> {
    let n = samples.len();
    let mut planes = vec![0u8; n * 3];
    for (row, values) in samples.chunks(width.max(1)).enumerate() {
        let mut before = 0u16;
        for (x, &v) in values.iter().enumerate() {
            let step = v.wrapping_sub(before) as i16;
            let [low, high] = (((step << 1) ^ (step >> 15)) as u16).to_le_bytes();
            planes[row * width + x] = low;
            planes[n + row * width + x] = high;
            before = v;
        }
    }
    planes[2 * n..].copy_from_slice(flags);
    miniz_oxide::deflate::compress_to_vec(&planes, 6)
}

/// A heights file in the plain `MHT1` layout (header, `u16` heights, a flag
/// byte a sample), whichever of the two it is.
pub fn unpack(bytes: &[u8]) -> Result<std::borrow::Cow<'_, [u8]>, String> {
    if bytes.get(..4) != Some(b"MHT2") {
        return Ok(bytes.into());
    }
    let header = bytes.get(..32).ok_or("heights file is cut short")?;
    let side = |at: usize| u32::from_le_bytes(std::array::from_fn(|k| header[at + k])) as usize;
    let width = side(4);
    let n = width
        .checked_mul(side(8))
        .ok_or("heights file has no grid")?;
    let size = n.checked_mul(3).ok_or("heights file has no grid")?;
    let planes = miniz_oxide::inflate::decompress_to_vec_with_limit(&bytes[32..], size)
        .map_err(|e| format!("heights file does not decode: {e}"))?;
    if planes.len() != size {
        return Err("heights file is cut short".into());
    }
    let mut out = Vec::with_capacity(32 + size);
    out.extend_from_slice(b"MHT1");
    out.extend_from_slice(&header[4..]);
    let (low, rest) = planes.split_at(n);
    let (high, flags) = rest.split_at(n);
    let mut before = 0u16;
    for i in 0..n {
        if i % width == 0 {
            before = 0;
        }
        let z = u16::from_le_bytes([low[i], high[i]]);
        before = before.wrapping_add((z >> 1) ^ (z & 1).wrapping_neg());
        out.extend_from_slice(&before.to_le_bytes());
    }
    out.extend_from_slice(flags);
    Ok(out.into())
}

/// Cells along a patch's side. Every patch, whatever its size, is one grid of
/// this many cells, so a patch twice as large is half as dense.
pub const CELLS: u32 = 32;

/// A terrain's heights: `width` by `depth` samples `spacing` meters apart
/// from world `origin` (`[x, z]`), row by row with X fastest, and which cells
/// are open (tunnel mouths).
#[derive(Clone, Debug, PartialEq)]
pub struct Heights {
    pub width: u32,
    pub depth: u32,
    pub origin: [f32; 2],
    pub spacing: f32,
    pub heights: Vec<f32>,
    /// One per cell, `(width - 1) * (depth - 1)`, row by row.
    pub open: Vec<bool>,
}

impl Heights {
    /// Parses an `MHT2` or `MHT1` file (see Mapper's MCP reference). Files written
    /// before holes were marked read as having none.
    pub fn read(bytes: &[u8]) -> Result<Self, String> {
        let bytes = unpack(bytes)?;
        let bytes = &*bytes;
        let u32_at = |at: usize| {
            bytes
                .get(at..at + 4)
                .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        };
        let f32_at = |at: usize| u32_at(at).map(f32::from_bits);
        if bytes.get(..4) != Some(b"MHT1") {
            return Err("not a Mapper heights file (MHT1)".into());
        }
        let (Some(width), Some(depth)) = (u32_at(4), u32_at(8)) else {
            return Err("heights file is cut short".into());
        };
        let [Some(x), Some(z), Some(spacing), Some(low), Some(high)] =
            [12, 16, 20, 24, 28].map(f32_at)
        else {
            return Err("heights file is cut short".into());
        };
        if width < 2 || depth < 2 || spacing.is_nan() || spacing <= 0. {
            return Err("heights file has no grid".into());
        }
        let count = width as usize * depth as usize;
        let samples = bytes
            .get(32..32 + count * 2)
            .ok_or("heights file is cut short")?;
        let heights = samples
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| low + f32::from(u16::from_le_bytes([b[0], b[1]])) / 65535. * (high - low))
            .collect();
        let flags = bytes.get(32 + count * 2..32 + count * 3);
        let mut open = vec![false; (width as usize - 1) * (depth as usize - 1)];
        if let Some(flags) = flags {
            for k in 0..depth as usize - 1 {
                for i in 0..width as usize - 1 {
                    open[k * (width as usize - 1) + i] = flags[k * width as usize + i] & 1 == 1;
                }
            }
        }
        Ok(Self {
            width,
            depth,
            origin: [x, z],
            spacing,
            heights,
            open,
        })
    }
    /// The size of the terrain in meters, along X and Z.
    pub fn extent(&self) -> [f32; 2] {
        [
            (self.width - 1) as f32 * self.spacing,
            (self.depth - 1) as f32 * self.spacing,
        ]
    }
    /// The height at a world plan point, between the samples as the shader
    /// reads them (bilinear), clamped to the edge.
    pub fn height(&self, p: [f32; 2]) -> f32 {
        let (w, d) = (self.width as usize, self.depth as usize);
        let x = ((p[0] - self.origin[0]) / self.spacing).clamp(0., (w - 1) as f32);
        let z = ((p[1] - self.origin[1]) / self.spacing).clamp(0., (d - 1) as f32);
        let (i, k) = ((x as usize).min(w - 2), (z as usize).min(d - 2));
        let (fx, fz) = (x - i as f32, z - k as f32);
        let h = |i: usize, k: usize| self.heights[k * w + i];
        (h(i, k) * (1. - fx) + h(i + 1, k) * fx) * (1. - fz)
            + (h(i, k + 1) * (1. - fx) + h(i + 1, k + 1) * fx) * fz
    }
    /// Meters a level-0 patch covers: [`CELLS`] samples.
    pub fn leaf(&self) -> f32 {
        CELLS as f32 * self.spacing
    }
    /// How many levels the quadtree has: the top one covers the terrain
    /// with one patch.
    pub fn levels(&self) -> u8 {
        let e = self.extent();
        let mut level = 0;
        while self.leaf() * f32::from(1_u16 << level) < e[0].max(e[1]) && level < 15 {
            level += 1;
        }
        level + 1
    }
}

/// The lowest and highest ground under every patch, level by level.
pub struct Pyramid {
    /// Per level, patches across, and their `(low, high)` row by row.
    levels: Vec<(u32, Vec<(f32, f32)>)>,
}

impl Pyramid {
    pub fn new(h: &Heights) -> Self {
        let count = h.levels();
        let across = |level: u8| {
            let size = h.leaf() * f32::from(1_u16 << level);
            let e = h.extent();
            (
                ((e[0] / size).ceil() as u32).max(1),
                ((e[1] / size).ceil() as u32).max(1),
            )
        };
        let (nx, nz) = across(0);
        let mut first = vec![(f32::MAX, f32::MIN); (nx * nz) as usize];
        // A grid of twenty million samples takes most of a second on one core.
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let rows = (nz as usize).div_ceil(threads).max(1);
        std::thread::scope(|scope| {
            for (part, patches) in first.chunks_mut(rows * nx as usize).enumerate() {
                scope.spawn(move || {
                    for (n, at) in patches.iter_mut().enumerate() {
                        let px = n as u32 % nx;
                        let pz = (part * rows) as u32 + n as u32 / nx;
                        // A sample on a patch's edge belongs to both patches.
                        let (i0, i1) = (px * CELLS, ((px + 1) * CELLS + 1).min(h.width));
                        for k in pz * CELLS..((pz + 1) * CELLS + 1).min(h.depth) {
                            if i0 >= i1 {
                                break;
                            }
                            let row = (k * h.width) as usize;
                            for &v in &h.heights[row + i0 as usize..row + i1 as usize] {
                                *at = (at.0.min(v), at.1.max(v));
                            }
                        }
                    }
                });
            }
        });
        let mut levels = vec![(nx, first)];
        for level in 1..count {
            let (cx, cz) = across(level);
            let (fx, below) = levels.last().expect("level 0");
            let fz = below.len() as u32 / fx;
            let mut out = vec![(f32::MAX, f32::MIN); (cx * cz) as usize];
            for z in 0..fz {
                for x in 0..*fx {
                    let (l, hi) = below[(z * fx + x) as usize];
                    let at = &mut out[((z / 2) * cx + x / 2) as usize];
                    *at = (at.0.min(l), at.1.max(hi));
                }
            }
            levels.push((cx, out));
        }
        Self { levels }
    }
    /// The lowest and highest ground under a patch, if it covers any.
    pub fn bounds(&self, level: u8, x: u32, z: u32) -> Option<(f32, f32)> {
        let (across, cells) = self.levels.get(level as usize)?;
        (x < *across)
            .then(|| cells.get((z * across + x) as usize))
            .flatten()
            .copied()
            .filter(|(l, h)| l <= h)
    }
}

/// A patch to draw: its level, its corner (world `[x, z]`) and side in
/// meters, and which quarter of it (`0` to `3`: -x-z, +x-z, -x+z, +x+z), if
/// only one is drawn at this level because a finer patch covers the rest,
/// and the lowest and highest ground under what is drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Patch {
    pub level: u8,
    pub corner: [f32; 2],
    pub size: f32,
    pub quarter: Option<u8>,
    pub bounds: (f32, f32),
}

/// How far each level reaches from the camera, and where its vertices morph.
#[derive(Clone, Debug, PartialEq)]
pub struct Ranges {
    /// Meters from the camera each level is drawn to.
    pub reach: Vec<f32>,
    /// The share of its reach where a level starts morphing. A finer patch
    /// can lie as far as half the reach plus its own diagonal; a coarse
    /// vertex beside it must not have started morphing, or they part.
    pub start: f32,
}

impl Ranges {
    /// Level 0 reaches `detail` times its patch's size, and each level twice
    /// as far as the one before.
    pub fn new(h: &Heights, detail: f32) -> Self {
        let detail = detail.max(2.);
        let first = h.leaf() * detail;
        Self {
            reach: (0..h.levels())
                .map(|l| first * f32::from(1_u16 << l))
                .collect(),
            start: (0.5 + 0.8 / detail).min(0.9),
        }
    }
    /// Where a level's vertices start and finish morphing to the next
    /// coarser grid.
    pub fn morph(&self, level: u8) -> (f32, f32) {
        let end = self.reach[level as usize];
        (end * self.start, end * 0.99)
    }
}

/// The patches to draw for a camera at `eye` (world `[x, y, z]`).
pub fn select(h: &Heights, pyramid: &Pyramid, ranges: &Ranges, eye: [f32; 3]) -> Vec<Patch> {
    let mut out = Vec::new();
    let top = h.levels() - 1;
    let size = h.leaf() * f32::from(1_u16 << top);
    let e = h.extent();
    for z in 0..((e[1] / size).ceil() as u32).max(1) {
        for x in 0..((e[0] / size).ceil() as u32).max(1) {
            if !visit(h, pyramid, ranges, eye, top, x, z, &mut out)
                && let Some(bounds) = pyramid.bounds(top, x, z)
            {
                // Beyond every level's reach: still draw it, coarsest.
                out.push(patch(h, top, x, z, None, bounds));
            }
        }
    }
    out
}

fn patch(h: &Heights, level: u8, x: u32, z: u32, quarter: Option<u8>, bounds: (f32, f32)) -> Patch {
    let size = h.leaf() * f32::from(1_u16 << level);
    Patch {
        level,
        corner: [h.origin[0] + x as f32 * size, h.origin[1] + z as f32 * size],
        size,
        quarter,
        bounds,
    }
}

/// Whether a box comes within `reach` of a point.
fn near(lo: [f32; 3], hi: [f32; 3], eye: [f32; 3], reach: f32) -> bool {
    let d: f32 = (0..3)
        .map(|k| (lo[k] - eye[k]).max(0.).max(eye[k] - hi[k]))
        .map(|v| v * v)
        .sum();
    d <= reach * reach
}

/// Strugar's selection: a patch is drawn at its level where the next finer
/// level does not reach it, else its quarters go down a level; a quarter the
/// finer level cannot take (it is out of that level's reach) is drawn at this
/// level. Returns false when the patch is beyond this level's reach.
#[allow(clippy::too_many_arguments)]
fn visit(
    h: &Heights,
    pyramid: &Pyramid,
    ranges: &Ranges,
    eye: [f32; 3],
    level: u8,
    x: u32,
    z: u32,
    out: &mut Vec<Patch>,
) -> bool {
    let Some((low, high)) = pyramid.bounds(level, x, z) else {
        return true;
    };
    let p = patch(h, level, x, z, None, (low, high));
    let lo = [p.corner[0], low, p.corner[1]];
    let hi = [p.corner[0] + p.size, high, p.corner[1] + p.size];
    if !near(lo, hi, eye, ranges.reach[level as usize]) {
        return false;
    }
    if level == 0 || !near(lo, hi, eye, ranges.reach[level as usize - 1]) {
        out.push(p);
        return true;
    }
    for q in 0..4_u8 {
        let (cx, cz) = (x * 2 + u32::from(q & 1), z * 2 + u32::from(q >> 1));
        if !visit(h, pyramid, ranges, eye, level - 1, cx, cz, out) {
            let bounds = pyramid.bounds(level - 1, cx, cz).unwrap_or((low, high));
            out.push(patch(h, level, x, z, Some(q), bounds));
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(width: u32, depth: u32, spacing: f32, height: impl Fn(u32, u32) -> f32) -> Vec<u8> {
        let values: Vec<f32> = (0..depth)
            .flat_map(|k| (0..width).map(move |i| (i, k)))
            .map(|(i, k)| height(i, k))
            .collect();
        let (low, high) = values
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
        let mut out = b"MHT1".to_vec();
        out.extend(width.to_le_bytes());
        out.extend(depth.to_le_bytes());
        for v in [-100_f32, -50., spacing, low, high] {
            out.extend(v.to_le_bytes());
        }
        for v in &values {
            let q = ((v - low) / (high - low).max(1e-6) * 65535.).round() as u16;
            out.extend(q.to_le_bytes());
        }
        for k in 0..depth {
            for i in 0..width {
                out.push(u8::from(i == 3 && k == 4));
            }
        }
        out
    }

    #[test]
    fn a_heights_file_reads_back() {
        let bytes = file(65, 33, 2., |i, k| i as f32 * 0.5 - k as f32);
        let h = Heights::read(&bytes).unwrap();
        assert_eq!((h.width, h.depth, h.origin), (65, 33, [-100., -50.]));
        assert!((h.height([-100. + 2. * 10., -50. + 2. * 3.]) - (5. - 3.)).abs() < 0.01);
        assert!(h.open[4 * 64 + 3] && !h.open[0]);
        assert!(Heights::read(b"nope").is_err());
        assert!(Heights::read(&bytes[..40]).is_err());
    }

    #[test]
    fn packed_heights_read_as_the_plain_ones() {
        let plain = file(65, 33, 2., |i, k| (i as f32 * 0.7).sin() * 40. - k as f32);
        let n = 65 * 33;
        let samples: Vec<u16> = plain[32..32 + n * 2]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| u16::from_le_bytes(*b))
            .collect();
        let mut packed = plain[..32].to_vec();
        packed[..4].copy_from_slice(b"MHT2");
        packed.extend(pack(65, &samples, &plain[32 + n * 2..]));
        assert_eq!(&*unpack(&packed).unwrap(), &plain[..]);
        assert!(Heights::read(&packed[..40]).is_err());
    }

    #[test]
    fn patches_tile_the_terrain_and_grow_with_distance() {
        let h = Heights::read(&file(257, 257, 1., |i, k| ((i + k) as f32 * 0.1).sin())).unwrap();
        let pyramid = Pyramid::new(&h);
        let ranges = Ranges::new(&h, 2.);
        let eye = [-100. + 20., 5., -50. + 30.];
        let patches = select(&h, &pyramid, &ranges, eye);
        // Every patch's area together covers the terrain once.
        let area: f32 = patches
            .iter()
            .map(|p| {
                let s = if p.quarter.is_some() {
                    p.size / 2.
                } else {
                    p.size
                };
                let lo = [p.corner[0].max(-100.), p.corner[1].max(-50.)];
                let hi = [
                    (p.corner[0] + s).min(-100. + 256.),
                    (p.corner[1] + s).min(-50. + 256.),
                ];
                if let Some(q) = p.quarter {
                    let c = [
                        p.corner[0] + f32::from(q & 1) * s,
                        p.corner[1] + f32::from(q >> 1) * s,
                    ];
                    let lo = [c[0].max(-100.), c[1].max(-50.)];
                    let hi = [(c[0] + s).min(156.), (c[1] + s).min(206.)];
                    return (hi[0] - lo[0]).max(0.) * (hi[1] - lo[1]).max(0.);
                }
                (hi[0] - lo[0]).max(0.) * (hi[1] - lo[1]).max(0.)
            })
            .sum();
        assert!((area - 256. * 256.).abs() < 1., "{area}");
        // The finest patches are by the camera, the coarsest far from it.
        let nearest = patches
            .iter()
            .min_by(|a, b| {
                let d = |p: &Patch| {
                    (p.corner[0] + p.size / 2. - eye[0]).hypot(p.corner[1] + p.size / 2. - eye[2])
                };
                d(a).total_cmp(&d(b))
            })
            .unwrap();
        assert_eq!(nearest.level, 0);
        assert!(patches.iter().any(|p| p.level >= 2));
        // Morphing finishes inside each level's reach.
        let (start, end) = ranges.morph(1);
        assert!(start < end && end < ranges.reach[1]);
    }
}
