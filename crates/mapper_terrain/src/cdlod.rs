//! Drawing a terrain from its exported heights with continuous levels of
//! detail (see [`crate::heights`]): one shared grid mesh, an entity per
//! patch the camera needs, and `cdlod.wesl` lifting and morphing each vertex
//! from the height texture.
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

/// A terrain drawn from Mapper's exported heights (`NAME.terrain-N.heights`)
/// with continuous levels of detail: dense by the active camera, coarse far
/// from it, morphing between them so nothing pops or cracks. Open cells
/// (tunnel mouths) are not drawn. Heights are in world space: leave the
/// entity's transform at its default.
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
            detail: 4.,
        }
    }
}

pub type TerrainLodMaterial = ExtendedMaterial<StandardMaterial, LodHeights>;

/// The height texture and where the camera is, read by `cdlod.wesl`.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
pub struct LodHeights {
    #[uniform(100)]
    params: LodParams,
    /// Height in red; green is 1 where the cell from this sample is open.
    #[texture(101, sample_type = "float", filterable = false)]
    heights: Handle<Image>,
}

#[derive(ShaderType, Reflect, Debug, Clone)]
struct LodParams {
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
    fn deferred_vertex_shader() -> ShaderRef {
        shader("cdlod_prepass.wesl")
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
    eye: Option<Vec3>,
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
    Mesh::new(
        PrimitiveTopology::TriangleList,
        RenderAssetUsages::RENDER_WORLD,
    )
    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, positions.clone())
    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0., 1., 0.]; positions.len()])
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
) {
    for (entity, lod) in &added {
        let h = &lod.heights;
        let ranges = Ranges::new(h, lod.detail);
        let material = materials.add(ExtendedMaterial {
            base: lod.surface.clone(),
            extension: LodHeights {
                params: LodParams {
                    eye: Vec3::ZERO,
                    spacing: h.spacing,
                    origin: Vec2::from(h.origin),
                    reach_cells: ranges.reach[0] / h.spacing,
                    morph: ranges.start,
                    uv_meters: lod.uv_meters,
                },
                heights: images.add(texture(h)),
            },
        });
        commands.entity(entity).insert(Drawn {
            pyramid: Pyramid::new(h),
            ranges,
            material,
            grids: [meshes.add(grid(CELLS)), meshes.add(grid(CELLS / 2))],
            patches: Vec::new(),
            eye: None,
        });
    }
}

/// Picks the patches for the active camera and places an entity on each.
pub(crate) fn update(
    mut commands: Commands,
    mut terrains: Query<(Entity, &TerrainLod, &mut Drawn)>,
    cameras: Query<(&Camera, &GlobalTransform), With<Camera3d>>,
    mut materials: ResMut<Assets<TerrainLodMaterial>>,
) {
    let Some(eye) = cameras
        .iter()
        .find(|(camera, _)| camera.is_active)
        .map(|(_, at)| at.translation())
    else {
        return;
    };
    for (entity, lod, mut drawn) in &mut terrains {
        if drawn
            .eye
            .is_some_and(|last| last.distance(eye) < lod.heights.spacing * 0.25)
        {
            continue;
        }
        drawn.eye = Some(eye);
        if let Some(mut material) = materials.get_mut(&drawn.material) {
            material.extension.params.eye = eye;
        }
        let patches = select(&lod.heights, &drawn.pyramid, &drawn.ranges, eye.to_array());
        while drawn.patches.len() < patches.len() {
            let patch = commands.spawn((ChildOf(entity), NoAutoAabb)).id();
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
            commands.entity(child).insert((
                Mesh3d(drawn.grids[usize::from(p.quarter.is_some())].clone()),
                MeshMaterial3d(drawn.material.clone()),
                Transform::from_xyz(corner[0], 0., corner[1]).with_scale(Vec3::new(cell, 1., cell)),
                Aabb {
                    center: Vec3::new(half, (low + high) / 2., half).into(),
                    half_extents: Vec3::new(half, (high - low) / 2. + 0.05, half).into(),
                },
                Visibility::Inherited,
            ));
        }
    }
}
