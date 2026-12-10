//! A plugin's own icon (`icon` in plugin.json), drawn in Settings. The image
//! is read when its node is spawned; if it is missing or will not decode, the
//! node shows the generic glyph instead.
use super::*;
use bevy::{
    asset::RenderAssetUsages,
    image::{CompressedImageFormats, ImageSampler, ImageType},
    render::render_resource::{Extent3d, TextureDimension, TextureFormat},
};

/// Where an icon comes from: a file of an installed plugin, or the SVG text
/// a preinstalled plugin carries.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Svg(String),
}

pub fn decode(source: &Source, size: u32) -> Option<Image> {
    let (bytes, svg) = match source {
        Source::File(path) => (
            std::fs::read(path).ok()?,
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("svg")),
        ),
        Source::Svg(text) => (text.clone().into_bytes(), true),
    };
    if !svg {
        return Image::from_buffer(
            &bytes,
            ImageType::Extension("png"),
            CompressedImageFormats::NONE,
            true,
            ImageSampler::linear(),
            RenderAssetUsages::default(),
        )
        .ok();
    }
    // Drawn at twice the size so it stays sharp on dense screens.
    let side = size * 2;
    let tree = resvg::usvg::Tree::from_data(&bytes, &resvg::usvg::Options::default()).ok()?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(side, side)?;
    let (w, h) = (tree.size().width(), tree.size().height());
    if w <= 0. || h <= 0. {
        return None;
    }
    let scale = (side as f32 / w).min(side as f32 / h);
    let transform = resvg::tiny_skia::Transform::from_translate(
        (side as f32 - w * scale) / 2.,
        (side as f32 - h * scale) / 2.,
    )
    .pre_scale(scale, scale);
    resvg::render(&tree, transform, &mut pixmap.as_mut());
    let data = pixmap
        .pixels()
        .iter()
        .flat_map(|p| {
            let c = p.demultiply();
            [c.red(), c.green(), c.blue(), c.alpha()]
        })
        .collect();
    Some(Image::new(
        Extent3d {
            width: side,
            height: side,
            depth_or_array_layers: 1,
        },
        TextureDimension::D2,
        data,
        TextureFormat::Rgba8UnormSrgb,
        RenderAssetUsages::default(),
    ))
}
