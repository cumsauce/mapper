//! Road surfaces as textures. A material named `road:{json}` is a base
//! material with paint, wheel ruts and grain baked into it, covering the
//! road's width across and `length` meters along.
use super::draw::V2;
use crate::material::{Baked, PREFIX};
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::Path,
    sync::{Arc, Mutex, OnceLock},
};

pub const NAME: &str = "road:";
/// Texels a side: finer where there is paint to keep sharp.
const PAINTED: usize = 1024;
const BARE: usize = 512;
/// Meters a repeating weathered surface covers.
pub const REPEAT: f32 = 8.;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    /// `#RRGGBB` or `mat:NAME`.
    pub base: String,
    /// Meters across, centered on the road's axis.
    pub width: f32,
    /// Meters along.
    pub length: f32,
    pub wear: f32,
    pub grain: f32,
    /// Age: stains, grime, cracks and repairs, 0 to 1.
    #[serde(default)]
    pub weather: f32,
    /// An upright face, streaked by rain.
    #[serde(default)]
    pub upright: bool,
    /// Middles of the traffic lanes, which collect tyre marks and oil.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<f32>,
    /// Offsets of wheel tracks, and how deep they look.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ruts: Vec<f32>,
    #[serde(default)]
    pub rut: f32,
    /// Color and polygon of `[offset, along]` meters, to the centimeter.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paint: Vec<(String, Vec<V2>)>,
}

impl Sheet {
    /// A weathered surface that repeats both ways.
    pub fn repeating(base: &str, weather: f32, grain: f32, upright: bool) -> Self {
        Sheet {
            base: base.to_owned(),
            width: REPEAT,
            length: REPEAT,
            wear: 0.,
            grain,
            weather,
            upright,
            lanes: Vec::new(),
            ruts: Vec::new(),
            rut: 0.,
            paint: Vec::new(),
        }
    }

    pub fn material(&self) -> String {
        format!("{NAME}{}", serde_json::to_string(self).unwrap_or_default())
    }

    /// Whether the base can be baked into; image files cannot.
    pub fn accepts(base: &str) -> bool {
        base.starts_with('#') || base.starts_with(PREFIX)
    }
}

fn color(hex: &str) -> [f32; 3] {
    let v = hex
        .get(1..7)
        .and_then(|h| u32::from_str_radix(h, 16).ok())
        .unwrap_or(0x808080);
    [(v >> 16) as u8, (v >> 8) as u8, v as u8].map(f32::from)
}

/// Smooth noise in 0..1 that repeats every `wide` cells across and `period`
/// down.
fn noise(x: f32, y: f32, wide: i64, period: i64) -> f32 {
    let hash = |i: i64, j: i64| {
        let mut h = (i.rem_euclid(wide.max(1)) as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
            ^ (j.rem_euclid(period.max(1)) as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
        h ^= h >> 29;
        h = h.wrapping_mul(0xBF58_476D_1CE4_E5B9);
        (h >> 40) as f32 / (1_u64 << 24) as f32
    };
    let (i, j) = (x.floor() as i64, y.floor() as i64);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (smooth(x - x.floor()), smooth(y - y.floor()));
    let near = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * u;
    let far = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * u;
    near + (far - near) * v
}

fn inside(ring: &[V2], p: V2) -> bool {
    let mut odd = false;
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        if (a[1] > p[1]) != (b[1] > p[1])
            && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0])
        {
            odd = !odd;
        }
    }
    odd
}

fn render(sheet: &Sheet, root: &Path) -> Result<Baked, String> {
    let under = sheet
        .base
        .strip_prefix(PREFIX)
        .map(|name| crate::material::load(root, name))
        .transpose()?;
    let flat = color(&sheet.base);
    let (width, length) = (sheet.width.max(0.1), sheet.length.max(0.1));
    let side = if sheet.paint.is_empty() && sheet.lanes.is_empty() {
        BARE
    } else {
        PAINTED
    };
    let across = |x: usize| (x as f32 + 0.5) / side as f32 * width - width / 2.;
    let along = |y: usize| (y as f32 + 0.5) / side as f32 * length;
    let mut base = vec![0_u8; side * side * 4];
    let mut metal_rough = vec![0_u8; side * side * 4];
    let mut normal = vec![0_u8; side * side * 4];
    // Noise by cell size, in whole cells so a repeating sheet joins itself.
    let value = |size: [f32; 2], x: usize, y: usize, seed: f32| {
        let cells = [(width / size[0]).round(), (length / size[1]).round()].map(|c| c.max(1.));
        noise(
            x as f32 / side as f32 * cells[0] + seed,
            y as f32 / side as f32 * cells[1],
            cells[0] as i64,
            cells[1] as i64,
        )
    };
    let age = sheet.weather;
    for y in 0..side {
        let v = y as f32 / side as f32;
        for x in 0..side {
            let px = across(x);
            let py = along(y);
            let i = (y * side + x) * 4;
            let (mut rgb, mut rough, mut up) = (flat, 217, [128, 128, 255]);
            if let Some(under) = &under {
                let n = under.size as usize;
                let at = |t: f32| (t.rem_euclid(1.) * n as f32) as usize % n;
                let j = (at(py / under.tile) * n + at(px / under.tile)) * 4;
                rgb = std::array::from_fn(|k| f32::from(under.base[j + k]));
                rough = under.metal_rough[j + 1];
                up = std::array::from_fn(|k| under.normal[j + k]);
            }
            let speck = value([0.1, 0.1], x, y, 0.);
            let patch = value([0.9, 0.9], x, y, 17.);
            let shade = 1. + sheet.grain * ((speck - 0.5) * 0.45 + (patch - 0.5) * 0.35);
            rgb = rgb.map(|c| c * shade);
            if age > 0. {
                // Broad blotches, and fine grit that fades the color.
                let blotch = value([2.6, 2.6], x, y, 31.) * 0.7 + value([0.5, 0.5], x, y, 5.) * 0.3;
                let dirt = ((blotch - 0.45) * 2.5).clamp(0., 1.) * age;
                rgb = rgb.map(|c| c * (1. - 0.22 * dirt) * (1. + age * (speck - 0.5) * 0.18));
                if sheet.upright {
                    // Rain streaks run down.
                    let streak = value([0.22, 3.], x, y, 71.) * value([1.3, 6.], x, y, 3.);
                    let wet = ((streak - 0.28) * 3.).clamp(0., 1.) * age;
                    rgb = rgb.map(|c| c * (1. - 0.3 * wet));
                } else {
                    // Cracks follow the middle level of a noise field, in
                    // places; loose surfaces do not crack.
                    let field = value([1.1, 1.1], x, y, 53.) + 0.18 * value([0.2, 0.2], x, y, 9.);
                    let where_ = value([3., 3.], x, y, 89.);
                    let thin = (field - 0.59).abs() < 0.0045;
                    if thin && where_ > 0.95 - 0.4 * age && sheet.grain < 0.5 {
                        rgb = rgb.map(|c| c * 0.7);
                    }
                }
                for &middle in &sheet.lanes {
                    let off = px - middle;
                    // Tyres polish and darken; engines drip down the middle.
                    let tyre = (1. - ((off.abs() - 0.8) / 0.4).powi(2)).max(0.);
                    let drip = (1. - (off / 0.35).powi(2)).max(0.)
                        * ((value([0.4, 2.5], x, y, 41.) - 0.35) * 2.).clamp(0., 1.);
                    rgb = rgb.map(|c| c * (1. - age * (0.14 * tyre + 0.35 * drip)));
                }
                if !sheet.lanes.is_empty() {
                    // Dust gathers in the gutters.
                    let near = ((px.abs() - (width / 2. - 0.7)) / 0.7).clamp(0., 1.);
                    let dust = near * age * (0.4 + 0.6 * patch);
                    let to = [128., 112., 90.];
                    rgb = std::array::from_fn(|k| rgb[k] + (to[k] - rgb[k]) * dust * 0.5);
                    // Newer asphalt where it has been repaired.
                    let cell = [
                        (px / 1.6).floor(),
                        (v * (length / 3.).round().max(1.)).floor(),
                    ];
                    let lot = noise(cell[0] + 101., cell[1] + 7., 4096, 4096);
                    if lot > 1. - 0.07 * age {
                        rgb = rgb.map(|c| c * 0.78);
                    }
                }
            }
            for &rut in &sheet.ruts {
                let from = (px - rut).abs() / (0.3 + 0.12 * patch);
                if from < 1. {
                    let deep = sheet.rut * 0.35 * (1. - from * from);
                    rgb = rgb.map(|c| c * (1. - deep));
                }
            }
            base[i..i + 4].copy_from_slice(&[
                rgb[0].clamp(0., 255.) as u8,
                rgb[1].clamp(0., 255.) as u8,
                rgb[2].clamp(0., 255.) as u8,
                255,
            ]);
            metal_rough[i..i + 4].copy_from_slice(&[255, rough, 0, 255]);
            normal[i..i + 4].copy_from_slice(&[up[0], up[1], up[2], 255]);
        }
    }
    for (hex, ring) in &sheet.paint {
        let paint = color(hex);
        let column = |m: f32| ((m + width / 2.) / width * side as f32) as isize;
        let row = |m: f32| (m / length * side as f32) as isize;
        let bound = |v: isize| v.clamp(0, side as isize - 1) as usize;
        let (mut low, mut high) = ([f32::INFINITY; 2], [f32::NEG_INFINITY; 2]);
        for p in ring {
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        }
        for y in bound(row(low[1]))..=bound(row(high[1])) {
            for x in bound(column(low[0]))..=bound(column(high[0])) {
                let step = [width / side as f32 / 4., length / side as f32 / 4.];
                let covered = [[-1., -1.], [1., -1.], [-1., 1.], [1., 1.]]
                    .iter()
                    .filter(|o| {
                        inside(
                            ring,
                            [across(x) + o[0] * step[0], along(y) + o[1] * step[1]],
                        )
                    })
                    .count();
                if covered == 0 {
                    continue;
                }
                let chipped = value([0.1, 0.1], x, y, 13.);
                let faded = value([0.9, 0.9], x, y, 23.);
                let alpha = covered as f32 / 4.
                    * (1.
                        - sheet.wear.max(sheet.weather * 0.7)
                            * (0.9 * faded + 0.9 * chipped - 0.3))
                        .clamp(0., 1.);
                let i = (y * side + x) * 4;
                for k in 0..3 {
                    base[i + k] = (f32::from(base[i + k]) * (1. - alpha) + paint[k] * alpha) as u8;
                }
                if alpha > 0.5 {
                    metal_rough[i + 1] = 150;
                }
            }
        }
    }
    Ok(Baked {
        size: side as u32,
        tile: 1.,
        base,
        metal_rough,
        normal,
        emissive: None,
        translucent: false,
    })
}

type Cache = HashMap<String, Arc<Baked>>;

/// Bakes a `road:` material, given without its prefix.
pub fn load(root: &Path, json: &str) -> Result<Arc<Baked>, String> {
    let sheet: Sheet = serde_json::from_str(json).map_err(|e| format!("road surface: {e}"))?;
    // A library material can change under the same name.
    let stamp = if sheet.base.starts_with(PREFIX) {
        crate::material::stamp(root)
    } else {
        0
    };
    let key = format!("{stamp} {} {json}", root.display());
    static CACHE: OnceLock<Mutex<Cache>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    if let Some(baked) = cache.lock().ok().and_then(|c| c.get(&key).cloned()) {
        return Ok(baked);
    }
    let baked = Arc::new(render(&sheet, root)?);
    if let Ok(mut cache) = cache.lock() {
        if cache.len() >= 64 {
            cache.clear();
        }
        cache.insert(key, baked.clone());
    }
    Ok(baked)
}
