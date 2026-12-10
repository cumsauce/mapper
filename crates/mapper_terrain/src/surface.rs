//! A road (or any worn surface) as data: tiling materials, layers laid over
//! them and weathering, all in surface coordinates `[x across, s along]` in
//! meters. [`Recipe::shade`] and `layered.wesl` compute the same thing, for
//! pictures without a GPU and for games; change them together.
use serde::{Deserialize, Serialize};

/// Most materials, wear tracks and layers one surface can use.
pub const SLOTS: usize = 4;
pub const TRACKS: usize = 36;
pub const MARKS: usize = 128;
pub const PATHS: usize = 32;

pub const RECT: u32 = 0;
pub const ELLIPSE: u32 = 1;
pub const TRIANGLE: u32 = 2;

/// One layer. Later ones lie over earlier ones.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub kind: u32,
    /// `[x0, x1, s0, s1]`, or a triangle's first two points `[x, s, x, s]`.
    pub rect: [f32; 4],
    /// `[period along, length on, period across, width on]`, zero for no
    /// repeat; or a triangle's third point in the first two.
    pub repeat: [f32; 4],
    /// sRGB color and how much of it covers.
    pub color: [f32; 4],
    /// Meters raised, or sunk if negative.
    pub height: f32,
    /// Roughness to take, or negative to keep what is under.
    pub roughness: f32,
    pub metallic: f32,
    /// Material slot to lay here, or negative for none.
    pub slot: i32,
    /// Meters the across pattern shifts per meter along, for hatching.
    pub slant: f32,
    /// Whether weathering wears it away, as paint does.
    pub wears: bool,
}

impl Default for Mark {
    fn default() -> Self {
        Mark {
            kind: RECT,
            rect: [0.; 4],
            repeat: [0.; 4],
            color: [0.; 4],
            height: 0.,
            roughness: -1.,
            metallic: 0.,
            slot: -1,
            slant: 0.,
            wears: false,
        }
    }
}

/// A band of wear running along the surface, such as a tyre track, a drip
/// line or a polished footpath. Its strength falls off as `1 - (d / half)^2`
/// across it; `grime`, `polish` and `sink` grow with the recipe's age.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Track {
    /// Meters across from the middle.
    pub at: f32,
    /// Half its width, in meters.
    pub half: f32,
    /// How much darker it gets, at full age.
    pub grime: f32,
    /// How much smoother (less rough) it gets, at full age.
    pub polish: f32,
    /// Meters it sinks, at full age.
    pub sink: f32,
    /// Depth of a rut worn along it, 0 to 1 (whatever the age).
    pub rut: f32,
    /// How much it wears away paint crossing it, 0 to 1.
    pub scuff: f32,
    /// How much it breaks up into blotches along its length, 0 to 1.
    pub mottle: f32,
}

impl Track {
    /// The wear one vehicle lane leaves with its middle at `at`: two tyre
    /// tracks and an oil drip between them.
    pub fn lane(at: f32, rut: f32) -> [Track; 3] {
        let tyre = |at| Track {
            at,
            half: 0.4,
            grime: 0.14,
            polish: 0.16,
            sink: 0.012,
            rut,
            scuff: 1.,
            mottle: 0.,
        };
        let drip = Track {
            at,
            half: 0.35,
            grime: 0.35,
            polish: 0.4,
            mottle: 1.,
            ..Track::default()
        };
        [tyre(at - 0.8), tyre(at + 0.8), drip]
    }

    /// 1 on its middle, falling to 0 at `half` and below beyond.
    fn profile(&self, x: f32) -> f32 {
        1. - ((x - self.at) / self.half).powi(2)
    }

    /// 1 at the bottom of its rut, 0 beyond it.
    fn rutted(&self, x: f32, patch: f32) -> f32 {
        rutted((x - self.at).abs(), self.half, patch)
    }
}

/// 1 at the bottom of a rut `half` wide at `d` meters from its middle, 0
/// beyond it.
fn rutted(d: f32, half: f32, patch: f32) -> f32 {
    let r = (d / (half * (0.75 + 0.3 * patch))).min(1.);
    1. - r * r
}

/// Wear over an area: a capsule from `a` to `b` (a disc when they meet), in
/// surface coordinates `[x across, s along]`, such as a worn turning, a
/// doorstep or a patch where people stand. Its strength falls off as
/// `1 - (d / half)^2` with `d` the distance to the segment; the other fields
/// mean what they mean on a [`Track`], except that `grime`, `polish` and
/// `sink` apply in full whatever the recipe's age: whoever lays a path
/// scales them by how worn it should look.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct WearPath {
    pub a: [f32; 2],
    pub b: [f32; 2],
    /// Its radius, in meters.
    pub half: f32,
    pub grime: f32,
    pub polish: f32,
    pub sink: f32,
    pub rut: f32,
    pub scuff: f32,
    pub mottle: f32,
}

impl WearPath {
    /// Meters from `p` to the segment.
    fn distance(&self, p: [f32; 2]) -> f32 {
        let d = [self.b[0] - self.a[0], self.b[1] - self.a[1]];
        let q = [p[0] - self.a[0], p[1] - self.a[1]];
        let long = d[0] * d[0] + d[1] * d[1];
        let t = if long > 0. {
            clamp01((q[0] * d[0] + q[1] * d[1]) / long)
        } else {
            0.
        };
        (q[0] - d[0] * t).hypot(q[1] - d[1] * t)
    }

    fn profile(&self, d: f32) -> f32 {
        1. - (d / self.half).powi(2)
    }
}

/// Everything about a surface but the pixels of its materials.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
#[serde(default, from = "Stored")]
pub struct Recipe {
    /// Full width of a strip with edges that crumble and gather dust, or
    /// zero for a surface without edges.
    pub width: f32,
    /// Bands of wear along it.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub tracks: Vec<Track>,
    /// Patches of wear over an area. Where they overlap they wear as one:
    /// the most of each field, not the sum.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<WearPath>,
    /// Age: wear along the tracks, cracks, repairs, dust and grime, 0 to 1.
    pub age: f32,
    /// Mottling, 0 to 1. Loose surfaces (over 0.5) do not crack.
    pub grain: f32,
    /// Fading of paint, 0 to 1.
    pub wear: f32,
    /// A standing face, streaked by rain.
    pub upright: bool,
    /// Sets surfaces' noise apart.
    pub seed: u32,
    /// Distances across, from the middle, over which the surface breaks up
    /// into scattered grains. Zero for a whole surface.
    #[serde(default, skip_serializing_if = "is_whole")]
    pub feather: [f32; 2],
    pub marks: Vec<Mark>,
}

/// A recipe as stored, which may still name the lane middles and rut depth
/// older maps gave instead of tracks.
#[derive(Deserialize, Default)]
#[serde(default)]
struct Stored {
    width: f32,
    tracks: Vec<Track>,
    paths: Vec<WearPath>,
    lanes: Vec<f32>,
    rut: f32,
    age: f32,
    grain: f32,
    wear: f32,
    upright: bool,
    seed: u32,
    feather: [f32; 2],
    marks: Vec<Mark>,
}

impl From<Stored> for Recipe {
    fn from(s: Stored) -> Self {
        let mut tracks = s.tracks;
        for &at in s.lanes.iter().take(12) {
            tracks.extend(Track::lane(at, s.rut));
        }
        Recipe {
            width: s.width,
            tracks,
            paths: s.paths,
            age: s.age,
            grain: s.grain,
            wear: s.wear,
            upright: s.upright,
            seed: s.seed,
            feather: s.feather,
            marks: s.marks,
        }
    }
}

/// A point of a material, in linear color.
#[derive(Debug, Clone, Copy)]
pub struct Point {
    pub color: [f32; 3],
    pub roughness: f32,
    pub metallic: f32,
    /// Tangent space, +Y towards the top of the texture (against s).
    pub normal: [f32; 3],
    /// How much of the surface is there, for a feathered edge.
    pub alpha: f32,
}

fn hash(x: i32, y: i32, seed: u32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x8da6_b343)
        ^ (y as u32).wrapping_mul(0xd816_3841)
        ^ seed.wrapping_mul(0xcb1a_b31f);
    h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
    h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
    ((h ^ (h >> 15)) >> 8) as f32 / 16_777_216.
}

/// Texels a side of the noise lattice, which the shader reads as a texture.
pub const LATTICE: u32 = 256;

fn lattice(x: i32, y: i32) -> u8 {
    (hash(x & 255, y & 255, 0) * 256.) as u8
}

/// The lattice as RGBA8 pixels.
pub fn noise_pixels() -> Vec<u8> {
    (0..LATTICE as i32)
        .flat_map(|y| (0..LATTICE as i32).flat_map(move |x| [lattice(x, y); 4]))
        .collect()
}

/// Smooth noise in 0..1 over cells of the given size. Each seed reads its own
/// part of the lattice.
pub fn noise(p: [f32; 2], size: [f32; 2], seed: u32) -> f32 {
    let q = [p[0] / size[0], p[1] / size[1]];
    let from = seed.wrapping_mul(0x9e37_79b1);
    let i = (q[0].floor() as i32).wrapping_add((from >> 24) as i32);
    let j = (q[1].floor() as i32).wrapping_add(((from >> 16) & 255) as i32);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (smooth(q[0] - q[0].floor()), smooth(q[1] - q[1].floor()));
    let value = |x: i32, y: i32| lattice(x, y) as f32 / 255.;
    let near = value(i, j) + (value(i + 1, j) - value(i, j)) * u;
    let far = value(i, j + 1) + (value(i + 1, j + 1) - value(i, j + 1)) * u;
    near + (far - near) * v
}

fn is_whole(feather: &[f32; 2]) -> bool {
    feather[1] <= 0.
}

fn clamp01(v: f32) -> f32 {
    v.clamp(0., 1.)
}

fn linear(v: f32) -> f32 {
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

/// How far inside the run `[0, on)` of a repeat `t` is, or the whole run.
fn run(t: f32, period: f32, on: f32) -> (f32, f32) {
    if period <= 0. {
        return (f32::MAX, t);
    }
    let local = t - (t / period).floor() * period;
    let inside = if local < on {
        local.min(on - local)
    } else {
        -(local - on).min(period - local)
    };
    (inside, local)
}

impl Mark {
    /// Share of a pixel `aa` meters wide at `p` that the layer covers.
    pub fn cover(&self, p: [f32; 2], aa: f32) -> f32 {
        let [x, s] = p;
        let inside = if self.kind == TRIANGLE {
            let [a, b, c] = [
                [self.rect[0], self.rect[1]],
                [self.rect[2], self.rect[3]],
                [self.repeat[0], self.repeat[1]],
            ];
            let turn = ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).signum();
            let edge = |a: [f32; 2], b: [f32; 2]| {
                let d = [b[0] - a[0], b[1] - a[1]];
                turn * (d[0] * (s - a[1]) - d[1] * (x - a[0])) / d[0].hypot(d[1]).max(1e-6)
            };
            edge(a, b).min(edge(b, c)).min(edge(c, a))
        } else {
            let [x0, x1, s0, s1] = self.rect;
            let bounds = (x - x0).min(x1 - x).min(s - s0).min(s1 - s);
            if bounds < -aa {
                return 0.;
            }
            let [ps, on_s, px, on_x] = self.repeat;
            let (along, ls) = run(s - if ps > 0. { 0. } else { s0 }, ps, on_s);
            let across_from = if px > 0. {
                x + self.slant * s - x0
            } else {
                x - x0
            };
            let (across, lx) = run(across_from, px, on_x);
            // A repeat finer than a pixel shows as its average.
            let mut share = 1.;
            let mut fine = 0_f32;
            for (period, on) in [(ps, on_s), (px, on_x)] {
                if period > 0. {
                    share *= on / period;
                    fine = fine.max(aa / period);
                }
            }
            if self.kind == ELLIPSE && (ps > 0. || px > 0.) {
                share *= 0.785;
            }
            let inside = if self.kind == ELLIPSE {
                let w = if px > 0. { on_x } else { x1 - x0 };
                let h = if ps > 0. { on_s } else { s1 - s0 };
                let n = (lx / w.max(1e-6) * 2. - 1.).hypot(ls / h.max(1e-6) * 2. - 1.);
                bounds.min((1. - n) * w.min(h) / 2.)
            } else {
                bounds.min(along).min(across)
            };
            let sharp = clamp01(inside / aa.max(1e-4) + 0.5);
            let whole = clamp01(bounds / aa.max(1e-4) + 0.5);
            return sharp + (share * whole - sharp) * clamp01(fine * 3. - 0.7);
        };
        clamp01(inside / aa.max(1e-4) + 0.5)
    }
}

impl Recipe {
    /// Where worn paint at `p` really lies: age leaves no edge straight.
    fn ragged(&self, p: [f32; 2]) -> [f32; 2] {
        let amount = self.wear.max(self.age);
        std::array::from_fn(|k| {
            let seed = self.seed ^ (61 + k as u32 * 8);
            p[k] + amount
                * ((noise(p, [0.035, 0.035], seed) - 0.5) * 0.06
                    + (noise(p, [0.25, 0.25], seed ^ 1) - 0.5) * 0.07)
        })
    }

    /// Relief from age, ruts and layers, in meters.
    fn height(&self, p: [f32; 2], aa: f32) -> f32 {
        let [x, s] = p;
        let seed = self.seed;
        let speck = noise(p, [0.1, 0.1], seed);
        let patch = noise(p, [0.9, 0.9], seed ^ 17);
        let mut h = (speck - 0.5) * (0.004 * self.age + 0.006 * self.grain)
            + (patch - 0.5) * 0.02 * self.grain;
        for track in self.tracks.iter().take(TRACKS) {
            h -= track.sink * self.age * track.profile(x).max(0.);
            h -= track.rut * 0.05 * track.rutted(x, patch).powi(2);
        }
        // Paths wear as a union: where they overlap, the most of each.
        let (mut sink, mut rut) = (0_f32, 0_f32);
        for path in self.paths.iter().take(PATHS) {
            let d = path.distance(p);
            sink = sink.max(path.sink * path.profile(d).max(0.));
            rut = rut.max(path.rut * rutted(d, path.half, patch).powi(2));
        }
        h -= sink + rut * 0.05;
        h -= 0.008 * self.crack([x, s]);
        let rough = self.ragged(p);
        for mark in self.marks.iter().take(MARKS) {
            if mark.height != 0. {
                h += mark.height * mark.cover(if mark.wears { rough } else { p }, aa);
            }
        }
        h
    }

    /// 1 in a crack.
    fn crack(&self, p: [f32; 2]) -> f32 {
        if self.upright || self.grain >= 0.5 || self.age <= 0. {
            return 0.;
        }
        let field =
            noise(p, [1.1, 1.1], self.seed ^ 53) + 0.18 * noise(p, [0.2, 0.2], self.seed ^ 9);
        let there = noise(p, [3., 3.], self.seed ^ 89) > 0.95 - 0.4 * self.age;
        if there && (field - 0.59).abs() < 0.0045 {
            1.
        } else {
            0.
        }
    }

    /// The surface at `p`, from its materials sampled there.
    /// How much of a feathered surface is present at `p`.
    pub fn presence(&self, p: [f32; 2]) -> f32 {
        let [from, to] = self.feather;
        if to <= from {
            return 1.;
        }
        let near = clamp01((to - p[0].abs()) / (to - from));
        let grains = noise(p, [0.09, 0.09], self.seed ^ 111) * 0.5
            + noise(p, [0.4, 0.4], self.seed ^ 131) * 0.5;
        clamp01((near - (grains * 0.8 + 0.1)) * 5. + 0.5)
    }

    pub fn shade(&self, p: [f32; 2], under: &[Point; SLOTS], aa: f32) -> Point {
        let [x, s] = p;
        let (seed, age) = (self.seed, self.age);
        let mut out = under[0];
        let speck = noise(p, [0.1, 0.1], seed);
        let patch = noise(p, [0.9, 0.9], seed ^ 17);
        // Tints are worked in sRGB-like steps, as a power of linear light.
        let mut shade = 1. + self.grain * ((speck - 0.5) * 0.45 + (patch - 0.5) * 0.35);
        let mut dust = 0.;
        if age > 0. {
            let blotch =
                noise(p, [2.6, 2.6], seed ^ 31) * 0.7 + noise(p, [0.5, 0.5], seed ^ 5) * 0.3;
            let dirt = clamp01((blotch - 0.45) * 2.5) * age;
            shade *= (1. - 0.22 * dirt) * (1. + age * (speck - 0.5) * 0.18);
            if self.upright {
                let streak = noise(p, [0.22, 3.], seed ^ 71) * noise(p, [1.3, 6.], seed ^ 3);
                shade *= 1. - 0.3 * clamp01((streak - 0.28) * 3.) * age;
            }
        }
        for track in self.tracks.iter().take(TRACKS) {
            let mut w = track.profile(x).max(0.);
            if w > 0. && track.mottle > 0. {
                let blot = clamp01((noise(p, [0.4, 2.5], seed ^ 41) - 0.35) * 2.);
                w *= 1. - track.mottle * (1. - blot);
            }
            shade *= 1. - age * track.grime * w;
            out.roughness -= age * track.polish * w;
            if track.rut > 0. {
                shade *= 1. - track.rut * 0.35 * track.rutted(x, patch);
            }
        }
        // Paths wear as a union: where they overlap, the most of each.
        let (mut grime, mut polish, mut rut) = (0_f32, 0_f32, 0_f32);
        for path in self.paths.iter().take(PATHS) {
            let d = path.distance(p);
            let mut w = path.profile(d).max(0.);
            if w > 0. && path.mottle > 0. {
                let blot = clamp01((noise(p, [0.4, 2.5], seed ^ 41) - 0.35) * 2.);
                w *= 1. - path.mottle * (1. - blot);
            }
            grime = grime.max(path.grime * w);
            polish = polish.max(path.polish * w);
            rut = rut.max(path.rut * rutted(d, path.half, patch));
        }
        shade *= (1. - grime) * (1. - rut * 0.35);
        out.roughness -= polish;
        if self.width > 0. && age > 0. {
            // Repairs in newer asphalt, and dust in the gutters.
            let [rx, rs] = self.ragged(p);
            let cell = hash(
                (rx / 1.6).floor() as i32,
                (rs / 3.).floor() as i32,
                seed ^ 101,
            );
            // A crumbling, grimy strip of uneven width along each edge.
            let reach = age * (0.1 + 0.5 * noise(p, [0.15, 0.7], seed ^ 67));
            if x.abs() > self.width / 2. - reach {
                shade *= 1. - 0.3 * age * (0.5 + speck);
            }
            if self.grain < 0.5 && cell > 1. - 0.07 * age {
                shade *= 0.78;
                out.roughness -= 0.12;
            }
            let near = clamp01((x.abs() - (self.width / 2. - 0.7)) / 0.7);
            dust = near * age * (0.4 + 0.6 * patch);
        }
        let tint = shade.max(0.).powf(2.2);
        out.color = out.color.map(|c| c * tint);

        // Paint thins everywhere, flakes off in patches and goes first where
        // tyres cross it.
        let fade = self.wear.max(age);
        let flake =
            noise(p, [0.06, 0.06], seed ^ 13) * 0.45 + noise(p, [0.45, 0.45], seed ^ 23) * 0.55;
        let tyres = self
            .tracks
            .iter()
            .take(TRACKS)
            .fold(0_f32, |most, t| most.max(t.profile(x) * t.scuff));
        let tyres = self.paths.iter().take(PATHS).fold(tyres, |most, w| {
            most.max(w.profile(w.distance(p)) * w.scuff)
        });
        let gone = clamp01((flake - (0.82 - fade * 0.42 - tyres * fade * 0.1)) * 7.);
        let worn = (1. - gone * clamp01(fade * 2.5)) * (1. - 0.3 * fade * speck);
        let rough = self.ragged(p);
        for mark in self.marks.iter().take(MARKS) {
            let mut c = mark.cover(if mark.wears { rough } else { p }, aa);
            if c <= 0. {
                continue;
            }
            if mark.wears {
                c *= worn;
            }
            let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
            if mark.slot >= 0 {
                let other = under[(mark.slot as usize).min(SLOTS - 1)];
                out.color = std::array::from_fn(|i| mix(out.color[i], other.color[i], c));
                out.normal = std::array::from_fn(|i| mix(out.normal[i], other.normal[i], c));
                out.roughness = mix(out.roughness, other.roughness, c);
                out.metallic = mix(out.metallic, other.metallic, c);
            }
            let a = c * mark.color[3];
            out.color = std::array::from_fn(|i| mix(out.color[i], linear(mark.color[i]), a));
            if mark.roughness >= 0. {
                out.roughness = mix(out.roughness, mark.roughness, c);
            }
            out.metallic = mix(out.metallic, mark.metallic, a);
        }
        if self.crack(p) > 0. {
            out.color = out.color.map(|c| c * 0.45);
            out.roughness = 1.;
        }
        if dust > 0. {
            let to = [128., 112., 90.].map(|v| linear(v / 255.));
            out.color = std::array::from_fn(|i| out.color[i] + (to[i] - out.color[i]) * dust * 0.5);
            out.roughness += 0.2 * dust;
        }
        out.roughness = out.roughness.clamp(0.25, 1.);
        let e = aa.max(0.02);
        let dx = (self.height([x + e, s], aa) - self.height([x - e, s], aa)) / (2. * e);
        let ds = (self.height([x, s + e], aa) - self.height([x, s - e], aa)) / (2. * e);
        let n = [out.normal[0] - dx, out.normal[1] + ds, out.normal[2]];
        let size = n.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-6);
        out.normal = n.map(|v| v / size);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn under() -> [Point; SLOTS] {
        [Point {
            color: [0.3, 0.3, 0.3],
            roughness: 0.9,
            metallic: 0.,
            normal: [0., 0., 1.],
            alpha: 1.,
        }; SLOTS]
    }

    /// What the shader drew for one lane before wear became tracks.
    fn old_lane(lane: f32, rut: f32, age: f32, seed: u32, p: [f32; 2]) -> (f32, f32, f32) {
        let [x, _] = p;
        let patch = noise(p, [0.9, 0.9], seed ^ 17);
        let off = x - lane;
        let tyre = (1. - ((off.abs() - 0.8) / 0.4).powi(2)).max(0.);
        let drip = (1. - (off / 0.35).powi(2)).max(0.)
            * clamp01((noise(p, [0.4, 2.5], seed ^ 41) - 0.35) * 2.);
        let r = ((off.abs() - 0.8).abs() / (0.3 + 0.12 * patch)).min(1.);
        let shade = (1. - age * (0.14 * tyre + 0.35 * drip)) * (1. - rut * 0.35 * (1. - r * r));
        let rough = -age * (0.16 * tyre + 0.4 * drip);
        let h = -0.012 * age * tyre - rut * 0.05 * (1. - r * r).powi(2);
        (shade, rough, h)
    }

    #[test]
    fn a_lane_as_tracks_wears_as_lanes_did() {
        let old: Recipe =
            serde_json::from_str(r#"{"lanes":[1.5],"rut":0.6,"age":0.7,"grain":0.6,"seed":3}"#)
                .unwrap();
        assert_eq!(old.tracks.len(), 3);
        assert_eq!(old.tracks, Track::lane(1.5, 0.6).to_vec());
        let bare = Recipe {
            age: 0.7,
            grain: 0.6,
            seed: 3,
            ..Recipe::default()
        };
        for i in 0..400 {
            let p = [-1. + i as f32 * 0.0137, i as f32 * 0.31];
            let (shade, rough, h) = old_lane(1.5, 0.6, 0.7, 3, p);
            let a = old.shade(p, &under(), 0.);
            let b = bare.shade(p, &under(), 0.);
            let want = b.color[0] * shade.max(0.).powf(2.2) / 1.;
            assert!(
                (a.color[0] - want).abs() < 2e-4,
                "{p:?}: {} vs {want}",
                a.color[0]
            );
            assert!(
                (a.roughness - (b.roughness + rough)).abs() < 1e-4,
                "{p:?} {} {} {rough}",
                a.roughness,
                b.roughness
            );
            let dh = old.height(p, 0.) - bare.height(p, 0.);
            assert!((dh - h).abs() < 1e-5, "{p:?}: {dh} vs {h}");
        }
    }

    #[test]
    fn tracks_are_stored_and_lanes_are_not() {
        let r = Recipe {
            tracks: Track::lane(0., 0.).to_vec(),
            ..Recipe::default()
        };
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"tracks\"") && !json.contains("lanes"));
        assert_eq!(serde_json::from_str::<Recipe>(&json).unwrap(), r);
        assert!(!json.contains("paths"));
    }

    fn worn() -> Recipe {
        Recipe {
            age: 0.8,
            wear: 0.6,
            grain: 0.3,
            seed: 5,
            marks: vec![Mark {
                rect: [-3., 3., -10., 10.],
                color: [1., 1., 1., 1.],
                wears: true,
                ..Mark::default()
            }],
            ..Recipe::default()
        }
    }

    #[test]
    /// A path's grime, polish and sink are not scaled by age, so this one
    /// gives them already scaled by `worn()`'s age of 0.8.
    fn a_path_along_wears_as_a_track_does() {
        let track = Track {
            at: 0.7,
            half: 0.5,
            grime: 0.3,
            polish: 0.2,
            sink: 0.01,
            rut: 0.5,
            scuff: 1.,
            mottle: 0.6,
        };
        let by_track = Recipe {
            tracks: vec![track],
            ..worn()
        };
        let by_path = Recipe {
            paths: vec![WearPath {
                a: [0.7, -20.],
                b: [0.7, 20.],
                half: 0.5,
                grime: 0.3 * 0.8,
                polish: 0.2 * 0.8,
                sink: 0.01 * 0.8,
                rut: 0.5,
                scuff: 1.,
                mottle: 0.6,
            }],
            ..worn()
        };
        for i in 0..300 {
            let p = [-0.5 + i as f32 * 0.009, -8. + i as f32 * 0.053];
            let (a, b) = (
                by_track.shade(p, &under(), 0.),
                by_path.shade(p, &under(), 0.),
            );
            for k in 0..3 {
                assert!((a.color[k] - b.color[k]).abs() < 1e-5, "{p:?}");
                assert!((a.normal[k] - b.normal[k]).abs() < 1e-4, "{p:?}");
            }
            assert!((a.roughness - b.roughness).abs() < 1e-5, "{p:?}");
            assert!((by_track.height(p, 0.) - by_path.height(p, 0.)).abs() < 1e-6);
        }
    }

    #[test]
    fn a_point_path_wears_a_disc() {
        let r = Recipe {
            paths: vec![WearPath {
                a: [1., 2.],
                b: [1., 2.],
                half: 0.6,
                grime: 0.5,
                polish: 0.3,
                sink: 0.02,
                ..WearPath::default()
            }],
            ..worn()
        };
        let bare = worn();
        for i in 0..200 {
            let turn = i as f32 * 0.7;
            let d = (i % 9) as f32 * 0.1;
            let p = [1. + d * turn.cos(), 2. + d * turn.sin()];
            let (a, b) = (r.shade(p, &under(), 0.), bare.shade(p, &under(), 0.));
            if d < 0.55 {
                assert!(
                    a.color[0] < b.color[0] && a.roughness < b.roughness,
                    "{p:?}"
                );
                assert!(r.height(p, 0.) < bare.height(p, 0.));
            } else if d > 0.65 {
                assert_eq!(a.color, b.color, "{p:?}");
            }
        }
        // Rings at the same distance wear alike.
        let at = |t: f32| r.height([1. + 0.3 * t.cos(), 2. + 0.3 * t.sin()], 0.);
        let base = |t: f32| bare.height([1. + 0.3 * t.cos(), 2. + 0.3 * t.sin()], 0.);
        assert!(((at(0.) - base(0.)) - (at(2.) - base(2.))).abs() < 1e-6);
    }

    #[test]
    fn overlapping_paths_wear_as_one() {
        let path = WearPath {
            a: [0.5, -4.],
            b: [0.5, 4.],
            half: 0.6,
            grime: 0.4,
            polish: 0.3,
            sink: 0.02,
            rut: 0.4,
            scuff: 1.,
            mottle: 0.5,
        };
        let one = Recipe {
            paths: vec![path],
            ..worn()
        };
        let two = Recipe {
            paths: vec![
                WearPath {
                    b: [0.5, 1.],
                    ..path
                },
                WearPath {
                    a: [0.5, -1.],
                    ..path
                },
            ],
            ..worn()
        };
        for i in 0..300 {
            let p = [-0.2 + i as f32 * 0.0047, -1. + i as f32 * 0.0067];
            let (a, b) = (one.shade(p, &under(), 0.), two.shade(p, &under(), 0.));
            for k in 0..3 {
                assert!((a.color[k] - b.color[k]).abs() < 1e-5, "{p:?}");
                assert!((a.normal[k] - b.normal[k]).abs() < 1e-4, "{p:?}");
            }
            assert!((a.roughness - b.roughness).abs() < 1e-5, "{p:?}");
            assert!((one.height(p, 0.) - two.height(p, 0.)).abs() < 1e-6);
        }
    }

    #[test]
    fn a_path_wears_a_new_surface() {
        let path = WearPath {
            a: [0., 0.],
            b: [0., 5.],
            half: 0.5,
            grime: 0.3,
            polish: 0.2,
            sink: 0.01,
            ..WearPath::default()
        };
        let new = Recipe {
            paths: vec![path],
            ..Recipe::default()
        };
        let p = [0.1, 2.];
        let (a, b) = (
            new.shade(p, &under(), 0.),
            Recipe::default().shade(p, &under(), 0.),
        );
        let w = 1. - (0.1_f32 / 0.5).powi(2);
        let want = b.color[0] * (1. - 0.3 * w).powf(2.2);
        assert!((a.color[0] - want).abs() < 1e-5, "{} vs {want}", a.color[0]);
        assert!((a.roughness - (b.roughness - 0.2 * w)).abs() < 1e-5);
        assert!((new.height(p, 0.) - (Recipe::default().height(p, 0.) - 0.01 * w)).abs() < 1e-6);
    }

    #[test]
    fn paths_round_trip() {
        let r = Recipe {
            paths: vec![WearPath {
                a: [0., 1.],
                b: [2., 3.],
                half: 0.4,
                scuff: 0.5,
                ..WearPath::default()
            }],
            ..Recipe::default()
        };
        let json = serde_json::to_string(&r).unwrap();
        assert!(json.contains("\"paths\""));
        assert_eq!(serde_json::from_str::<Recipe>(&json).unwrap(), r);
        let short: Recipe = serde_json::from_str(r#"{"paths":[{"a":[1,1],"half":2}]}"#).unwrap();
        assert_eq!(short.paths[0].b, [0., 0.]);
    }
}
