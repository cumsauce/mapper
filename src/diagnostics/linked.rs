//! Load linked glTF surfaces for headless spatial queries.
//!
//! The returned triangles are visual geometry. They are not a statement that
//! a linked model participates in gameplay collision.

use crate::{Entity, Transform, geometry::EvaluatedMesh};
use base64::Engine;
use gltf::{buffer::Source, mesh::Mode};
use scene_raster::Canvas;
use std::{
    collections::{HashMap, HashSet},
    path::{Component, Path, PathBuf},
    sync::Arc,
};

mod physics;

type Matrix = [[f32; 4]; 4];

/// Load the default scene (or the first scene if no default is specified).
/// An error describes geometry that could not be represented completely.
pub(super) fn load_linked_mesh(
    entity: &Entity,
    project_root: &Path,
    asset: &Path,
) -> Result<EvaluatedMesh, String> {
    load(entity, project_root, asset, None)
}

/// The base color of one triangle of a linked model.
pub(super) struct Paint {
    /// Linear base color factor.
    factor: [f32; 3],
    texture: Option<(Arc<Canvas>, [[f32; 2]; 3])>,
}

impl Paint {
    /// The surface color, sRGB, at the point with these barycentric weights.
    pub(super) fn at(&self, w: [f32; 3]) -> [u8; 3] {
        let texel = self.texture.as_ref().map(|(image, uvs)| {
            let [x, y] = [(0, image.w), (1, image.h)].map(|(axis, size)| {
                let at: f32 = (0..3).map(|c| uvs[c][axis] * w[c]).sum();
                ((at.rem_euclid(1.) * size as f32) as usize).min(size - 1)
            });
            &image.px[(y * image.w + x) * 4..][..3]
        });
        std::array::from_fn(|i| {
            let texel = texel.map_or(1., |t| (f32::from(t[i]) / 255.).powf(2.2));
            ((self.factor[i] * texel).clamp(0., 1.).powf(1. / 2.2) * 255. + 0.5) as u8
        })
    }
}

/// Textures already decoded, by model and image number.
pub(super) type Images = HashMap<(PathBuf, usize), Option<Arc<Canvas>>>;

/// What a game collides with where a model stands, in the model's own space.
pub(crate) struct CollisionModel {
    pub soup: crate::geom::simplify::Mesh,
    pub from: CollisionFrom,
}

/// Where a model's collision came from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum CollisionFrom {
    /// The model's own colliders, to be used as they are.
    Authored,
    /// Its triangles, to be simplified.
    Surface,
    /// Mostly cutout leaves: the trunk, or nothing.
    Plant,
}

/// The colliders the model at `asset` declares, or else its nearest level of
/// detail. Of those without colliders, a plant (most of its
/// surface alpha-masked) collides only as the root bone of its sway skeleton.
pub(crate) fn collision_model(project_root: &Path, asset: &Path) -> Result<CollisionModel, String> {
    let entity = Entity::new(
        "collision",
        "collision",
        crate::EntityKind::Marker {
            category: String::new(),
        },
    );
    let mut parts = Parts::default();
    let (gltf, buffers) = open(project_root, asset)?;
    if let Some(scene) = gltf.default_scene().or_else(|| gltf.scenes().next())
        && let Some(soup) = physics::authored(&gltf, &scene, &buffers)?
    {
        return Ok(CollisionModel {
            soup,
            from: CollisionFrom::Authored,
        });
    }
    let mesh = load_parts(&entity, project_root, asset, None, Some(&mut parts))?;
    if parts.masked > 0.3 * parts.area {
        return Ok(CollisionModel {
            soup: parts.trunk.map(physics::trunk).unwrap_or_default(),
            from: CollisionFrom::Plant,
        });
    }
    Ok(CollisionModel {
        soup: crate::geom::simplify::Mesh {
            positions: mesh.positions,
            indices: mesh.indices,
        },
        from: CollisionFrom::Surface,
    })
}

#[derive(Default)]
struct Parts {
    area: f32,
    masked: f32,
    /// Head, tail and radius of the sway skeleton's root bone.
    trunk: Option<([f32; 3], [f32; 3], f32)>,
}

/// [`load_linked_mesh`]'s colors, one per triangle in the same order. A
/// texture that is not a PNG leaves its base color factor.
pub(super) fn load_linked_paint(
    entity: &Entity,
    project_root: &Path,
    asset: &Path,
    images: &mut Images,
) -> Result<Vec<Paint>, String> {
    let mut paint = Vec::new();
    load(entity, project_root, asset, Some((&mut paint, images)))?;
    Ok(paint)
}

fn load(
    entity: &Entity,
    project_root: &Path,
    asset: &Path,
    paint: Option<(&mut Vec<Paint>, &mut Images)>,
) -> Result<EvaluatedMesh, String> {
    load_parts(entity, project_root, asset, paint, None)
}

/// With `parts`, only the nearest level of detail is read, and measured.
fn load_parts(
    entity: &Entity,
    project_root: &Path,
    asset: &Path,
    mut paint: Option<(&mut Vec<Paint>, &mut Images)>,
    mut parts: Option<&mut Parts>,
) -> Result<EvaluatedMesh, String> {
    let root = project_root
        .canonicalize()
        .map_err(|error| format!("project directory: {error}"))?;
    let resolved = local_file(&root, &root, asset)?;
    let asset_dir = resolved
        .parent()
        .ok_or_else(|| "linked asset has no parent directory".to_string())?;
    let (gltf, buffers) = open(project_root, asset)?;

    let scene = gltf
        .default_scene()
        .or_else(|| gltf.scenes().next())
        .ok_or_else(|| "glTF contains no scene".to_string())?;
    let instance = instance_matrix(&entity.transform)?;
    let mut result = EvaluatedMesh {
        entity_id: entity.id.clone(),
        positions: vec![],
        normals: vec![],
        uvs: vec![],
        indices: vec![],
        material: None,
        natural_tile: false,
        detail: crate::Detail::All,
    };
    let mut seen = HashSet::new();
    let mut nodes: Vec<_> = scene.nodes().map(|node| (node, instance)).collect();
    while let Some((node, parent)) = nodes.pop() {
        if !seen.insert(node.index()) {
            return Err(format!("glTF node {} is repeated or cyclic", node.index()));
        }
        let matrix = multiply(parent, node.transform().matrix());
        if matrix.iter().flatten().any(|x| !x.is_finite()) {
            return Err(format!(
                "glTF node {} has a non-finite transform",
                node.index()
            ));
        }
        nodes.extend(node.children().map(|child| (child, matrix)));
        if let Some(parts) = &mut parts
            && let Some(extras) = node.extras()
            && let Ok(extras) = serde_json::from_str::<serde_json::Value>(extras.get())
        {
            if let Some(root) = extras["sway"]["bones"].get(0) {
                let point = |key: &str| -> Option<[f32; 3]> {
                    serde_json::from_value(root[key].clone()).ok()
                };
                if let (Some(head), Some(tail), Some(radius)) =
                    (point("head"), point("tail"), root["radius"].as_f64())
                {
                    parts.trunk = Some((head, tail, radius as f32));
                }
            }
            if extras["lod"]["level"].as_u64().is_some_and(|l| l > 0) {
                continue;
            }
        }
        let Some(mesh) = node.mesh() else { continue };
        // A swaying plant is skinned: its bind pose is what stands there.
        if node.skin().is_some() && parts.is_none() {
            return Err(format!("glTF node {} uses a skinned mesh", node.index()));
        }
        for primitive in mesh.primitives() {
            if primitive.morph_targets().next().is_some() {
                return Err(format!("glTF mesh {} has morph targets", mesh.index()));
            }
            let mode = primitive.mode();
            if !matches!(
                mode,
                Mode::Triangles | Mode::TriangleStrip | Mode::TriangleFan
            ) {
                continue;
            }
            let accessor = primitive
                .get(&gltf::Semantic::Positions)
                .ok_or_else(|| format!("glTF mesh {} has no positions", mesh.index()))?;
            use gltf::accessor::{DataType, Dimensions};
            if accessor.data_type() != DataType::F32 || accessor.dimensions() != Dimensions::Vec3 {
                return Err(format!(
                    "glTF mesh {} has unsupported position format",
                    mesh.index()
                ));
            }
            validate_accessor(&accessor, &buffers)?;
            let reader = primitive.reader(|buffer| buffers.get(buffer.index()).map(Vec::as_slice));
            let positions: Vec<_> = reader
                .read_positions()
                .ok_or_else(|| format!("glTF mesh {} has invalid positions", mesh.index()))?
                .collect();
            if positions.len() != accessor.count() {
                return Err(format!(
                    "glTF mesh {} has incomplete positions",
                    mesh.index()
                ));
            }
            let indices: Vec<u32> = match primitive.indices() {
                Some(accessor) => {
                    if accessor.dimensions() != Dimensions::Scalar
                        || !matches!(
                            accessor.data_type(),
                            DataType::U8 | DataType::U16 | DataType::U32
                        )
                    {
                        return Err(format!(
                            "glTF mesh {} has unsupported index format",
                            mesh.index()
                        ));
                    }
                    validate_accessor(&accessor, &buffers)?;
                    let indices: Vec<_> = reader
                        .read_indices()
                        .ok_or_else(|| format!("glTF mesh {} has invalid indices", mesh.index()))?
                        .into_u32()
                        .collect();
                    if indices.len() != accessor.count() {
                        return Err(format!("glTF mesh {} has incomplete indices", mesh.index()));
                    }
                    indices
                }
                None => (0..u32::try_from(positions.len())
                    .map_err(|_| "glTF has too many vertices".to_string())?)
                    .collect(),
            };
            if indices
                .iter()
                .any(|&index| index as usize >= positions.len())
            {
                return Err(format!(
                    "glTF mesh {} references an out-of-range vertex",
                    mesh.index()
                ));
            }
            if mode == Mode::Triangles && indices.len() % 3 != 0 {
                return Err(format!(
                    "glTF mesh {} has incomplete triangles",
                    mesh.index()
                ));
            }
            if positions.iter().flatten().any(|x| !x.is_finite()) {
                return Err(format!(
                    "glTF mesh {} has non-finite positions",
                    mesh.index()
                ));
            }

            let reflected = determinant(matrix) < 0.;
            let transformed = positions
                .into_iter()
                .map(|point| transform_point(matrix, point))
                .collect::<Result<Vec<_>, _>>()?;
            let mut factor = [1.; 3];
            let mut texture = None;
            if let Some((_, images)) = &mut paint {
                let pbr = primitive.material().pbr_metallic_roughness();
                let [r, g, b, _] = pbr.base_color_factor();
                factor = [r, g, b];
                if let Some(info) = pbr.base_color_texture() {
                    let image = info.texture().source();
                    let decoded = images
                        .entry((resolved.clone(), image.index()))
                        .or_insert_with(|| {
                            let bytes = match image.source() {
                                gltf::image::Source::View { view, .. } => buffers
                                    .get(view.buffer().index())
                                    .and_then(|data| {
                                        data.get(view.offset()..view.offset() + view.length())
                                    })
                                    .map(<[u8]>::to_vec),
                                gltf::image::Source::Uri { uri, .. } => {
                                    read_buffer_uri(&root, asset_dir, uri).ok()
                                }
                            };
                            crate::texture::decode_image(&bytes?).ok().map(Arc::new)
                        })
                        .clone();
                    let uvs: Option<Vec<_>> = reader
                        .read_tex_coords(info.tex_coord())
                        .map(|uvs| uvs.into_f32().collect());
                    texture = decoded.zip(uvs);
                }
            }
            let count = indices.len();
            for i in 0..match mode {
                Mode::Triangles => count / 3,
                _ => count.saturating_sub(2),
            } {
                let mut ids = match mode {
                    Mode::Triangles => [indices[i * 3], indices[i * 3 + 1], indices[i * 3 + 2]],
                    Mode::TriangleStrip if i % 2 == 1 => {
                        [indices[i + 1], indices[i], indices[i + 2]]
                    }
                    Mode::TriangleStrip => [indices[i], indices[i + 1], indices[i + 2]],
                    Mode::TriangleFan => [indices[0], indices[i + 1], indices[i + 2]],
                    _ => unreachable!(),
                };
                if reflected {
                    ids.swap(1, 2);
                }
                let before = result.indices.len();
                let points = ids.map(|id| transformed[id as usize]);
                if let Some(parts) = &mut parts {
                    let [a, b, c] = points;
                    let u: [f32; 3] = std::array::from_fn(|i| b[i] - a[i]);
                    let v: [f32; 3] = std::array::from_fn(|i| c[i] - a[i]);
                    let n = [
                        u[1] * v[2] - u[2] * v[1],
                        u[2] * v[0] - u[0] * v[2],
                        u[0] * v[1] - u[1] * v[0],
                    ];
                    let area = n.iter().map(|x| x * x).sum::<f32>().sqrt() / 2.;
                    parts.area += area;
                    if primitive.material().alpha_mode() == gltf::material::AlphaMode::Mask {
                        parts.masked += area;
                    }
                }
                add_triangle(&mut result, points)?;
                if let Some((paint, _)) = &mut paint
                    && result.indices.len() > before
                {
                    paint.push(Paint {
                        factor,
                        texture: texture.as_ref().and_then(|(image, uvs)| {
                            let corner = |c: usize| uvs.get(ids[c] as usize).copied();
                            Some((image.clone(), [corner(0)?, corner(1)?, corner(2)?]))
                        }),
                    });
                }
            }
        }
    }
    Ok(result)
}

/// The glTF file at `asset` and the bytes of its buffers.
fn open(project_root: &Path, asset: &Path) -> Result<(gltf::Gltf, Vec<Vec<u8>>), String> {
    let root = project_root
        .canonicalize()
        .map_err(|error| format!("project directory: {error}"))?;
    let resolved = local_file(&root, &root, asset)?;
    let gltf = gltf::Gltf::open(&resolved)
        .map_err(|error| format!("glTF `{}`: {error}", asset.display()))?;
    if let Some(extension) = gltf.extensions_required().next() {
        return Err(format!("glTF requires unsupported extension `{extension}`"));
    }
    let asset_dir = resolved
        .parent()
        .ok_or_else(|| "linked asset has no parent directory".to_string())?;
    let buffers = gltf
        .buffers()
        .map(|buffer| {
            let data = match buffer.source() {
                Source::Bin => gltf
                    .blob
                    .clone()
                    .ok_or_else(|| "GLB buffer is missing its binary chunk".to_string())?,
                Source::Uri(uri) => read_buffer_uri(&root, asset_dir, uri)?,
            };
            if data.len() < buffer.length() {
                return Err(format!(
                    "glTF buffer {} is shorter than declared",
                    buffer.index()
                ));
            }
            Ok(data)
        })
        .collect::<Result<Vec<_>, String>>()?;

    Ok((gltf, buffers))
}

fn add_triangle(mesh: &mut EvaluatedMesh, points: [[f32; 3]; 3]) -> Result<(), String> {
    let a = std::array::from_fn::<_, 3, _>(|i| points[1][i] - points[0][i]);
    let b = std::array::from_fn::<_, 3, _>(|i| points[2][i] - points[0][i]);
    let normal = [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ];
    let length = normal.iter().map(|n| n * n).sum::<f32>().sqrt();
    if !length.is_finite() {
        return Err("linked geometry produces a non-finite normal".into());
    }
    // Triangle strips routinely contain repeated-index degenerates.
    if length <= 1e-10 {
        return Ok(());
    }
    let base = u32::try_from(mesh.positions.len())
        .map_err(|_| "linked geometry has too many triangles".to_string())?;
    let end = base
        .checked_add(2)
        .ok_or("linked geometry has too many triangles")?;
    mesh.positions.extend(points);
    mesh.normals.extend([normal.map(|n| n / length); 3]);
    mesh.uvs.extend([[0.; 2]; 3]);
    mesh.indices.extend([base, base + 1, end]);
    Ok(())
}

fn instance_matrix(transform: &Transform) -> Result<Matrix, String> {
    if transform
        .translation
        .iter()
        .chain(&transform.rotation)
        .chain(&transform.scale)
        .any(|x| !x.is_finite())
        || transform.scale.contains(&0.)
    {
        return Err("linked instance transform must be finite with nonzero scale".into());
    }
    let [sx, sy, sz] = transform.rotation.map(f32::sin);
    let [cx, cy, cz] = transform.rotation.map(f32::cos);
    let [x, y, z] = transform.scale;
    let [tx, ty, tz] = transform.translation;
    Ok([
        [
            cy * cz * x,
            (cx * sz + sx * sy * cz) * x,
            (sx * sz - cx * sy * cz) * x,
            0.,
        ],
        [
            -cy * sz * y,
            (cx * cz - sx * sy * sz) * y,
            (sx * cz + cx * sy * sz) * y,
            0.,
        ],
        [sy * z, -sx * cy * z, cx * cy * z, 0.],
        [tx, ty, tz, 1.],
    ])
}

// glTF matrices are column-major.
fn multiply(a: Matrix, b: Matrix) -> Matrix {
    std::array::from_fn(|column| {
        std::array::from_fn(|row| (0..4).map(|k| a[k][row] * b[column][k]).sum())
    })
}

fn transform_point(m: Matrix, p: [f32; 3]) -> Result<[f32; 3], String> {
    let point = std::array::from_fn(|row| {
        m[0][row] * p[0] + m[1][row] * p[1] + m[2][row] * p[2] + m[3][row]
    });
    if point.iter().any(|v: &f32| !v.is_finite()) {
        Err("linked geometry produces non-finite world positions".into())
    } else {
        Ok(point)
    }
}

fn determinant(m: Matrix) -> f32 {
    m[0][0] * (m[1][1] * m[2][2] - m[2][1] * m[1][2])
        - m[1][0] * (m[0][1] * m[2][2] - m[2][1] * m[0][2])
        + m[2][0] * (m[0][1] * m[1][2] - m[1][1] * m[0][2])
}

fn validate_accessor(accessor: &gltf::Accessor<'_>, buffers: &[Vec<u8>]) -> Result<(), String> {
    let count = accessor.count();
    if count == 0 || count > u32::MAX as usize {
        return Err("glTF accessor has an invalid count".into());
    }
    if let Some(view) = accessor.view() {
        validate_range(&view, accessor.offset(), count, accessor.size(), buffers)?;
    } else if accessor.sparse().is_none() {
        return Err("glTF accessor has no data".into());
    }
    if let Some(sparse) = accessor.sparse() {
        let n = sparse.count();
        if n == 0 || n > count {
            return Err("glTF sparse accessor has an invalid count".into());
        }
        let indices = sparse.indices();
        let values = sparse.values();
        let index_size = indices.index_type().size();
        let view = indices.view();
        validate_range(&view, indices.offset(), n, index_size, buffers)?;
        validate_range(&values.view(), values.offset(), n, accessor.size(), buffers)?;
        let data = &buffers[view.buffer().index()];
        let start = view.offset() + indices.offset();
        let stride = view.stride().unwrap_or(index_size);
        let mut previous = None;
        for i in 0..n {
            let pos = start + i * stride;
            let value = match index_size {
                1 => u32::from(data[pos]),
                2 => u32::from(u16::from_le_bytes([data[pos], data[pos + 1]])),
                4 => u32::from_le_bytes([data[pos], data[pos + 1], data[pos + 2], data[pos + 3]]),
                _ => return Err("glTF sparse index has unsupported size".into()),
            };
            if value as usize >= count || previous.is_some_and(|old| old >= value) {
                return Err("glTF sparse indices must be ordered and within the accessor".into());
            }
            previous = Some(value);
        }
    }
    Ok(())
}

fn validate_range(
    view: &gltf::buffer::View<'_>,
    offset: usize,
    count: usize,
    item_size: usize,
    buffers: &[Vec<u8>],
) -> Result<(), String> {
    let data = buffers
        .get(view.buffer().index())
        .ok_or("glTF buffer is missing")?;
    let view_end = view
        .offset()
        .checked_add(view.length())
        .ok_or("glTF buffer view overflows")?;
    if view_end > data.len() {
        return Err("glTF buffer view exceeds the buffer".into());
    }
    let stride = view.stride().unwrap_or(item_size);
    let end = stride
        .checked_mul(count - 1)
        .and_then(|length| offset.checked_add(length))
        .and_then(|last| last.checked_add(item_size))
        .ok_or("glTF accessor range overflows")?;
    if stride < item_size || end > view.length() {
        return Err("glTF accessor exceeds its buffer view or has an invalid stride".into());
    }
    Ok(())
}

pub(super) fn read_buffer_uri(root: &Path, asset_dir: &Path, uri: &str) -> Result<Vec<u8>, String> {
    if let Some(data) = uri.strip_prefix("data:") {
        let (metadata, payload) = data.split_once(',').ok_or("invalid data URI")?;
        return if metadata.ends_with(";base64") {
            base64::engine::general_purpose::STANDARD
                .decode(payload)
                .map_err(|error| format!("invalid base64 buffer: {error}"))
        } else {
            percent_decode(payload)
        };
    }
    if uri.contains([':', '?', '#', '\\']) {
        return Err("glTF buffer URI must be a local relative path".into());
    }
    let decoded = percent_decode(uri)?;
    let path = std::str::from_utf8(&decoded).map_err(|_| "glTF buffer path is not UTF-8")?;
    let path = local_file(root, asset_dir, Path::new(path))?;
    std::fs::read(&path).map_err(|error| format!("glTF buffer `{}`: {error}", path.display()))
}

pub(super) fn local_file(root: &Path, base: &Path, path: &Path) -> Result<PathBuf, String> {
    if path.is_absolute()
        || path
            .components()
            .any(|p| matches!(p, Component::Prefix(_) | Component::RootDir))
    {
        return Err(format!("asset path `{}` is not relative", path.display()));
    }
    let path = base
        .join(path)
        .canonicalize()
        .map_err(|error| format!("asset `{}`: {error}", path.display()))?;
    if !path.starts_with(root) || !path.is_file() {
        return Err("asset path escapes the project directory or is not a file".into());
    }
    Ok(path)
}

fn percent_decode(value: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(value.len());
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        if byte == b'%' {
            let high = bytes
                .next()
                .and_then(|b| (b as char).to_digit(16))
                .ok_or("invalid percent escape")?;
            let low = bytes
                .next()
                .and_then(|b| (b as char).to_digit(16))
                .ok_or("invalid percent escape")?;
            out.push((high * 16 + low) as u8);
        } else {
            out.push(byte);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::EntityKind;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static FIXTURE_ID: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);

    impl Fixture {
        fn new() -> Self {
            let id = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map_or(0, |v| v.as_nanos());
            let unique = FIXTURE_ID.fetch_add(1, Ordering::Relaxed);
            let path = std::env::temp_dir().join(format!(
                "mapper-linked-{}-{id}-{unique}",
                std::process::id()
            ));
            std::fs::create_dir(&path).unwrap_or_else(|error| panic!("{error}"));
            Self(path)
        }

        fn write(&self, path: &str, bytes: &[u8]) {
            std::fs::write(self.0.join(path), bytes).unwrap_or_else(|error| panic!("{error}"));
        }

        fn triangle_bytes() -> Vec<u8> {
            [0f32, 0., 0., 1., 0., 0., 0., 1., 0.]
                .into_iter()
                .flat_map(f32::to_le_bytes)
                .collect()
        }

        fn document(buffer: serde_json::Value) -> Vec<u8> {
            serde_json::json!({
                "asset":{"version":"2.0"},
                "buffers":[buffer],
                "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":36}],
                "accessors":[{"bufferView":0,"componentType":5126,"count":3,
                              "type":"VEC3","min":[0,0,0],"max":[1,1,0]}],
                "meshes":[{"primitives":[{"attributes":{"POSITION":0}}]}],
                "nodes":[{"translation":[1,0,0],"children":[1]},
                         {"translation":[0,2,0],"scale":[-1,1,1],"mesh":0}],
                "scenes":[{"nodes":[0]}],"scene":0
            })
            .to_string()
            .into_bytes()
        }

        fn entity() -> Entity {
            let mut entity = Entity::new(
                "prop",
                "Prop",
                EntityKind::Marker {
                    category: "test".into(),
                },
            );
            entity.transform.translation = [3., 4., 5.];
            entity
        }
    }

    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn gltf_data_uri_hierarchy_and_reflection() -> Result<(), String> {
        let fixture = Fixture::new();
        let bytes = Fixture::triangle_bytes();
        let uri = format!(
            "data:application/octet-stream;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(bytes)
        );
        fixture.write(
            "asset.gltf",
            &Fixture::document(serde_json::json!({"uri":uri,"byteLength":36})),
        );
        let mesh = load_linked_mesh(&Fixture::entity(), &fixture.0, Path::new("asset.gltf"))?;
        assert_eq!(mesh.positions, [[4., 6., 5.], [4., 7., 5.], [3., 6., 5.]]);
        assert!(mesh.normals.iter().all(|n| n[2] > 0.99));
        assert_eq!(mesh.indices, [0, 1, 2]);
        Ok(())
    }

    #[test]
    fn glb_and_external_buffers_are_loaded() -> Result<(), String> {
        let fixture = Fixture::new();
        let bin = Fixture::triangle_bytes();
        fixture.write("positions.bin", &bin);
        fixture.write(
            "external.gltf",
            &Fixture::document(serde_json::json!({"uri":"positions.bin","byteLength":36})),
        );
        let external =
            load_linked_mesh(&Fixture::entity(), &fixture.0, Path::new("external.gltf"))?;

        let mut json = Fixture::document(serde_json::json!({"byteLength":36}));
        while json.len() % 4 != 0 {
            json.push(b' ');
        }
        let len = 12 + 8 + json.len() + 8 + bin.len();
        let mut glb = Vec::new();
        glb.extend(b"glTF");
        glb.extend(2u32.to_le_bytes());
        glb.extend((len as u32).to_le_bytes());
        glb.extend((json.len() as u32).to_le_bytes());
        glb.extend(b"JSON");
        glb.extend(json);
        glb.extend((bin.len() as u32).to_le_bytes());
        glb.extend(b"BIN\0");
        glb.extend(bin);
        fixture.write("asset.glb", &glb);
        let binary = load_linked_mesh(&Fixture::entity(), &fixture.0, Path::new("asset.glb"))?;
        assert_eq!(external.positions, binary.positions);
        Ok(())
    }

    #[test]
    fn rejects_external_buffer_escape_and_schemes() {
        let fixture = Fixture::new();
        let path = std::env::temp_dir().join(format!("mapper-outside-{}.bin", std::process::id()));
        std::fs::write(&path, Fixture::triangle_bytes()).unwrap_or_else(|e| panic!("{e}"));
        let uri = format!(
            "../{}",
            path.file_name().unwrap_or_default().to_string_lossy()
        );
        fixture.write(
            "asset.gltf",
            &Fixture::document(serde_json::json!({"uri":uri,"byteLength":36})),
        );
        let result = load_linked_mesh(&Fixture::entity(), &fixture.0, Path::new("asset.gltf"));
        assert!(result.is_err());
        let _ = std::fs::remove_file(path);
        assert!(read_buffer_uri(&fixture.0, &fixture.0, "https://example.com/buffer").is_err());
    }

    #[test]
    fn rejects_short_buffer() {
        let fixture = Fixture::new();
        fixture.write("short.bin", &[0; 4]);
        fixture.write(
            "asset.gltf",
            &Fixture::document(serde_json::json!({"uri":"short.bin","byteLength":36})),
        );
        assert!(load_linked_mesh(&Fixture::entity(), &fixture.0, Path::new("asset.gltf")).is_err());
    }
}
