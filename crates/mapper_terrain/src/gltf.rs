//! Replacing the baked fallback material in a loaded Mapper export.
use super::{Layer, LayeredMaterial, LayeredSurface, SplatMaps, TerrainMaterial, texture};
use crate::surface::Recipe;
use bevy::{camera::primitives::Aabb, gltf::GltfMaterialExtras, prelude::*};
use serde::Deserialize;

#[derive(Deserialize)]
struct Extras {
    mapper_splat: Splat,
}

#[derive(Deserialize)]
struct Splat {
    extent_m: [f32; 2],
    grid: [u32; 2],
    weight_maps: Vec<Texture>,
    layers: Vec<LayerRef>,
}

#[derive(Deserialize)]
struct Texture {
    index: usize,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct LayerRef {
    #[serde(rename = "tile_m")]
    tile_m: f32,
    base_color_texture: Texture,
    normal_texture: Texture,
    metallic_roughness_texture: Texture,
}

/// A terrain mesh waiting for its textures.
#[derive(Component)]
pub(crate) struct Pending {
    splat: Splat,
    /// Base, normal and roughness of each layer, then the weight maps.
    images: Vec<Handle<Image>>,
}

pub(crate) fn find(
    mut commands: Commands,
    meshes: Query<
        (
            Entity,
            &GltfMaterialExtras,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Added<GltfMaterialExtras>,
    >,
    assets: Res<AssetServer>,
) {
    for (entity, extras, material) in &meshes {
        let Ok(extras) = serde_json::from_str::<Extras>(&extras.value) else {
            continue;
        };
        let Some(path) = material.0.path() else {
            continue;
        };
        let splat = extras.mapper_splat;
        let load = |texture: &Texture| {
            assets.load(
                GltfAssetLabel::Texture(texture.index)
                    .from_asset(path.without_label().clone_owned()),
            )
        };
        let images = splat
            .layers
            .iter()
            .flat_map(|l| {
                [
                    &l.base_color_texture,
                    &l.normal_texture,
                    &l.metallic_roughness_texture,
                ]
            })
            .chain(&splat.weight_maps)
            .map(load)
            .collect();
        commands.entity(entity).insert(Pending { splat, images });
    }
}

pub(crate) fn apply(
    mut commands: Commands,
    pending: Query<(Entity, &Pending)>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<TerrainMaterial>>,
    variation: Res<super::TerrainVariation>,
    exported: Res<super::ExportedHeights>,
    bounds: Query<&Aabb>,
) {
    for (entity, waiting) in &pending {
        // A terrain whose heights were exported draws from them, once its bounds say which.
        let heights = if exported.heights.is_empty() {
            None
        } else {
            let Ok(aabb) = bounds.get(entity) else {
                continue;
            };
            exported.matching(
                Vec3::from(aabb.min()).xz(),
                Vec2::from(waiting.splat.extent_m),
            )
        };
        let Some(pixels) = waiting
            .images
            .iter()
            .map(|handle| images.get(handle)?.data.clone())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let splat = &waiting.splat;
        let count = splat.layers.len();
        let mut packed =
            super::compressed_arrays(&images, &waiting.images[..count * 3], count.max(2))
                .map(|arrays| arrays.into_iter());
        let size = images.get(&waiting.images[0]).map_or(1, Image::width);
        let (layers, weights) = pixels.split_at(splat.layers.len() * 3);
        let weights: Vec<u8> = weights.concat();
        let maps = SplatMaps {
            size,
            layers: splat
                .layers
                .iter()
                .zip(layers.as_chunks::<3>().0.iter())
                .map(|(layer, maps)| Layer {
                    tile_m: layer.tile_m,
                    base: &maps[0],
                    normal: &maps[1],
                    metal_rough: &maps[2],
                })
                .collect(),
            grid: splat.grid,
            spacing_m: splat.extent_m[0] / (splat.grid[0] - 1).max(1) as f32,
            weights: &weights,
        };
        // The exported UVs run once across the terrain; the heights' count meters.
        let uv_meters = if heights.is_some() {
            Vec2::ONE
        } else {
            Vec2::from(splat.extent_m)
        };
        // The layers' three arrays are asked for first, then the weights.
        let mut extension = maps.extension(uv_meters, |size, pixels, kind| {
            let ready = packed.as_mut().and_then(Iterator::next);
            images.add(ready.unwrap_or_else(|| texture(size, pixels, kind)))
        });
        extension.params.variation = variation.packed();
        if let Some(heights) = heights {
            // The mesh stays, undrawn, for ray casts and whatever reads its triangles. Its frame
            // is the heights' (both are in the exported scene's space).
            commands
                .entity(entity)
                .remove::<(Pending, MeshMaterial3d<StandardMaterial>)>()
                .insert(super::DrawnFromHeights)
                .with_child(super::TerrainLod {
                    heights,
                    surface: StandardMaterial::default(),
                    uv_meters: 1.,
                    splat: Some(extension),
                    detail: exported.detail,
                });
            continue;
        }
        let material = materials.add(TerrainMaterial {
            base: StandardMaterial::default(),
            extension,
        });
        commands
            .entity(entity)
            .remove::<(Pending, MeshMaterial3d<StandardMaterial>)>()
            .insert(MeshMaterial3d(material));
    }
}

#[derive(Deserialize)]
struct SurfaceExtras {
    #[serde(alias = "mapper_road")]
    mapper_surface: Layered,
}

#[derive(Deserialize)]
struct Layered {
    recipe: Recipe,
    slots: Vec<LayerRef>,
}

/// A layered-surface mesh waiting for its materials' textures.
#[derive(Component)]
pub(crate) struct PendingSurface {
    layered: Layered,
    images: Vec<Handle<Image>>,
}

pub(crate) fn find_surfaces(
    mut commands: Commands,
    meshes: Query<
        (
            Entity,
            &GltfMaterialExtras,
            &MeshMaterial3d<StandardMaterial>,
        ),
        Added<GltfMaterialExtras>,
    >,
    assets: Res<AssetServer>,
) {
    for (entity, extras, material) in &meshes {
        let Ok(extras) = serde_json::from_str::<SurfaceExtras>(&extras.value) else {
            continue;
        };
        let Some(path) = material.0.path() else {
            continue;
        };
        let layered = extras.mapper_surface;
        let images = layered
            .slots
            .iter()
            .flat_map(|l| {
                [
                    &l.base_color_texture,
                    &l.normal_texture,
                    &l.metallic_roughness_texture,
                ]
            })
            .map(|texture| {
                assets.load(
                    GltfAssetLabel::Texture(texture.index)
                        .from_asset(path.without_label().clone_owned()),
                )
            })
            .collect();
        commands
            .entity(entity)
            .insert(PendingSurface { layered, images });
    }
}

pub(crate) fn apply_surfaces(
    mut commands: Commands,
    pending: Query<(Entity, &PendingSurface)>,
    mut images: ResMut<Assets<Image>>,
    mut materials: ResMut<Assets<LayeredMaterial>>,
    // Roads share their materials' textures.
    mut shared: Local<std::collections::HashMap<u64, Handle<Image>>>,
    // One material a look: meshes that match then draw together, and their
    // textures are read once.
    mut looks: Local<std::collections::HashMap<String, Handle<LayeredMaterial>>>,
) {
    for (entity, waiting) in &pending {
        let ids: Vec<_> = waiting.images.iter().map(Handle::id).collect();
        let tiles: Vec<f32> = waiting.layered.slots.iter().map(|s| s.tile_m).collect();
        let key = format!("{:?}{ids:?}{tiles:?}", waiting.layered.recipe);
        if let Some(material) = looks.get(&key) {
            commands
                .entity(entity)
                .remove::<(PendingSurface, MeshMaterial3d<StandardMaterial>)>()
                .insert(MeshMaterial3d(material.clone()));
            continue;
        }
        let Some(pixels) = waiting
            .images
            .iter()
            .map(|handle| images.get(handle)?.data.clone())
            .collect::<Option<Vec<_>>>()
        else {
            continue;
        };
        let mut packed = super::compressed_arrays(&images, &waiting.images, crate::surface::SLOTS)
            .map(|arrays| {
                arrays
                    .into_iter()
                    .zip(waiting.images.iter().map(Handle::id))
            });
        let size = images.get(&waiting.images[0]).map_or(1, Image::width);
        let slots: Vec<Layer> = waiting
            .layered
            .slots
            .iter()
            .zip(pixels.as_chunks::<3>().0.iter())
            .map(|(slot, maps)| Layer {
                tile_m: slot.tile_m,
                base: &maps[0],
                normal: &maps[1],
                metal_rough: &maps[2],
            })
            .collect();
        let extension =
            LayeredSurface::new(&waiting.layered.recipe, size, &slots, |size, data, kind| {
                use std::hash::{DefaultHasher, Hash, Hasher};
                let mut hasher = DefaultHasher::new();
                // Compressed arrays come first, one a kind; they are the same when their
                // images are. The noise follows as pixels.
                if let Some((array, which)) = packed.as_mut().and_then(Iterator::next) {
                    (which, &ids).hash(&mut hasher);
                    return shared
                        .entry(hasher.finish())
                        .or_insert_with(|| images.add(array))
                        .clone();
                }
                (size, kind as u8, data).hash(&mut hasher);
                shared
                    .entry(hasher.finish())
                    .or_insert_with(|| images.add(texture(size, data, kind)))
                    .clone()
            });
        let material = materials.add(LayeredMaterial {
            base: StandardMaterial {
                alpha_mode: extension.alpha_mode(),
                ..default()
            },
            extension,
        });
        looks.insert(key, material.clone());
        commands
            .entity(entity)
            .remove::<(PendingSurface, MeshMaterial3d<StandardMaterial>)>()
            .insert(MeshMaterial3d(material));
    }
}
