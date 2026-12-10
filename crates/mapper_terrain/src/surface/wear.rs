//! Wear laid over a surface: tracks along it and paths over areas.
use super::clamp01;
use serde::{Deserialize, Serialize};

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
    pub(super) fn profile(&self, x: f32) -> f32 {
        1. - ((x - self.at) / self.half).powi(2)
    }

    /// 1 at the bottom of its rut, 0 beyond it.
    pub(super) fn rutted(&self, x: f32, patch: f32) -> f32 {
        rutted((x - self.at).abs(), self.half, patch)
    }
}

/// 1 at the bottom of a rut `half` wide at `d` meters from its middle, 0
/// beyond it.
pub(super) fn rutted(d: f32, half: f32, patch: f32) -> f32 {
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
    pub(super) fn distance(&self, p: [f32; 2]) -> f32 {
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

    pub(super) fn profile(&self, d: f32) -> f32 {
        1. - (d / self.half).powi(2)
    }
}
