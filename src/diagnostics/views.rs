//! Headless diagnostic views of the same geometry used by Mapper's other senses.
use super::{SurfaceSource, surfaces::Geometry};
use crate::{Project, material};
use scene_raster::{DiagnosticTriangle, DiagnosticView, render_diagnostic_with};
use serde::Serialize;
use std::{collections::BTreeSet, path::Path, sync::Arc};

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
    textures: Option<(&Project, &Path)>,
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
    // With textures, authored geometry is redrawn from its per-material
    // parts; everything else keeps its flat color.
    let mut parts = Vec::new();
    let mut replaced = BTreeSet::new();
    if let Some((project, root)) = textures {
        let shown: BTreeSet<&str> = geometry
            .surfaces
            .iter()
            .filter(|s| matches!(s.source, SurfaceSource::MapGeometry))
            .map(|s| s.id)
            .collect();
        let scene = crate::geometry::evaluate(project).map_err(|e| e.to_string())?;
        for mesh in scene.meshes {
            let Some(&id) = shown.get(mesh.entity_id.as_str()) else {
                continue;
            };
            let surface = material::surface(project, &mesh, root)?.map(Arc::new);
            let uvs = material::uvs(project, &mesh, root);
            replaced.insert(id);
            parts.push((id, mesh, uvs, surface));
        }
    }
    let mut shaded: Vec<Option<Shaded>> = Vec::new();
    for (id, mesh, uvs, surface) in &parts {
        let color = mesh
            .material
            .as_deref()
            .and_then(hex_color)
            .unwrap_or_else(|| palette(id));
        for triangle in mesh.indices.chunks_exact(3) {
            let corner = [triangle[0], triangle[1], triangle[2]].map(|i| i as usize);
            triangles.push(DiagnosticTriangle {
                vertices: corner.map(|i| mesh.positions[i]),
                color,
            });
            shaded.push(surface.clone().map(|surface| {
                Shaded::new(
                    corner.map(|i| mesh.positions[i]),
                    corner.map(|i| uvs[i]),
                    surface,
                )
            }));
        }
        if !colors.iter().any(|c: &ViewColor| c.entity_id == *id) {
            colors.push(ViewColor {
                entity_id: id,
                color,
            });
        }
    }
    for surface in &geometry.surfaces {
        if replaced.contains(surface.id) {
            continue;
        }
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
    let canvas = render_diagnostic_with(&triangles, camera, width, height, |number, w, toward| {
        Some(
            shaded
                .get(number)?
                .as_ref()?
                .at(w.map(|v| v as f32), toward.map(|v| v as f32)),
        )
    })?;
    Ok((canvas.to_png()?, colors))
}

type Vector = [f32; 3];

fn dot(a: Vector, b: Vector) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: Vector) -> Vector {
    let length = dot(a, a).sqrt().max(1e-12);
    a.map(|v| v / length)
}

/// A textured triangle and its tangent frame.
struct Shaded {
    uvs: [[f32; 2]; 3],
    surface: Arc<material::Surface>,
    tangent: Vector,
    bitangent: Vector,
    normal: Vector,
}

impl Shaded {
    fn new(p: [Vector; 3], uvs: [[f32; 2]; 3], surface: Arc<material::Surface>) -> Self {
        let a: Vector = std::array::from_fn(|i| p[1][i] - p[0][i]);
        let b: Vector = std::array::from_fn(|i| p[2][i] - p[0][i]);
        let normal = unit([
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ]);
        let (du1, dv1) = (uvs[1][0] - uvs[0][0], uvs[1][1] - uvs[0][1]);
        let (du2, dv2) = (uvs[2][0] - uvs[0][0], uvs[2][1] - uvs[0][1]);
        let flip = (du1 * dv2 - du2 * dv1).signum();
        let tangent = unit(std::array::from_fn(|i| flip * (a[i] * dv2 - b[i] * dv1)));
        // The normal map's +Y points to the top of the texture, against V.
        let bitangent = unit(std::array::from_fn(|i| -flip * (b[i] * du1 - a[i] * du2)));
        Self {
            uvs,
            surface,
            tangent,
            bitangent,
            normal,
        }
    }

    /// Metallic-roughness shading as in glTF (GGX, Smith, Schlick), under a
    /// fixed sun and sky so views compare across maps.
    fn at(&self, w: Vector, toward: Vector) -> [u8; 4] {
        use std::f32::consts::PI;
        const SUN: Vector = [0.3244, 0.8111, 0.4867];
        let uv = std::array::from_fn(|axis| (0..3).map(|c| self.uvs[c][axis] * w[c]).sum());
        let t = self.surface.sample(uv);
        let n = unit(std::array::from_fn(|i| {
            self.tangent[i] * t.normal[0]
                + self.bitangent[i] * t.normal[1]
                + self.normal[i] * t.normal[2]
        }));
        let half = unit(std::array::from_fn(|i| SUN[i] + toward[i]));
        let (nl, nv) = (dot(n, SUN).max(0.), dot(n, toward).abs().max(1e-3));
        let (nh, vh) = (dot(n, half).max(0.), dot(toward, half).max(0.));
        let alpha = t.roughness.clamp(0.045, 1.).powi(2);
        let a2 = alpha * alpha;
        let distribution = a2 / (PI * (nh * nh * (a2 - 1.) + 1.).powi(2));
        let visibility = 0.5
            / (nl * (nv * nv * (1. - a2) + a2).sqrt() + nv * (nl * nl * (1. - a2) + a2).sqrt())
                .max(1e-6);
        let sky = 0.35 + 0.2 * (n[1] * 0.5 + 0.5);
        let color: Vector = std::array::from_fn(|i| {
            let f0 = 0.04 + (t.color[i] - 0.04) * t.metallic;
            let fresnel = f0 + (1. - f0) * (1. - vh).powi(5);
            let diffuse = t.color[i] * (1. - t.metallic) * (1. - fresnel) / PI;
            let sun = (diffuse + distribution * visibility * fresnel) * nl * 2.4;
            let ambient =
                t.color[i] * (1. - t.metallic) * sky + f0 * sky * (1. - t.roughness * 0.7);
            sun + ambient + t.emissive[i]
        });
        let [r, g, b] = color.map(|v| {
            let v = v.clamp(0., 1.);
            let srgb = if v <= 0.003_130_8 {
                v * 12.92
            } else {
                1.055 * v.powf(1. / 2.4) - 0.055
            };
            (srgb * 255. + 0.5) as u8
        });
        [r, g, b, 255]
    }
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
