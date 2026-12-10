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
/// a built-in plugin carries.
#[derive(Clone)]
pub enum Source {
    File(PathBuf),
    Svg(String),
}

/// The icon to show in this node; replaced by the image or the fallback.
#[derive(Component)]
pub struct PluginIcon(pub Option<Source>);

/// A square for a plugin's icon, `size` points wide.
pub fn spawn(parent: &mut ChildSpawnerCommands, file: Option<Source>, size: f32) {
    parent.spawn((
        PluginIcon(file),
        Node {
            width: px(size),
            height: px(size),
            flex_shrink: 0.,
            ..default()
        },
        Pickable::IGNORE,
    ));
}

/// Fills each new icon node with its image or the generic glyph.
pub fn load(
    mut commands: Commands,
    mut images: ResMut<Assets<Image>>,
    nodes: Query<(Entity, &PluginIcon, &Node), Added<PluginIcon>>,
) {
    for (entity, icon, node) in &nodes {
        let size = match node.width {
            Val::Px(w) => w as u32,
            _ => 32,
        };
        let image = icon
            .0
            .as_ref()
            .and_then(|source| decode(source, size))
            .map(|image| images.add(image));
        let mut node = commands.entity(entity);
        node.remove::<PluginIcon>();
        match image {
            Some(handle) => {
                node.insert(ImageNode::new(handle));
            }
            None => {
                node.with_children(|glyph| {
                    glyph.spawn((PendingIcon(ds::Icon::Part), ds::Ink::Icon));
                });
            }
        }
    }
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
