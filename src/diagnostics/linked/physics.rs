//! Colliders a model brings itself: `KHR_physics_rigid_bodies` nodes, with
//! their shapes from `KHR_implicit_shapes`.
use super::{Matrix, multiply, transform_point};
use crate::geom::simplify::Mesh;
use serde_json::Value;

/// The colliders of `scene` as triangles in the model's space, or `None`
/// when it has none. Triggers are not solid and are left out; a moving body
/// collides where it rests.
pub(super) fn authored(
    gltf: &gltf::Gltf,
    scene: &gltf::Scene<'_>,
    buffers: &[Vec<u8>],
) -> Result<Option<Mesh>, String> {
    let shapes = gltf
        .extension_value("KHR_implicit_shapes")
        .and_then(|e| e.get("shapes")?.as_array().cloned())
        .unwrap_or_default();
    let identity: Matrix = std::array::from_fn(|i| std::array::from_fn(|j| f32::from(i == j)));
    let mut out = None::<Mesh>;
    let mut nodes: Vec<_> = scene.nodes().map(|node| (node, identity)).collect();
    let mut visited = 0;
    while let Some((node, parent)) = nodes.pop() {
        visited += 1;
        if visited > gltf.nodes().len() {
            return Err("glTF nodes are repeated or cyclic".into());
        }
        let matrix = multiply(parent, node.transform().matrix());
        nodes.extend(node.children().map(|child| (child, matrix)));
        let Some(geometry) = node
            .extension_value("KHR_physics_rigid_bodies")
            .and_then(|e| e.get("collider")?.get("geometry"))
        else {
            continue;
        };
        let part = if let Some(index) = geometry.get("shape").and_then(Value::as_u64) {
            let shape = shapes
                .get(index as usize)
                .ok_or_else(|| format!("collider shape {index} does not exist"))?;
            hull(&corners(shape)?)
        } else {
            let index = geometry
                .get("mesh")
                .and_then(Value::as_u64)
                .ok_or("a collider names neither a shape nor a mesh")?;
            let mesh = gltf
                .meshes()
                .nth(index as usize)
                .ok_or_else(|| format!("collider mesh {index} does not exist"))?;
            let convex = geometry.get("convexHull").and_then(Value::as_bool) == Some(true);
            let mut part = Mesh::default();
            for primitive in mesh.primitives() {
                let reader = primitive.reader(|b| buffers.get(b.index()).map(Vec::as_slice));
                let Some(positions) = reader.read_positions() else {
                    continue;
                };
                let base = part.positions.len() as u32;
                part.positions.extend(positions);
                let count = part.positions.len() as u32 - base;
                if convex || primitive.mode() != gltf::mesh::Mode::Triangles {
                    continue;
                }
                let indices: Vec<u32> = match reader.read_indices() {
                    Some(indices) => indices.into_u32().collect(),
                    None => (0..count).collect(),
                };
                if indices.iter().any(|&i| i >= count) {
                    return Err(format!("collider mesh {index} has an out-of-range vertex"));
                }
                for tri in indices.as_chunks::<3>().0 {
                    part.indices.extend(tri.map(|i| base + i));
                }
            }
            if convex { hull(&part.positions) } else { part }
        };
        let [x, y, z]: [[f32; 3]; 3] =
            std::array::from_fn(|c| std::array::from_fn(|r| matrix[c][r]));
        let mirrored = x[0] * (y[1] * z[2] - y[2] * z[1]) - y[0] * (x[1] * z[2] - x[2] * z[1])
            + z[0] * (x[1] * y[2] - x[2] * y[1])
            < 0.;
        let into = out.get_or_insert_with(Mesh::default);
        let base = into.positions.len() as u32;
        for p in part.positions {
            into.positions.push(transform_point(matrix, p)?);
        }
        for tri in part.indices.as_chunks::<3>().0 {
            let [a, b, c] = tri.map(|i| base + i);
            into.indices
                .extend(if mirrored { [a, c, b] } else { [a, b, c] });
        }
    }
    Ok(out)
}

/// Points whose convex hull is the implicit `shape`, round ones faceted.
fn corners(shape: &Value) -> Result<Vec<[f32; 3]>, String> {
    let kind = shape["type"].as_str().unwrap_or_default();
    let value = |key: &str, default: f32| shape[kind][key].as_f64().map_or(default, |v| v as f32);
    let mut out = Vec::new();
    let mut ring = |radius: f32, y: f32| {
        for side in 0..12 {
            let a = side as f32 * std::f32::consts::TAU / 12.;
            out.push([radius * a.cos(), y, radius * a.sin()]);
        }
    };
    // A capping sphere, as rings from pole to pole.
    let mut ball = |radius: f32, y: f32| {
        for step in 0..=6 {
            let a = (step as f32 / 6. - 0.5) * std::f32::consts::PI;
            ring(radius * a.cos(), y + radius * a.sin());
        }
    };
    match kind {
        "box" => {
            let size: [f32; 3] = match shape["box"].get("size") {
                Some(size) => serde_json::from_value(size.clone()).map_err(|e| e.to_string())?,
                None => [1.; 3],
            };
            for corner in 0..8 {
                out.push(std::array::from_fn(|k| {
                    size[k] * if corner >> k & 1 == 0 { -0.5 } else { 0.5 }
                }));
            }
        }
        "sphere" => ball(value("radius", 0.5), 0.),
        "cylinder" => {
            let half = value("height", 0.5) / 2.;
            ring(value("radiusBottom", 0.25), -half);
            ring(value("radiusTop", 0.25), half);
        }
        "capsule" => {
            let half = value("height", 0.5) / 2.;
            ball(value("radiusBottom", 0.25), -half);
            ball(value("radiusTop", 0.25), half);
        }
        other => return Err(format!("unsupported collider shape `{other}`")),
    }
    Ok(out)
}

fn hull(points: &[[f32; 3]]) -> Mesh {
    let points: Vec<[f64; 3]> = points.iter().map(|p| p.map(f64::from)).collect();
    let solid = manifold_csg::Manifold::hull_pts(&points).to_meshgl64();
    let stride = solid.num_prop().max(3);
    Mesh {
        positions: solid
            .vert_properties()
            .chunks(stride)
            .map(|p| [p[0] as f32, p[1] as f32, p[2] as f32])
            .collect(),
        indices: solid.tri_verts().iter().map(|&i| i as u32).collect(),
    }
}

/// An eight-sided post round a bone, sunk a little into the ground.
pub(super) fn trunk(
    (head, tail, radius): ([f32; 3], [f32; 3], f32),
) -> crate::geom::simplify::Mesh {
    let mut mesh = crate::geom::simplify::Mesh::default();
    if radius < 0.05 {
        return mesh;
    }
    for (center, sink) in [(head, 0.2), (tail, 0.)] {
        for side in 0..8 {
            let a = side as f32 * std::f32::consts::FRAC_PI_4;
            mesh.positions.push([
                center[0] + radius * a.cos(),
                center[1] - sink,
                center[2] + radius * a.sin(),
            ]);
        }
    }
    for side in 0..8u32 {
        let next = (side + 1) % 8;
        mesh.indices
            .extend([side, side + 8, next, next, side + 8, next + 8]);
    }
    for side in 1..7u32 {
        mesh.indices.extend([8, 8 + side + 1, 8 + side]);
    }
    mesh
}
