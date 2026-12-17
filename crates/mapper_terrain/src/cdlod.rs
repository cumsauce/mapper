//! Drawing a terrain from its heights with continuous levels of detail (see
//! [`crate::heights`]): one shared grid mesh, an entity per patch the camera
//! needs, and `cdlod.wesl` lifting and morphing each vertex from the height
//! texture.
use super::{Kind, SplatParams, TerrainSplat, texture as layers};
use crate::heights::{CELLS, Heights, Pyramid, Ranges, select};
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_path},
    camera::{primitives::Aabb, visibility::NoAutoAabb},
    mesh::{Indices, PrimitiveTopology},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat},
    shader::ShaderRef,
};
use std::sync::Arc;

/// A terrain drawn from its heights (Mapper exports them as
/// `NAME.terrain-N.heights`) with continuous levels of detail: dense by the
/// active camera, coarse far from it, morphing between them so nothing pops
/// or cracks. Open cells (tunnel mouths) are not drawn. Heights lie in the
/// entity's own frame, so an exported file, whose origin is in world space,
/// wants the entity's default transform.
///
/// ```no_run
/// # use bevy::prelude::*;
/// # fn setup(mut commands: Commands) {
/// let bytes = std::fs::read("town.terrain-0.heights").unwrap();
/// let heights = mapper_terrain::heights::Heights::read(&bytes).unwrap();
/// commands.spawn(mapper_terrain::TerrainLod::new(heights));
/// # }
/// ```
#[derive(Component, Clone)]
#[require(Transform, Visibility)]
pub struct TerrainLod {
    pub heights: Arc<Heights>,
    /// How it is lit and colored; its textures repeat every `uv_meters`.
    pub surface: StandardMaterial,
    pub uv_meters: f32,
    /// A painted terrain's layers, blended over `surface`'s lighting. Its UVs
    /// count meters from the heights' origin.
    pub splat: Option<TerrainSplat>,
    /// How many patch sizes the finest level reaches from the camera; each
    /// coarser level reaches twice as far. More is denser and slower; at
    /// least 2.
    pub detail: f32,
}

impl TerrainLod {
    pub fn new(heights: Heights) -> Self {
        Self {
            heights: Arc::new(heights),
            surface: StandardMaterial {
                base_color: Color::srgb(0.45, 0.5, 0.35),
                perceptual_roughness: 0.9,
                ..default()
            },
            uv_meters: 1.,
            splat: None,
            detail: 4.,
        }
    }
}

/// The camera terrains pick their patches for, when several are active (offscreen captures, say).
/// With none marked, the first active 3D camera.
#[derive(Component, Default)]
pub struct TerrainLodCamera;

/// Marks the patch entities a [`TerrainLod`] draws with: their grid mesh is
/// flat until the shader lifts it, so ray casts should skip them.
#[derive(Component)]
pub struct LodPatch;

pub type TerrainLodMaterial = ExtendedMaterial<StandardMaterial, LodHeights>;

/// The height texture, where the camera is, and an optional splat map, read
/// by `cdlod.wesl`.
// Bindless, so the material's textures and samplers sit in binding arrays: as plain bindings,
// with the standard material's own, they pass Metal's 16 samplers per shader stage. The index
// table's order is the shader's `*Indices` struct.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[data(50, LodData, binding_array(101))]
#[bindless(index_table(range(50..57), binding(100)))]
pub struct LodHeights {
    params: LodParams,
    /// Height in red; green is 1 where the cell from this sample is open. Only loaded, never
    /// filtered (bindless puts it with the filterable textures, which needs float32 filtering).
    #[texture(51, sample_type = "float", filterable = false)]
    heights: Handle<Image>,
    pub(crate) splat: SplatParams,
    #[texture(52, dimension = "2d_array")]
    #[sampler(53)]
    base: Handle<Image>,
    #[texture(54, dimension = "2d_array")]
    normal: Handle<Image>,
    #[texture(55, dimension = "2d_array")]
    metal_rough: Handle<Image>,
    /// Read with `base`'s sampler.
    #[texture(56, dimension = "2d_array")]
    weights: Handle<Image>,
}

/// `cdlod.wesl`'s `LodData`: the frame and the splat together, the material's one data block.
#[derive(ShaderType, Clone, Default)]
struct LodData {
    lod: LodParams,
    splat: SplatParams,
}

impl From<&LodHeights> for LodData {
    fn from(heights: &LodHeights) -> Self {
        LodData {
            lod: heights.params.clone(),
            splat: heights.splat.clone(),
        }
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
struct LodParams {
    /// The terrain's frame and its inverse.
    world_from_terrain: Mat4,
    terrain_from_world: Mat4,
    /// The camera, in the terrain's frame.
    eye: Vec3,
    spacing: f32,
    origin: Vec2,
    /// A level's reach in its own cells.
    reach_cells: f32,
    /// The share of its reach where a level starts morphing.
    morph: f32,
    uv_meters: f32,
}

impl MaterialExtension for LodHeights {
    fn vertex_shader() -> ShaderRef {
        shader("cdlod.wesl")
    }
    fn fragment_shader() -> ShaderRef {
        shader("cdlod.wesl")
    }
    fn prepass_vertex_shader() -> ShaderRef {
        shader("cdlod_prepass.wesl")
    }
    fn prepass_fragment_shader() -> ShaderRef {
        shader("cdlod_prepass.wesl")
    }
    fn deferred_vertex_shader() -> ShaderRef {
        shader("cdlod_prepass.wesl")
    }
    fn deferred_fragment_shader() -> ShaderRef {
        shader("cdlod.wesl")
    }
}

fn shader(name: &str) -> ShaderRef {
    AssetPath::from_path_buf(embedded_path!(name))
        .with_source("embedded")
        .into()
}

/// What a terrain keeps between frames.
#[derive(Component)]
pub(crate) struct Drawn {
    pyramid: Pyramid,
    ranges: Ranges,
    material: Handle<TerrainLodMaterial>,
    /// A whole patch's grid, and a quarter's.
    grids: [Handle<Mesh>; 2],
    patches: Vec<Entity>,
    /// The camera in the terrain's frame, and the frame, when last drawn.
    eye: Option<Vec3>,
    frame: Option<Mat4>,
}

/// A grid of `cells` by `cells` from (0, 0) to (cells, cells), facing up.
fn grid(cells: u32) -> Mesh {
    let side = cells + 1;
    let positions: Vec<[f32; 3]> = (0..side)
        .flat_map(|k| (0..side).map(move |i| [i as f32, 0., k as f32]))
        .collect();
    let uvs: Vec<[f32; 2]> = positions.iter().map(|p| [p[0], p[2]]).collect();
    let mut indices = Vec::with_capacity((cells * cells * 6) as usize);
    for k in 0..cells {
        for i in 0..cells {
            let a = k * side + i;
            indices.extend([a, a + side, a + 1, a + 1, a + side, a + side + 1]);
        }
    }
    let count = positions.len();
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions)
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; count])
    // The shader turns these; they make normal maps available.
    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, vec![[1., 0., 0., 1.]; count])
    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, uvs)
    .with_inserted_indices(Indices::U32(indices))
}

/// The height texture: one texel a sample, height and whether its cell is
/// open.
fn texture(h: &Heights) -> Image {
    let (w, d) = (h.width as usize, h.depth as usize);
    let mut data = Vec::with_capacity(w * d * 8);
    for k in 0..d {
        for i in 0..w {
            let open = i + 1 < w && k + 1 < d && h.open[k * (w - 1) + i];
            data.extend(h.heights[k * w + i].to_le_bytes());
            data.extend(f32::from(u8::from(open)).to_le_bytes());
        }
    }
    Image::new(
        Extent3d {
            width: h.width,
            height: h.depth,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rg32Float,
        RenderAssetUsages::RENDER_WORLD,
    )
}

pub(crate) fn start(
    mut commands: Commands,
    added: Query<(Entity, &TerrainLod), Without<Drawn>>,
    mut images: ResMut<Assets<Image>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut materials: ResMut<Assets<TerrainLodMaterial>>,
    variation: Res<super::TerrainVariation>,
) {
    for (entity, lod) in &added {
        let h = &lod.heights;
        let ranges = Ranges::new(h, lod.detail);
        // Without a splat map the shader reads none of these.
        let mut splat = lod.splat.clone().unwrap_or_else(|| {
            let mut blank = |kind| images.add(layers([1, 1, 2], &[255; 8], kind));
            TerrainSplat {
                params: SplatParams {
                    grid: Vec2::ONE,
                    spacing: 1.,
                    count: 0,
                    tiles: [Vec4::ONE; 9],
                    uv_meters: Vec2::ONE,
                    variation: Vec4::ZERO,
                },
                base: blank(Kind::Color),
                normal: blank(Kind::Data),
                metal_rough: blank(Kind::Data),
                weights: blank(Kind::Weights),
            }
        });
        splat.params.variation = variation.packed();
        let material = materials.add(ExtendedMaterial {
            base: StandardMaterial {
                // Only a masked material runs a fragment in the depth and shadow passes, where
                // open cells are skipped.
                alpha_mode: if h.open.contains(&true) {
                    AlphaMode::Mask(0.5)
                } else {
                    lod.surface.alpha_mode
                },
                ..lod.surface.clone()
            },
            extension: LodHeights {
                params: LodParams {
                    world_from_terrain: Mat4::IDENTITY,
                    terrain_from_world: Mat4::IDENTITY,
                    eye: Vec3::ZERO,
                    spacing: h.spacing,
                    origin: Vec2::from(h.origin),
                    reach_cells: ranges.reach[0] / h.spacing,
                    morph: ranges.start,
                    uv_meters: lod.uv_meters,
                },
                heights: images.add(texture(h)),
                splat: splat.params,
                base: splat.base,
                normal: splat.normal,
                metal_rough: splat.metal_rough,
                weights: splat.weights,
            },
        });
        commands.entity(entity).insert(Drawn {
            pyramid: Pyramid::new(h),
            ranges,
            material,
            grids: [meshes.add(grid(CELLS)), meshes.add(grid(CELLS / 2))],
            patches: Vec::new(),
            eye: None,
            frame: None,
        });
    }
}

/// Picks the patches for the active camera and places an entity on each.
pub(crate) fn update(
    mut commands: Commands,
    mut terrains: Query<(Entity, &TerrainLod, &mut Drawn, &GlobalTransform)>,
    cameras: Query<(&Camera, &GlobalTransform, Has<TerrainLodCamera>), With<Camera3d>>,
    mut materials: ResMut<Assets<TerrainLodMaterial>>,
) {
    let active = || cameras.iter().filter(|(camera, ..)| camera.is_active);
    let Some(camera) = active()
        .find(|(.., marked)| *marked)
        .or_else(|| active().next())
        .map(|(_, at, _)| at.translation())
    else {
        return;
    };
    for (entity, lod, mut drawn, at) in &mut terrains {
        let frame = at.to_matrix();
        let eye = frame.inverse().transform_point3(camera);
        // Any move picks again, so a frame's patches depend on its camera alone, not on the
        // frames drawn before it.
        if drawn.eye == Some(eye) && drawn.frame == Some(frame) {
            continue;
        }
        drawn.eye = Some(eye);
        drawn.frame = Some(frame);
        if let Some(mut material) = materials.get_mut(&drawn.material) {
            let params = &mut material.extension.params;
            params.eye = eye;
            params.world_from_terrain = frame;
            params.terrain_from_world = frame.inverse();
        }
        let patches = select(&lod.heights, &drawn.pyramid, &drawn.ranges, eye.to_array());
        while drawn.patches.len() < patches.len() {
            let patch = commands.spawn((ChildOf(entity), NoAutoAabb, LodPatch)).id();
            drawn.patches.push(patch);
        }
        for (i, &child) in drawn.patches.iter().enumerate() {
            let Some(p) = patches.get(i) else {
                commands.entity(child).insert(Visibility::Hidden);
                continue;
            };
            let cell = p.size / CELLS as f32;
            let (cells, corner) = match p.quarter {
                None => (CELLS, p.corner),
                Some(q) => (
                    CELLS / 2,
                    [
                        p.corner[0] + f32::from(q & 1) * p.size / 2.,
                        p.corner[1] + f32::from(q >> 1) * p.size / 2.,
                    ],
                ),
            };
            let half = cells as f32 / 2.;
            let (low, high) = p.bounds;
            let place =
                Transform::from_xyz(corner[0], 0., corner[1]).with_scale(Vec3::new(cell, 1., cell));
            commands.entity(child).insert((
                Mesh3d(drawn.grids[usize::from(p.quarter.is_some())].clone()),
                MeshMaterial3d(drawn.material.clone()),
                place,
                // Transforms have propagated this frame already.
                *at * place,
                Aabb {
                    center: Vec3::new(half, (low + high) / 2., half).into(),
                    half_extents: Vec3::new(half, (high - low) / 2. + 0.05, half).into(),
                },
                Visibility::Inherited,
            ));
        }
    }
}
