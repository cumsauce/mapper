//! Levels of detail in a Mapper export. Generated geometry comes in square
//! cells; a cell whose kinds declare a far level is two glTF nodes at the same
//! place, with `extras.mapper_lod` of `{"level": "near", "until_m": D}` and
//! `{"level": "far", "from_m": D}`. Each node's meshes get a
//! [`VisibilityRange`] that cross-fades the two around `D` meters from the
//! cell's middle (its node's origin).
use bevy::{camera::visibility::VisibilityRange, gltf::GltfExtras, prelude::*};
use serde::Deserialize;

/// Share of the switching distance over which the levels cross-fade.
pub const FADE: f32 = 0.1;

#[derive(Deserialize)]
struct Extras {
    mapper_lod: Lod,
}

/// A level and where it is drawn, as `extras.mapper_lod` gives it.
#[derive(Clone, Copy, Debug, Deserialize, PartialEq)]
#[serde(tag = "level", rename_all = "lowercase")]
pub enum Lod {
    Near { until_m: f32 },
    Far { from_m: f32 },
}

impl Lod {
    /// Reads a node's extras; `None` for a node drawn at every distance.
    pub fn from_extras(json: &str) -> Option<Self> {
        serde_json::from_str::<Extras>(json)
            .ok()
            .map(|e| e.mapper_lod)
    }

    /// The distances its meshes are drawn at. A near and a far level of the
    /// same cell fade across the same band, so one is always drawn.
    pub fn range(self) -> VisibilityRange {
        let band = |d: f32| (d * (1. - FADE / 2.))..(d * (1. + FADE / 2.));
        match self {
            Lod::Near { until_m } => VisibilityRange {
                start_margin: 0.0..0.0,
                end_margin: band(until_m),
                use_aabb: false,
            },
            Lod::Far { from_m } => VisibilityRange {
                start_margin: band(from_m),
                end_margin: f32::INFINITY..f32::INFINITY,
                use_aabb: false,
            },
        }
    }
}

/// Gives the meshes under each new level node their range.
pub(crate) fn apply(
    mut commands: Commands,
    nodes: Query<(Entity, &GltfExtras), Added<GltfExtras>>,
    children: Query<&Children>,
    meshes: Query<(), With<Mesh3d>>,
) {
    for (node, extras) in &nodes {
        let Some(lod) = Lod::from_extras(&extras.value) else {
            continue;
        };
        let range = lod.range();
        for entity in std::iter::once(node).chain(children.iter_descendants(node)) {
            if meshes.contains(entity) {
                commands.entity(entity).insert(range.clone());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn near_and_far_meet_in_one_band() {
        let near = Lod::from_extras(r#"{"mapper_lod":{"level":"near","until_m":200}}"#).unwrap();
        let far = Lod::from_extras(r#"{"mapper_lod":{"level":"far","from_m":200}}"#).unwrap();
        assert_eq!(near, Lod::Near { until_m: 200. });
        assert_eq!(near.range().end_margin, far.range().start_margin);
        let band = far.range().start_margin;
        assert!((band.start - 190.).abs() < 1e-3 && (band.end - 210.).abs() < 1e-3);
        assert!(Lod::from_extras(r#"{"other":1}"#).is_none());
    }
}
