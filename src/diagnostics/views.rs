//! Headless diagnostic views of the same geometry used by Mapper's other senses.
use super::{SurfaceSource, linked, surfaces::Geometry};
use crate::{Project, material};
use scene_raster::{
    DiagnosticTriangle, DiagnosticView, PerspectiveCamera, render_diagnostic_with,
    render_perspective,
};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
    sync::Arc,
};

#[derive(Debug, Serialize)]
pub struct ViewColor<'a> {
    pub entity_id: &'a str,
    pub color: [u8; 4],
}

/// Where a view is seen from.
#[derive(Debug, Clone, Copy)]
pub enum Camera {
    /// Orthographic, framing everything drawn.
    Framed(DiagnosticView),
    Perspective(PerspectiveCamera),
}

/// A plane that cuts the scene open: nothing past it is drawn, so a roof can
/// come off to show the rooms below.
#[derive(Debug, Clone, Copy)]
pub struct Cut {
    /// 0, 1 or 2 for x, y or z.
    pub axis: usize,
    pub at: f32,
    /// Keep what lies below `at` along the axis, else what lies above it.
    pub keep_below: bool,
}

/// A triangle and the extra values at its corners.
type Clipped<const N: usize> = ([[f32; 3]; 3], [[f32; N]; 3]);

impl Cut {
    fn side(&self, p: [f32; 3]) -> f32 {
        if self.keep_below {
            self.at - p[self.axis]
        } else {
            p[self.axis] - self.at
        }
    }

    /// The part of a triangle on the kept side, as whole triangles with the
    /// extra per-corner values `extra` carried to the new corners.
    fn clip<const N: usize>(
        &self,
        corners: [[f32; 3]; 3],
        extra: [[f32; N]; 3],
    ) -> Vec<Clipped<N>> {
        let mut polygon: Vec<([f32; 3], [f32; N])> = corners.into_iter().zip(extra).collect();
        let mut kept = Vec::with_capacity(4);
        for i in 0..polygon.len() {
            let (a, b) = (polygon[i], polygon[(i + 1) % polygon.len()]);
            let (da, db) = (self.side(a.0), self.side(b.0));
            if da >= 0. {
                kept.push(a);
            }
            if (da >= 0.) != (db >= 0.) {
                let t = da / (da - db);
                kept.push((
                    std::array::from_fn(|k| a.0[k] + (b.0[k] - a.0[k]) * t),
                    std::array::from_fn(|k| a.1[k] + (b.1[k] - a.1[k]) * t),
                ));
            }
        }
        polygon = kept;
        (1..polygon.len().saturating_sub(1))
            .map(|i| {
                let fan = [polygon[0], polygon[i], polygon[i + 1]];
                (fan.map(|c| c.0), fan.map(|c| c.1))
            })
            .collect()
    }
}

/// The light a view is drawn under.
#[derive(Debug, Clone, Copy)]
pub struct Lighting {
    /// Unit direction toward the sun.
    pub sun: [f32; 3],
    /// Linear color of the sunlight.
    pub color: [f32; 3],
    /// Sky color overhead and at the horizon, sRGB, for perspective views.
    pub sky: [[u8; 3]; 2],
}

impl Default for Lighting {
    /// A fixed sun and a plain backdrop, so views compare across maps.
    fn default() -> Self {
        Self {
            sun: [0.3244, 0.8111, 0.4867],
            color: [1.; 3],
            sky: [[34, 41, 45]; 2],
        }
    }
}

impl Lighting {
    /// The map's own sun and sky. An approximation: no shadows or scattering.
    pub fn of(project: &Project) -> Self {
        let mut light = Self::default();
        let sun =
            crate::SunPath::target(&project.entities).and_then(|id| project.entities.get(&id));
        if let Some(sun) = sun {
            // A directional light shines along its -Z.
            let [x, y, z] = sun.transform.rotation;
            let _ = z; // Roll does not turn the beam.
            let (a, b) = (x.sin_cos(), y.sin_cos());
            light.sun = unit([b.0, -a.0 * b.1, a.1 * b.1]);
            if let crate::EntityKind::Light { color, .. } = sun.kind {
                light.color = color.map(|v| v.powf(2.2));
            }
        }
        let byte = |v: f32| (v.clamp(0., 1.) * 255.) as u8;
        light.sky = match &project.world.atmosphere {
            Some(air) => {
                let gas = air
                    .air
                    .clone()
                    .unwrap_or_else(|| crate::Air::preset(air.planet))
                    .gas_color;
                let day = (light.sun[1] * 3. + 0.25).clamp(0.04, 1.);
                [
                    std::array::from_fn(|i| byte(gas[i] * 0.8 * day)),
                    std::array::from_fn(|i| byte((gas[i] * 0.35 + 0.62) * day)),
                ]
            }
            None => [project.world.clear_color.map(byte); 2],
        };
        light
    }
}

/// Most triangles one picture draws.
pub const MOST_TRIANGLES: usize = 12_000_000;

pub fn view<'a>(
    geometry: &Geometry<'a>,
    camera: Camera,
    lighting: Lighting,
    width: usize,
    height: usize,
    textures: Option<(&Project, &Path)>,
    // Draw linked models in their own colors instead of identifying ones.
    models: Option<(&Project, &Path)>,
    cut: Option<Cut>,
) -> Result<(Vec<u8>, Vec<ViewColor<'a>>), String> {
    if !(64..=2048).contains(&width) || !(64..=2048).contains(&height) {
        return Err("width and height must be between 64 and 2048 pixels".into());
    }
    let total: usize = geometry
        .surfaces
        .iter()
        .map(|surface| surface.mesh.indices.len() / 3)
        .sum();
    if total > MOST_TRIANGLES {
        return Err(format!(
            "view has {total} triangles, more than {MOST_TRIANGLES}; restrict it by kinds, groups or entity_ids"
        ));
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
        for triangle in mesh.indices.as_chunks::<3>().0 {
            let corner = [triangle[0], triangle[1], triangle[2]].map(|i| i as usize);
            let whole = [(corner.map(|i| mesh.positions[i]), corner.map(|i| uvs[i]))];
            let pieces = match cut {
                Some(cut) => cut.clip(whole[0].0, whole[0].1),
                None => whole.into(),
            };
            for (vertices, uv) in pieces {
                triangles.push(DiagnosticTriangle { vertices, color });
                shaded.push(
                    surface
                        .clone()
                        .map(|surface| Shaded::new(vertices, uv, surface)),
                );
            }
        }
        if !colors.iter().any(|c: &ViewColor| c.entity_id == *id) {
            colors.push(ViewColor {
                entity_id: id,
                color,
            });
        }
    }
    let mut images = linked::Images::new();
    // Linked triangles' own colors, by triangle number.
    let mut painted = BTreeMap::new();
    for surface in &geometry.surfaces {
        // A textured owner redraws its own geometry, not the models a
        // generator placed under its ID.
        if matches!(surface.source, SurfaceSource::MapGeometry) && replaced.contains(surface.id) {
            continue;
        }
        let paint = match (models, &surface.source) {
            (Some((project, root)), SurfaceSource::LinkedGeometry) => {
                let entity = surface
                    .linked
                    .as_ref()
                    .or_else(|| project.entities.get(surface.id));
                match entity.map(|e| (e, &e.kind)) {
                    Some((entity, crate::EntityKind::LinkedProp { asset, .. })) => {
                        linked::load_linked_paint(entity, root, asset, &mut images)?
                    }
                    _ => Vec::new(),
                }
            }
            _ => Vec::new(),
        };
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
        let has_paint = !paint.is_empty();
        if !has_paint {
            for vertices in surface.triangles() {
                match cut {
                    Some(cut) => triangles.extend(
                        cut.clip(vertices, [[]; 3])
                            .into_iter()
                            .map(|(vertices, _)| DiagnosticTriangle { vertices, color }),
                    ),
                    None => triangles.push(DiagnosticTriangle { vertices, color }),
                }
            }
        } else {
            // Painted triangles keep their own colors, so they are kept or
            // dropped whole by their middle.
            let kept: Vec<_> = surface
                .triangles()
                .zip(paint)
                .filter(|(v, _)| {
                    cut.is_none_or(|cut| {
                        cut.side(std::array::from_fn(|k| (v[0][k] + v[1][k] + v[2][k]) / 3.)) >= 0.
                    })
                })
                .collect();
            for (vertices, _) in &kept {
                triangles.push(DiagnosticTriangle {
                    vertices: *vertices,
                    color,
                });
            }
            painted.extend((start..).zip(kept.into_iter().map(|(_, paint)| paint)));
        }
        if !has_paint && triangles.len() > start {
            colors.push(ViewColor {
                entity_id: surface.id,
                color,
            });
        }
    }
    let textured = |number: usize, w: [f64; 3], toward: [f64; 3]| {
        if let Some(paint) = painted.get(&number) {
            let [r, g, b] = paint.at(w.map(|v| v as f32));
            let own = DiagnosticTriangle {
                color: [r, g, b, 255],
                ..triangles[number]
            };
            return Some(flat(&own, toward.map(|v| v as f32), &lighting));
        }
        Some(shaded.get(number)?.as_ref()?.at(
            w.map(|v| v as f32),
            toward.map(|v| v as f32),
            &lighting,
        ))
    };
    let canvas = match camera {
        Camera::Framed(direction) => {
            render_diagnostic_with(&triangles, direction, width, height, textured)?
        }
        Camera::Perspective(camera) => render_perspective(
            &triangles,
            camera,
            width,
            height,
            |ray| {
                let up = (ray[1] as f32 * 2.5).clamp(0., 1.);
                let [top, horizon] = lighting.sky;
                let [r, g, b] = std::array::from_fn(|i| {
                    (f32::from(horizon[i]) * (1. - up) + f32::from(top[i]) * up) as u8
                });
                [r, g, b, 255]
            },
            |number, w, toward| {
                textured(number, w, toward).or_else(|| {
                    let triangle = &triangles[number];
                    Some(flat(triangle, toward.map(|v| v as f32), &lighting))
                })
            },
        )?,
    };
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
    fn at(&self, w: Vector, toward: Vector, lighting: &Lighting) -> [u8; 4] {
        use std::f32::consts::PI;
        let light = lighting.sun;
        let uv = std::array::from_fn(|axis| (0..3).map(|c| self.uvs[c][axis] * w[c]).sum());
        let t = self.surface.sample(uv);
        if t.alpha < 0.5 {
            return [0; 4];
        }
        let n = unit(std::array::from_fn(|i| {
            self.tangent[i] * t.normal[0]
                + self.bitangent[i] * t.normal[1]
                + self.normal[i] * t.normal[2]
        }));
        let half = unit(std::array::from_fn(|i| light[i] + toward[i]));
        // A sun below the horizon lights nothing.
        let up = if light[1] > -0.05 { 1. } else { 0. };
        let (nl, nv) = (dot(n, light).max(0.) * up, dot(n, toward).abs().max(1e-3));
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
            let sun =
                (diffuse + distribution * visibility * fresnel) * nl * 2.4 * lighting.color[i];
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

/// A plain surface under the view's sun.
fn flat(triangle: &DiagnosticTriangle, toward: Vector, lighting: &Lighting) -> [u8; 4] {
    let [a, b, c] = triangle.vertices;
    let u: Vector = std::array::from_fn(|i| b[i] - a[i]);
    let v: Vector = std::array::from_fn(|i| c[i] - a[i]);
    let mut n = unit([
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ]);
    if dot(n, toward) < 0. {
        n = n.map(|v| -v);
    }
    let sun = if lighting.sun[1] > -0.05 {
        dot(n, lighting.sun).max(0.)
    } else {
        0.
    };
    let [r, g, b, alpha] = triangle.color;
    let [r, g, b] = [r, g, b].map(f32::from);
    let lit = |value: f32, i: usize| {
        (value * (0.5 + 0.2 * n[1].max(0.) + 0.4 * sun * lighting.color[i])).min(255.) as u8
    };
    [lit(r, 0), lit(g, 1), lit(b, 2), alpha]
}

fn hex_color(value: &str) -> Option<[u8; 4]> {
    // Glowing and see-through colors show as their own color.
    let value = value.strip_prefix("glow:").unwrap_or(value);
    let value = if value.len() == 9 { &value[..7] } else { value };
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

#[cfg(test)]
mod cut_tests {
    use super::*;

    #[test]
    fn a_cut_keeps_the_part_of_a_triangle_below_the_plane() {
        let cut = Cut {
            axis: 1,
            at: 1.,
            keep_below: true,
        };
        let wall = [[0., 0., 0.], [2., 0., 0.], [0., 2., 0.]];
        let kept = cut.clip(wall, [[0.], [1.], [2.]]);
        assert!(!kept.is_empty());
        for (corners, _) in &kept {
            assert!(corners.iter().all(|c| c[1] <= 1. + 1e-5));
        }
        let area: f32 = kept
            .iter()
            .map(|(c, _)| {
                let (a, b) = (
                    [c[1][0] - c[0][0], c[1][1] - c[0][1]],
                    [c[2][0] - c[0][0], c[2][1] - c[0][1]],
                );
                (a[0] * b[1] - a[1] * b[0]).abs() / 2.
            })
            .sum();
        // The triangle has area 2; the part under y = 1 has area 1.5.
        assert!((area - 1.5).abs() < 1e-4, "{area}");
        // Entirely above: nothing is left. Entirely below: unchanged.
        assert!(
            cut.clip([[0., 2., 0.], [1., 3., 0.], [0., 3., 1.]], [[]; 3])
                .is_empty()
        );
        assert_eq!(
            cut.clip([[0., 0., 0.], [1., 0., 0.], [0., 0., 1.]], [[]; 3])
                .len(),
            1
        );
    }
}

#[cfg(test)]
mod linked_tests {
    use super::*;
    use crate::{BrushOperation, Entity, EntityKind, geometry::EvaluatedMesh};

    /// A generator's models come under their owner's ID; a textured view
    /// redraws the owner's own geometry, and must still draw them.
    #[test]
    fn a_textured_view_draws_the_models_placed_under_an_owner() -> Result<(), String> {
        let mut project = Project::new("t");
        let floor = Entity::new(
            "o",
            "Owner",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [4., 0.2, 4.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        project.entities.insert(floor.id.clone(), floor);
        let mut geometry = Geometry::evaluate(
            &project,
            None,
            super::super::surfaces::GeometryScope::Visual,
            None,
        )?;
        geometry.surfaces.push(super::super::surfaces::Surface {
            id: "o",
            source: SurfaceSource::LinkedGeometry,
            mesh: EvaluatedMesh {
                entity_id: "o".into(),
                positions: vec![[-1., 1., -1.], [1., 1., -1.], [0., 1., 1.]],
                normals: vec![[0., 1., 0.]; 3],
                uvs: vec![[0.; 2]; 3],
                indices: vec![0, 2, 1],
                material: Some("#ff0000".into()),
                natural_tile: false,
                detail: Default::default(),
            },
            linked: None,
        });
        let root = std::env::temp_dir();
        let (png, _) = view(
            &geometry,
            Camera::Framed(DiagnosticView::Top),
            Lighting::default(),
            128,
            128,
            Some((&project, &root)),
            None,
            None,
        )?;
        let canvas = crate::texture::decode_image(&png)?;
        let red = canvas
            .px
            .as_chunks::<4>()
            .0
            .iter()
            .filter(|p| p[0] > 120 && p[1] < 60 && p[2] < 60)
            .count();
        assert!(red > 100, "{red} red pixels");
        Ok(())
    }
}
