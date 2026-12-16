//! The Bevy materials and the plugin.
use bevy::{
    asset::{AssetPath, RenderAssetUsages, embedded_asset, embedded_path},
    image::{ImageAddressMode, ImageFilterMode, ImageSampler, ImageSamplerDescriptor},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{
        AsBindGroup, Extent3d, ShaderType, TextureDimension, TextureFormat, TextureViewDescriptor,
        TextureViewDimension,
    },
    shader::ShaderRef,
};

#[path = "cdlod.rs"]
mod cdlod;
#[path = "gltf.rs"]
mod gltf;
#[path = "layered.rs"]
mod layered;
#[path = "loader.rs"]
mod loader;
#[path = "lod.rs"]
mod lod;
#[path = "tangents.rs"]
mod tangents;
pub use cdlod::{LodHeights, LodPatch, TerrainLod, TerrainLodCamera, TerrainLodMaterial};
pub use layered::{LayeredMaterial, LayeredSurface};
pub use lod::{FADE, Lod};

/// The heights files exported beside a scene (`NAME.terrain-N.heights`). A painted terrain in a
/// loaded scene whose corner and extent are one of these draws from it with continuous levels of
/// detail ([`TerrainLod`]), as game terrain usually draws, instead of as its exported mesh: each
/// shadow cascade and view then draws the patches it sees, at the detail their distance needs,
/// where the mesh was drawn whole into every one. The mesh stays, undrawn
/// ([`DrawnFromHeights`]), for ray casts and anything that reads its triangles. Insert the
/// heights before the scene's textures have loaded.
#[derive(Resource, Clone)]
pub struct ExportedHeights {
    pub heights: Vec<std::sync::Arc<crate::heights::Heights>>,
    /// [`TerrainLod::detail`] for the terrains drawn from them.
    pub detail: f32,
}

impl Default for ExportedHeights {
    fn default() -> Self {
        Self {
            heights: Vec::new(),
            detail: 4.,
        }
    }
}

impl ExportedHeights {
    /// The heights whose corner is `corner` and extent `extent`, within half a sample.
    pub fn matching(
        &self,
        corner: Vec2,
        extent: Vec2,
    ) -> Option<std::sync::Arc<crate::heights::Heights>> {
        self.heights
            .iter()
            .find(|h| {
                let near = |a: Vec2, b: Vec2| (a - b).abs().max_element() <= h.spacing * 0.5;
                near(Vec2::from(h.origin), corner) && near(Vec2::from(h.extent()), extent)
            })
            .cloned()
    }
}

/// A painted terrain mesh drawn from its exported heights instead (see [`ExportedHeights`]).
#[derive(Component)]
pub struct DrawnFromHeights;

/// Registers the terrain material and applies it to exported Mapper scenes,
/// and switches their cells between near and far levels by distance.
pub struct MapperTerrainPlugin;

impl Plugin for MapperTerrainPlugin {
    fn build(&self, app: &mut App) {
        embedded_asset!(app, "terrain.wesl");
        embedded_asset!(app, "layered.wesl");
        embedded_asset!(app, "cdlod.wesl");
        embedded_asset!(app, "cdlod_prepass.wesl");
        app.add_plugins((
            MaterialPlugin::<TerrainMaterial>::default(),
            MaterialPlugin::<LayeredMaterial>::default(),
            MaterialPlugin::<TerrainLodMaterial>::default(),
        ))
        .init_resource::<TerrainVariation>()
        .init_resource::<ExportedHeights>()
        // After transforms settle, so patches follow this frame's camera, and before visibility,
        // so new patches are seen the frame they appear.
        .add_systems(
            PostUpdate,
            (cdlod::start, cdlod::update)
                .chain()
                .after(bevy::transform::TransformSystems::Propagate)
                .before(bevy::camera::visibility::VisibilitySystems::VisibilityPropagate),
        )
        .add_systems(
            Update,
            sync_variation.run_if(resource_changed::<TerrainVariation>),
        )
        .add_systems(
            Update,
            (
                gltf::find,
                gltf::apply,
                gltf::find_surfaces,
                gltf::apply_surfaces,
            )
                .chain(),
        )
        .add_systems(
            PostUpdate,
            lod::apply.before(bevy::camera::visibility::VisibilitySystems::CheckVisibility),
        );
    }

    /// Mapper's compressed glbs load through Bevy's glTF loader, set up as
    /// `GltfPlugin` sets up its own.
    fn finish(&self, app: &mut App) {
        use bevy::gltf::{DefaultGltfImageSampler, GltfLoader, extensions::GltfExtensionHandlers};
        use bevy::image::{CompressedImageFormatSupport, CompressedImageFormats};
        let world = app.world();
        let supported_compressed_formats = world
            .get_resource::<CompressedImageFormatSupport>()
            .map_or(CompressedImageFormats::NONE, |r| r.0);
        let default_sampler = world
            .get_resource::<DefaultGltfImageSampler>()
            .map(DefaultGltfImageSampler::get_internal)
            .unwrap_or_else(|| {
                std::sync::Arc::new(std::sync::Mutex::new(ImageSamplerDescriptor::linear()))
            });
        let extensions = world
            .get_resource::<GltfExtensionHandlers>()
            .map(|e| e.0.clone())
            .unwrap_or_default();
        let kept = loader::KeptTextures::default();
        app.insert_resource(kept.clone())
            .add_systems(Last, loader::forget_textures);
        app.register_asset_loader(loader::MapperGlbLoader(
            GltfLoader {
                supported_compressed_formats,
                custom_vertex_attributes: Default::default(),
                default_sampler,
                default_convert_coordinates: Default::default(),
                extensions,
                default_skinned_mesh_bounds_policy: Default::default(),
                default_mesh_compression: bevy::mesh::MeshCompressionArgs::none(),
            },
            kept,
        ));
    }
}

/// One tiling layer: RGBA8 maps of [`SplatMaps::size`] texels a side.
pub struct Layer<'a> {
    /// Meters one repeat covers.
    pub tile_m: f32,
    pub base: &'a [u8],
    pub normal: &'a [u8],
    /// Roughness in green, metalness in blue, as in glTF.
    pub metal_rough: &'a [u8],
}

/// A painted terrain's textures. Layer 0 covers everything; channel `n` of
/// the weight maps blends layer `n + 1` over the ones before it.
pub struct SplatMaps<'a> {
    pub size: u32,
    /// One to nine of them.
    pub layers: Vec<Layer<'a>>,
    /// Height samples across and down, one weight texel each.
    pub grid: [u32; 2],
    pub spacing_m: f32,
    /// One or two RGBA8 maps of `grid` texels, one after the other.
    pub weights: &'a [u8],
}

impl SplatMaps<'_> {
    /// The material extension. `add` stores each texture, which lets a caller
    /// reuse unchanged ones; `uv_meters` is how far one UV unit reaches.
    pub fn extension(
        &self,
        uv_meters: Vec2,
        mut add: impl FnMut([u32; 3], &[u8], Kind) -> Handle<Image>,
    ) -> TerrainSplat {
        // An array view needs two layers to be unambiguous on every GPU.
        let count = self.layers.len().max(2);
        let array = [self.size, self.size, count as u32];
        let bytes = (self.size * self.size * 4) as usize * count;
        let stack = |maps: Vec<&[u8]>| {
            let mut out = maps.concat();
            out.resize(bytes, 0);
            out
        };
        let mut tiles = [Vec4::ONE; 9];
        for (tile, layer) in tiles.iter_mut().zip(&self.layers) {
            tile.x = layer.tile_m;
        }
        let mut weights = self.weights.to_vec();
        weights.resize((self.grid[0] * self.grid[1] * 8) as usize, 0);
        TerrainSplat {
            params: SplatParams {
                grid: Vec2::new(self.grid[0] as f32, self.grid[1] as f32),
                spacing: self.spacing_m,
                count: self.layers.len().min(9) as u32,
                tiles,
                uv_meters,
                variation: Vec4::ZERO,
            },
            base: add(
                array,
                &stack(self.layers.iter().map(|l| l.base).collect()),
                Kind::Color,
            ),
            normal: add(
                array,
                &stack(self.layers.iter().map(|l| l.normal).collect()),
                Kind::Data,
            ),
            metal_rough: add(
                array,
                &stack(self.layers.iter().map(|l| l.metal_rough).collect()),
                Kind::Data,
            ),
            weights: add([self.grid[0], self.grid[1], 2], &weights, Kind::Weights),
        }
    }
}

pub type TerrainMaterial = ExtendedMaterial<StandardMaterial, TerrainSplat>;

/// A painted terrain's splat map, blended on the GPU by `terrain.wesl`.
// Bindless, so the material's textures and samplers sit in binding arrays: as plain bindings,
// with the standard material's own, they pass Metal's 16 samplers per shader stage. The index
// table's order is the shader's `*Indices` struct.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[data(50, SplatParams, binding_array(101))]
#[bindless(index_table(range(50..56), binding(100)))]
pub struct TerrainSplat {
    params: SplatParams,
    #[texture(51, dimension = "2d_array")]
    #[sampler(52)]
    base: Handle<Image>,
    #[texture(53, dimension = "2d_array")]
    normal: Handle<Image>,
    #[texture(54, dimension = "2d_array")]
    metal_rough: Handle<Image>,
    /// Read with `base`'s sampler.
    #[texture(55, dimension = "2d_array")]
    weights: Handle<Image>,
}

impl From<&TerrainSplat> for SplatParams {
    fn from(splat: &TerrainSplat) -> Self {
        splat.params.clone()
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Default)]
pub(crate) struct SplatParams {
    grid: Vec2,
    spacing: f32,
    count: u32,
    /// Meters per repeat of each layer, in x.
    tiles: [Vec4; 9],
    /// Meters one UV unit covers.
    uv_meters: Vec2,
    /// [`TerrainVariation`]: amount, scale in meters; zero amount draws none.
    pub(crate) variation: Vec4,
}

/// Broad color drift across painted terrain, so a slope reads as patches of
/// drier and greener ground from far off rather than one flat color: each
/// layer's color is scaled up or down (and warmed or cooled) by world-space
/// noise a few hundred meters across. Insert it as a resource; the default,
/// `amount` 0, draws none.
#[derive(Resource, Clone, Copy, Debug, PartialEq)]
pub struct TerrainVariation {
    /// How far brightness and warmth swing, 0 to 1. Around 0.25 reads at a
    /// distance without blotching close up.
    pub amount: f32,
    /// Meters across the broadest patches; finer octaves are a third and a
    /// ninth of it.
    pub scale_m: f32,
}

impl Default for TerrainVariation {
    fn default() -> Self {
        Self {
            amount: 0.0,
            scale_m: 240.0,
        }
    }
}

impl TerrainVariation {
    pub(crate) fn packed(&self) -> Vec4 {
        Vec4::new(self.amount, self.scale_m.max(1.0), 0.0, 0.0)
    }
}

/// Carries a changed [`TerrainVariation`] into every terrain drawn so far.
fn sync_variation(
    variation: Res<TerrainVariation>,
    mut splats: ResMut<Assets<TerrainMaterial>>,
    mut lods: ResMut<Assets<TerrainLodMaterial>>,
) {
    let packed = variation.packed();
    for (_, m) in splats.iter_mut() {
        m.extension.params.variation = packed;
    }
    for (_, m) in lods.iter_mut() {
        m.extension.splat.variation = packed;
    }
}

impl MaterialExtension for TerrainSplat {
    fn fragment_shader() -> ShaderRef {
        AssetPath::from_path_buf(embedded_path!("terrain.wesl"))
            .with_source("embedded")
            .into()
    }
    // The same shader writes the G-buffer in deferred rendering.
    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    /// sRGB-encoded color.
    Color,
    /// Normals, roughness and metalness.
    Data,
    /// Splat coverage: one level, clamped at the terrain's edge.
    Weights,
}

/// Every mip level of one layer, each a box filter of the one above. Color is
/// averaged as light, not as encoded bytes.
fn mips(width: u32, height: u32, pixels: &[u8], color: bool) -> (Vec<u8>, u32) {
    let linear: [f32; 256] = std::array::from_fn(|v| {
        let v = v as f32 / 255.;
        if color { Srgba::gamma_function(v) } else { v }
    });
    let encode = |v: f32| {
        let v = if color {
            Srgba::gamma_function_inverse(v)
        } else {
            v
        };
        (v * 255. + 0.5) as u8
    };
    let (mut out, mut levels) = (pixels.to_vec(), 1);
    let (mut w, mut h, mut from) = (width as usize, height as usize, 0);
    while w > 1 || h > 1 {
        let (next_w, next_h) = ((w / 2).max(1), (h / 2).max(1));
        let next = out.len();
        for y in 0..next_h {
            for x in 0..next_w {
                for channel in 0..4 {
                    let mut sum = 0.;
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        let i = ((y * 2 + dy).min(h - 1) * w + (x * 2 + dx).min(w - 1)) * 4;
                        let byte = out[from + i + channel];
                        sum += if channel == 3 {
                            f32::from(byte) / 255.
                        } else {
                            linear[usize::from(byte)]
                        };
                    }
                    out.push(if channel == 3 {
                        (sum / 4. * 255. + 0.5) as u8
                    } else {
                        encode(sum / 4.)
                    });
                }
            }
        }
        (w, h, from, levels) = (next_w, next_h, next, levels + 1);
    }
    (out, levels)
}

/// A texture from RGBA8 `layers` of one size packed after each other, with
/// mip levels and the matching sampler. Two or more layers make an array.
pub fn texture([width, height, layers]: [u32; 3], pixels: &[u8], kind: Kind) -> Image {
    let mut data = Vec::new();
    let mut levels = 1;
    let key = (kind != Kind::Weights).then(|| {
        let shape: Vec<u8> = [width, height, layers, kind as u32]
            .iter()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        crate::cache::key(&[b"mips 1", &shape, pixels])
    });
    if let Some(kept) = key
        .as_deref()
        .and_then(|key| crate::cache::get("mips", key, None))
    {
        levels = kept[0] as u32;
        data = kept[1..].to_vec();
    } else {
        let layer_bytes = (width * height * 4) as usize;
        let chains: Vec<(Vec<u8>, u32)> = std::thread::scope(|scope| {
            let jobs: Vec<_> = pixels
                .chunks_exact(layer_bytes)
                .map(|layer| {
                    scope.spawn(move || {
                        if kind == Kind::Weights {
                            (layer.to_vec(), 1)
                        } else {
                            mips(width, height, layer, kind == Kind::Color)
                        }
                    })
                })
                .collect();
            jobs.into_iter()
                .map(|j| j.join().expect("mip thread"))
                .collect()
        });
        for (chain, count) in chains {
            data.extend(chain);
            levels = count;
        }
        if let Some(key) = &key {
            let mut kept = vec![levels as u8];
            kept.extend_from_slice(&data);
            crate::cache::put("mips", key, &kept);
        }
    }
    let mut image = Image::new_uninit(
        Extent3d {
            width,
            height,
            depth_or_array_layers: layers,
        },
        TextureDimension::D2,
        if kind == Kind::Color {
            TextureFormat::Rgba8UnormSrgb
        } else {
            TextureFormat::Rgba8Unorm
        },
        RenderAssetUsages::default(),
    );
    image.texture_descriptor.mip_level_count = levels;
    image.data = Some(data);
    if layers > 1 {
        image.texture_view_descriptor = Some(TextureViewDescriptor {
            dimension: Some(TextureViewDimension::D2Array),
            ..default()
        });
    }
    image.sampler = ImageSampler::Descriptor(if kind == Kind::Weights {
        ImageSamplerDescriptor::linear()
    } else {
        repeating()
    });
    image
}

/// One array texture from block-compressed layer images (an export's KTX2 files), each with its
/// own mips, as they are. Short of `layers`, the rest are zero.
pub(crate) fn compressed_array(images: &[&Image], layers: usize, kind: Kind) -> Option<Image> {
    use bevy::render::render_resource::TextureDataOrder;
    let first = images.first()?;
    let shape = &first.texture_descriptor;
    let mut data = Vec::new();
    for image in images {
        let d = &image.texture_descriptor;
        if d.size != shape.size || d.mip_level_count != shape.mip_level_count {
            return None;
        }
        data.extend_from_slice(image.data.as_ref()?);
    }
    let each = data.len() / images.len();
    data.resize(each * layers, 0);
    let mut out = Image::new_uninit(
        Extent3d {
            depth_or_array_layers: layers as u32,
            ..shape.size
        },
        TextureDimension::D2,
        if kind == Kind::Color {
            TextureFormat::Bc7RgbaUnormSrgb
        } else {
            TextureFormat::Bc7RgbaUnorm
        },
        RenderAssetUsages::default(),
    );
    out.texture_descriptor.mip_level_count = shape.mip_level_count;
    // A single layer's mips are the same in either order; several are one after another.
    out.data_order = TextureDataOrder::LayerMajor;
    out.data = Some(data);
    out.texture_view_descriptor = Some(TextureViewDescriptor {
        dimension: Some(TextureViewDimension::D2Array),
        ..default()
    });
    out.sampler = ImageSampler::Descriptor(repeating());
    Some(out)
}

/// The base, normal and roughness arrays of `maps` layers when their images are block-compressed
/// (three images a layer, in that order), else none.
pub(crate) fn compressed_arrays(
    images: &Assets<Image>,
    maps: &[Handle<Image>],
    layers: usize,
) -> Option<[Image; 3]> {
    let loaded = maps
        .iter()
        .map(|h| images.get(h))
        .collect::<Option<Vec<_>>>()?;
    if !loaded.first()?.texture_descriptor.format.is_compressed() {
        return None;
    }
    let of = |which: usize, kind| {
        let one: Vec<&Image> = loaded.iter().skip(which).step_by(3).copied().collect();
        compressed_array(&one, layers, kind)
    };
    Some([of(0, Kind::Color)?, of(1, Kind::Data)?, of(2, Kind::Data)?])
}

/// Textures tile across faces rather than stretching their edge pixels, with
/// trilinear and anisotropic filtering at a distance.
pub fn repeating() -> ImageSamplerDescriptor {
    ImageSamplerDescriptor {
        address_mode_u: ImageAddressMode::Repeat,
        address_mode_v: ImageAddressMode::Repeat,
        mag_filter: ImageFilterMode::Linear,
        min_filter: ImageFilterMode::Linear,
        mipmap_filter: ImageFilterMode::Linear,
        anisotropy_clamp: 16,
        ..default()
    }
}
