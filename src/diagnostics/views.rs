//! Headless diagnostic views of the same geometry used by Mapper's other senses.
use super::{SurfaceSource, surfaces::Geometry};
use scene_raster::{DiagnosticTriangle, DiagnosticView, render_diagnostic};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct ViewColor<'a> {
    pub entity_id: &'a str,
    pub color: [u8; 4],
}

pub fn view<'a>(
    geometry: &Geometry<'a>,
    camera: DiagnosticView,
    width: usize,
    height: usize,
) -> Result<(Vec<u8>, Vec<ViewColor<'a>>), String> {
    if !(64..=1024).contains(&width) || !(64..=1024).contains(&height) {
        return Err("width and height must be between 64 and 1024 pixels".into());
    }
    let total: usize = geometry
        .surfaces
        .iter()
        .map(|surface| surface.mesh.indices.len() / 3)
        .sum();
    if total > 500_000 {
        return Err("view has more than 500000 triangles; restrict entity_ids".into());
    }
    let mut triangles = Vec::with_capacity(total);
    let mut colors = Vec::with_capacity(geometry.surfaces.len());
    for surface in &geometry.surfaces {
        let color = match surface.source {
            SurfaceSource::BoxCollider
            | SurfaceSource::SphereCollider
            | SurfaceSource::CapsuleCollider => [217, 142, 74, 255],
            _ => surface
                .mesh
                .material
                .as_deref()
                .and_then(hex_color)
                .unwrap_or_else(|| palette(surface.id)),
        };
        let start = triangles.len();
        triangles.extend(
            surface
                .triangles()
                .map(|vertices| DiagnosticTriangle { vertices, color }),
        );
        if triangles.len() > start {
            colors.push(ViewColor {
                entity_id: surface.id,
                color,
            });
        }
    }
    let canvas = render_diagnostic(&triangles, camera, width, height)?;
    Ok((canvas.to_png()?, colors))
}

fn hex_color(value: &str) -> Option<[u8; 4]> {
    let text = value.strip_prefix('#')?;
    if text.len() != 6 || !text.is_ascii() {
        return None;
    }
    let [red, green, blue] =
        [0, 2, 4].map(|start| u8::from_str_radix(&text[start..start + 2], 16).ok());
    Some([red?, green?, blue?, 255])
}

fn palette(id: &str) -> [u8; 4] {
    const COLORS: [[u8; 4]; 8] = [
        [176, 190, 200, 255],
        [115, 151, 172, 255],
        [140, 169, 136, 255],
        [183, 154, 123, 255],
        [171, 155, 195, 255],
        [168, 182, 148, 255],
        [114, 166, 165, 255],
        [190, 153, 148, 255],
    ];
    let hash = id.bytes().fold(2_166_136_261_u32, |hash, byte| {
        (hash ^ u32::from(byte)).wrapping_mul(16_777_619)
    });
    COLORS[hash as usize % COLORS.len()]
}
