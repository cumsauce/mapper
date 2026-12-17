//! Levels of detail for linked models. Modeler exports every level of a model
//! in one glTF, each node saying in `extras.lod` the distances it is drawn
//! between; Bevy's loader spawns them all. Each mesh of a linked model gets
//! the visibility range of its level, and stops being drawn altogether where
//! it is too small to see.

use super::*;
use bevy::{camera::primitives::Aabb, camera::visibility::VisibilityRange, gltf::GltfExtras};

/// A mesh is culled this many times its radius away: about 5 px on a
/// 1000 px view.
const CULL_RADII: f32 = 150.;
/// And never nearer, or farther, than these, in meters.
const CULL_WITHIN: std::ops::RangeInclusive<f32> = 120. ..=900.;

/// A linked model's mesh that has been given its range.
#[derive(Component)]
pub(super) struct Ranged;

/// The distances `extras` names for its node: from, and to if it ends.
fn level(extras: &str) -> Option<(f32, Option<f32>)> {
    let value: serde_json::Value = serde_json::from_str(extras).ok()?;
    let lod = value.get("lod")?;
    Some((
        lod.get("near")?.as_f64()? as f32,
        lod.get("far").and_then(|f| f.as_f64()).map(|f| f as f32),
    ))
}

/// Where a mesh `radius` meters around is drawn, at the level `lod`.
fn range(lod: Option<(f32, Option<f32>)>, radius: f32) -> VisibilityRange {
    let cull = (radius * CULL_RADII).clamp(*CULL_WITHIN.start(), *CULL_WITHIN.end());
    let (near, far) = lod.unwrap_or((0., None));
    let end = far.map_or(cull, |far| far.min(cull));
    VisibilityRange::abrupt(near.min(end), end)
}

pub(super) fn range_linked_meshes(
    mut commands: Commands,
    meshes: Query<(Entity, &Aabb), (With<Mesh3d>, Without<Ranged>)>,
    nodes: Query<(Option<&ChildOf>, Option<&GltfExtras>)>,
    roots: Query<&Transform, With<LinkedDraw>>,
) {
    for (entity, bounds) in &meshes {
        let (mut at, mut lod) = (entity, None);
        while let Ok((parent, extras)) = nodes.get(at) {
            if let Ok(root) = roots.get(at) {
                // The placeholder box of a missing model is its own root.
                if at != entity {
                    let radius = bounds.half_extents.length() * root.scale.abs().max_element();
                    commands.entity(entity).insert((Ranged, range(lod, radius)));
                }
                break;
            }
            lod = lod.or_else(|| extras.and_then(|e| level(&e.value)));
            let Some(parent) = parent else { break };
            at = parent.parent();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_hand_over_and_the_last_is_culled() {
        let near = level(r#"{"lod":{"level":0,"near":0.0,"far":20.0}}"#);
        let far = level(r#"{"lod":{"level":1,"near":20.0,"far":null}}"#);
        assert!(range(near, 3.).is_culled(25.));
        assert!(!range(near, 3.).is_culled(10.));
        assert!(range(far, 3.).is_culled(10.));
        assert!(!range(far, 3.).is_culled(300.));
        assert!(range(far, 3.).is_culled(500.));
    }

    #[test]
    fn a_small_model_without_levels_goes_sooner_than_a_large_one() {
        assert!(range(None, 0.4).is_culled(200.));
        assert!(!range(None, 5.).is_culled(700.));
    }
}
