//! The layered-surface material on the GPU: tiling materials under a recipe of layers.
use super::{Kind, Layer};
use crate::surface::*;
use bevy::{
    asset::{AssetPath, embedded_path},
    pbr::{ExtendedMaterial, MaterialExtension},
    prelude::*,
    render::render_resource::{AsBindGroup, ShaderType},
    shader::ShaderRef,
};

pub type LayeredMaterial = ExtendedMaterial<StandardMaterial, LayeredSurface>;

// Bindless, so the material's textures and samplers sit in binding arrays: as plain bindings,
// with the standard material's own, they pass Metal's 16 samplers per shader stage. The index
// table's order is the shader's `*Indices` struct.
#[derive(Asset, AsBindGroup, Reflect, Debug, Clone)]
#[data(50, Params, binding_array(101))]
#[bindless(index_table(range(50..56), binding(100)))]
pub struct LayeredSurface {
    params: Params,
    #[texture(51, dimension = "2d_array")]
    #[sampler(52)]
    base: Handle<Image>,
    #[texture(53, dimension = "2d_array")]
    normal: Handle<Image>,
    #[texture(54, dimension = "2d_array")]
    metal_rough: Handle<Image>,
    #[texture(55)]
    noise: Handle<Image>,
}

impl From<&LayeredSurface> for Params {
    fn from(surface: &LayeredSurface) -> Self {
        surface.params.clone()
    }
}

#[derive(ShaderType, Reflect, Debug, Clone, Copy, Default)]
struct GpuMark {
    rect: Vec4,
    repeats: Vec4,
    color: Vec4,
    look: Vec4,
    more: Vec4,
}

#[derive(ShaderType, Reflect, Debug, Clone, Copy, Default)]
struct GpuTrack {
    // at, half, grime, polish
    band: Vec4,
    // sink, rut, scuff, mottle
    look: Vec4,
}

#[derive(ShaderType, Reflect, Debug, Clone, Copy, Default)]
struct GpuPath {
    // a, b
    ends: Vec4,
    // half, grime, polish, sink
    band: Vec4,
    // rut, scuff, mottle, unused
    look: Vec4,
}

#[derive(ShaderType, Reflect, Debug, Clone)]
struct Params {
    shape: Vec4,
    state: Vec4,
    tiles: Vec4,
    tracks: [GpuTrack; TRACKS],
    paths: [GpuPath; PATHS],
    seed: u32,
    feather: Vec2,
    clear: f32,
    marks: [GpuMark; MARKS],
}

impl LayeredSurface {
    /// `slots` are the recipe's materials, square and all `size` texels a
    /// side. `add` stores each texture, so a caller can share them between
    /// surfaces: they are the only pixels a layered surface uses.
    pub fn new(
        recipe: &Recipe,
        size: u32,
        slots: &[Layer],
        mut add: impl FnMut([u32; 3], &[u8], Kind) -> Handle<Image>,
    ) -> Self {
        let mut marks = [GpuMark::default(); MARKS];
        for (to, mark) in marks.iter_mut().zip(&recipe.marks) {
            *to = GpuMark {
                rect: mark.rect.into(),
                repeats: mark.repeat.into(),
                color: mark.color.into(),
                look: Vec4::new(
                    mark.kind as f32,
                    mark.height,
                    mark.roughness,
                    mark.slot as f32,
                ),
                more: Vec4::new(
                    mark.metallic,
                    mark.slant,
                    f32::from(u8::from(mark.wears)),
                    0.,
                ),
            };
        }
        let mut tracks = [GpuTrack::default(); TRACKS];
        for (to, t) in tracks.iter_mut().zip(&recipe.tracks) {
            *to = GpuTrack {
                band: Vec4::new(t.at, t.half, t.grime, t.polish),
                look: Vec4::new(t.sink, t.rut, t.scuff, t.mottle),
            };
        }
        let mut paths = [GpuPath::default(); PATHS];
        for (to, w) in paths.iter_mut().zip(&recipe.paths) {
            *to = GpuPath {
                ends: Vec4::new(w.a[0], w.a[1], w.b[0], w.b[1]),
                band: Vec4::new(w.half, w.grime, w.polish, w.sink),
                look: Vec4::new(w.rut, w.scuff, w.mottle, 0.),
            };
        }
        let mut tiles = Vec4::ONE;
        for (i, slot) in slots.iter().take(SLOTS).enumerate() {
            tiles[i] = slot.tile_m;
        }
        let bytes = (size * size * 4) as usize * SLOTS;
        let mut stack = |maps: Vec<&[u8]>, kind| {
            let mut all = maps.concat();
            all.resize(bytes, 0);
            add([size, size, SLOTS as u32], &all, kind)
        };
        LayeredSurface {
            params: Params {
                shape: Vec4::new(
                    recipe.width,
                    recipe.age,
                    recipe.grain,
                    recipe.paths.len().min(PATHS) as f32,
                ),
                state: Vec4::new(
                    recipe.wear,
                    f32::from(u8::from(recipe.upright)),
                    recipe.tracks.len().min(TRACKS) as f32,
                    recipe.marks.len().min(MARKS) as f32,
                ),
                tiles,
                tracks,
                paths,
                seed: recipe.seed,
                feather: recipe.feather.into(),
                clear: recipe.clear,
                marks,
            },
            base: stack(slots.iter().map(|l| l.base).collect(), Kind::Color),
            normal: stack(slots.iter().map(|l| l.normal).collect(), Kind::Data),
            metal_rough: stack(slots.iter().map(|l| l.metal_rough).collect(), Kind::Data),
            noise: add([LATTICE, LATTICE, 1], &noise_pixels(), Kind::Data),
        }
    }
}

impl LayeredSurface {
    /// What the base material must use: a feathered or clear surface blends.
    pub fn alpha_mode(&self) -> AlphaMode {
        if self.params.feather.y > self.params.feather.x || self.params.clear > 0. {
            AlphaMode::Blend
        } else {
            AlphaMode::Opaque
        }
    }
}

impl MaterialExtension for LayeredSurface {
    fn fragment_shader() -> ShaderRef {
        AssetPath::from_path_buf(embedded_path!("layered.wesl"))
            .with_source("embedded")
            .into()
    }
    // The same shader writes the G-buffer in deferred rendering.
    fn deferred_fragment_shader() -> ShaderRef {
        Self::fragment_shader()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_fit_a_uniform_buffer() {
        assert!(Params::min_size().get() < 64 * 1024);
    }
}
