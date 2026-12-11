//! Terrains in the viewport draw with continuous levels of detail
//! ([`mapper_terrain::TerrainLod`]) from their heights, resampled to one
//! grid at their finest tiles. The evaluated mesh stays as an undrawn pick
//! target, so clicks, outlines and the brush tool hit the exact surface.
use super::*;
use mapper_terrain::{TerrainLod, heights::Heights};
use std::{
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

/// The most samples a side of a terrain's height texture.
const SIDE: u32 = 4096;

/// Heights already resampled, by what they were made from, so moving a
/// terrain does not resample it.
#[derive(Default)]
pub(super) struct HeightsCache(HashMap<u64, Arc<Heights>>);

impl HeightsCache {
    pub(super) fn get(&mut self, entity: &MapEntity) -> Option<Arc<Heights>> {
        let mut h = DefaultHasher::new();
        serde_json::to_string(&entity.kind).ok()?.hash(&mut h);
        let key = h.finish();
        if let Some(heights) = self.0.get(&key) {
            return Some(heights.clone());
        }
        let field = mapper::heightfield::Field::of(&entity.kind)?;
        let (width, depth, spacing, heights, holes) = field.resampled_within(SIDE);
        let mut open = vec![false; (width as usize - 1) * (depth as usize - 1)];
        for cell in holes {
            if let Some(o) = open.get_mut(cell as usize) {
                *o = true;
            }
        }
        let heights = Arc::new(Heights {
            width,
            depth,
            origin: [0., 0.],
            spacing,
            heights,
            open,
        });
        // A terrain being edited leaves its old heights behind.
        if self.0.len() > 8 {
            self.0.clear();
        }
        self.0.insert(key, heights.clone());
        Some(heights)
    }
}

/// How many meters of the terrain's frame one texture repeat covers: the
/// mesh's UVs before (`local`, the frame's X and Z) over after (`drawn`).
pub(super) fn uv_meters(local: &[[f32; 2]], drawn: &[[f32; 2]]) -> f32 {
    local
        .iter()
        .zip(drawn)
        .flat_map(|(a, b)| [(a[0], b[0]), (a[1], b[1])])
        .find(|(a, b)| a.abs() > 1e-3 && b.abs() > 1e-6)
        .map_or(1., |(a, b)| a / b)
}

/// Spawns a terrain's draw: the level-of-detail terrain in the terrain's
/// frame, and the evaluated mesh, moved into that frame, as a child that is
/// picked but not drawn (it has no material).
#[allow(clippy::too_many_arguments)]
pub(super) fn spawn(
    commands: &mut Commands,
    meshes: &mut Assets<Mesh>,
    entity: &MapEntity,
    heights: Arc<Heights>,
    draw: impl Bundle,
    mesh: Mesh,
    surface: StandardMaterial,
    splat: Option<mapper_terrain::TerrainSplat>,
    uv_meters: f32,
) {
    let frame = to_transform(entity);
    let local = frame.to_matrix().inverse();
    let mut pick = mesh;
    if let Some(bevy::mesh::VertexAttributeValues::Float32x3(positions)) =
        pick.attribute_mut(Mesh::ATTRIBUTE_POSITION)
    {
        for p in positions.iter_mut() {
            *p = local.transform_point3(Vec3::from_array(*p)).to_array();
        }
    }
    // Hits take each triangle's own normal, turned by the frame.
    pick.remove_attribute(Mesh::ATTRIBUTE_NORMAL);
    commands
        .spawn((
            draw,
            frame,
            TerrainLod {
                heights,
                surface,
                uv_meters,
                splat,
                detail: 4.,
            },
        ))
        // With no material nothing draws it, but it is culled as usual, so it
        // counts as in view for ray casts.
        .with_child((Mesh3d(meshes.add(pick)), Visibility::Inherited));
}
