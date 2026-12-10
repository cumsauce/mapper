//! Deterministic world-space triangle meshes for authored colliders.
//!
//! Collider dimensions are local meters before the entity transform. Capsules
//! stand along local Y, and `height` is the total tip-to-tip height including
//! the hemispherical ends. A capsule therefore requires height >= 2 * radius.
//! Nonuniform scale produces an ellipsoid or a stretched capsule. Sphere and
//! capsule surfaces are faceted at a fixed resolution so export and headless
//! diagnostics see the same geometry. An ownerless mesh collider has no
//! geometry to evaluate.
use super::{EvaluatedMesh, transformed, validate_transform};
use crate::{ColliderShape, Entity};

/// Indexed, outward-wound world-space collider geometry.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColliderGeometry {
    pub vertices: Vec<[f32; 3]>,
    pub indices: Vec<u32>,
}

impl ColliderGeometry {
    /// Expand indexed triangles into the existing Mapper diagnostic mesh.
    pub fn to_evaluated(&self, entity: &Entity) -> Result<EvaluatedMesh, String> {
        let mut mesh = EvaluatedMesh::new(entity, &None);
        for &indices in self.indices.as_chunks::<3>().0 {
            let points = indices.map(|index| self.vertices[index as usize]);
            mesh.triangle(points, [[0.; 2]; 3])
                .map_err(|error| format!("collider `{}`: {error}", entity.name))?;
        }
        Ok(mesh)
    }
}

/// Tessellate a collider with the same result for diagnostics and MCL1 export.
pub(crate) fn collider_geometry(
    entity: &Entity,
    shape: &ColliderShape,
) -> Result<ColliderGeometry, String> {
    if let ColliderShape::Mesh = shape {
        return Err(format!(
            "mesh collider `{}` has no geometry owner; assign ownership before export",
            entity.name
        ));
    }
    validate_transform(&entity.transform).map_err(|_| invalid_dimensions(entity))?;
    let (mut vertices, mut indices) = match shape {
        ColliderShape::Box { size } => {
            if size.iter().any(|value| !value.is_finite() || *value <= 0.) {
                return Err(invalid_dimensions(entity));
            }
            box_geometry(*size, entity)
        }
        ColliderShape::Sphere { radius } => {
            if !radius.is_finite() || *radius <= 0. {
                return Err(invalid_dimensions(entity));
            }
            curved_geometry(*radius, 0.)
        }
        ColliderShape::Capsule { radius, height } => {
            if !radius.is_finite() || *radius <= 0. || !height.is_finite() || *height < 2. * *radius
            {
                return Err(invalid_dimensions(entity));
            }
            curved_geometry(*radius, *height * 0.5 - *radius)
        }
        ColliderShape::Mesh => unreachable!(),
    };

    if !matches!(shape, ColliderShape::Box { .. }) {
        for point in &mut vertices {
            *point = transformed(*point, &entity.transform);
        }
    }
    if vertices.iter().flatten().any(|value| !value.is_finite()) {
        return Err(invalid_dimensions(entity));
    }
    if entity
        .transform
        .scale
        .iter()
        .filter(|value| **value < 0.)
        .count()
        % 2
        == 1
    {
        for triangle in indices.as_chunks_mut::<3>().0 {
            triangle.swap(1, 2);
        }
    }
    for &triangle in indices.as_chunks::<3>().0 {
        let [a, b, c] = triangle.map(|index| vertices[index as usize]);
        let u = std::array::from_fn::<_, 3, _>(|axis| b[axis] - a[axis]);
        let v = std::array::from_fn::<_, 3, _>(|axis| c[axis] - a[axis]);
        let normal = [
            u[1] * v[2] - u[2] * v[1],
            u[2] * v[0] - u[0] * v[2],
            u[0] * v[1] - u[1] * v[0],
        ];
        let length = normal.iter().map(|value| value * value).sum::<f32>().sqrt();
        if !length.is_finite() || length <= 1e-10 {
            return Err(invalid_dimensions(entity));
        }
    }
    Ok(ColliderGeometry { vertices, indices })
}

fn invalid_dimensions(entity: &Entity) -> String {
    format!(
        "collider `{}` has invalid dimensions or transform",
        entity.name
    )
}

// Preserve the eight vertices, face order, and arithmetic of existing MCL1
// box exports so already-supported projects retain their collision bytes.
fn box_geometry(size: [f32; 3], entity: &Entity) -> (Vec<[f32; 3]>, Vec<u32>) {
    const CORNERS: [[f32; 3]; 8] = [
        [-1., -1., -1.],
        [1., -1., -1.],
        [1., 1., -1.],
        [-1., 1., -1.],
        [-1., -1., 1.],
        [1., -1., 1.],
        [1., 1., 1.],
        [-1., 1., 1.],
    ];
    const FACES: [u32; 36] = [
        0, 2, 1, 0, 3, 2, 4, 5, 6, 4, 6, 7, 0, 4, 7, 0, 7, 3, 1, 2, 6, 1, 6, 5, 0, 1, 5, 0, 5, 4,
        3, 7, 6, 3, 6, 2,
    ];
    let mut rigid = entity.transform.clone();
    rigid.scale = [1.; 3];
    let vertices = CORNERS
        .into_iter()
        .map(|corner| {
            let point =
                std::array::from_fn(|i| corner[i] * size[i] * entity.transform.scale[i] * 0.5);
            transformed(point, &rigid)
        })
        .collect();
    (vertices, FACES.to_vec())
}

// Meridian counts include both poles and equator. The seam reuses the first
// vertex, avoiding gaps and extra degenerate triangles at ±π.
fn curved_geometry(radius: f32, half_cylinder: f32) -> (Vec<[f32; 3]>, Vec<u32>) {
    const SIDES: usize = 32;
    const CAP_STEPS: usize = 8;
    let mut vertices = vec![[0., -half_cylinder - radius, 0.]];
    let mut rings = Vec::<(f32, f32)>::with_capacity(2 * CAP_STEPS);
    for step in 1..=CAP_STEPS {
        let angle = -std::f32::consts::FRAC_PI_2
            + (step as f32 / CAP_STEPS as f32) * std::f32::consts::FRAC_PI_2;
        rings.push((radius * angle.cos(), -half_cylinder + radius * angle.sin()));
    }
    if half_cylinder > 0. {
        rings.push((radius, half_cylinder));
    }
    for step in 1..CAP_STEPS {
        let angle = (step as f32 / CAP_STEPS as f32) * std::f32::consts::FRAC_PI_2;
        rings.push((radius * angle.cos(), half_cylinder + radius * angle.sin()));
    }
    for (ring_radius, y) in rings.iter().copied() {
        for side in 0..SIDES {
            let angle = (side as f32 / SIDES as f32) * std::f32::consts::TAU;
            vertices.push([ring_radius * angle.cos(), y, ring_radius * angle.sin()]);
        }
    }
    let top = vertices.len() as u32;
    vertices.push([0., half_cylinder + radius, 0.]);

    let mut indices = Vec::with_capacity(rings.len() * SIDES * 6);
    for side in 0..SIDES {
        let next = (side + 1) % SIDES;
        indices.extend([0, 1 + side as u32, 1 + next as u32]);
    }
    for ring in 0..rings.len() - 1 {
        let lower = 1 + ring * SIDES;
        let upper = lower + SIDES;
        for side in 0..SIDES {
            let next = (side + 1) % SIDES;
            indices.extend([
                (lower + side) as u32,
                (upper + side) as u32,
                (lower + next) as u32,
                (lower + next) as u32,
                (upper + side) as u32,
                (upper + next) as u32,
            ]);
        }
    }
    let last = 1 + (rings.len() - 1) * SIDES;
    for side in 0..SIDES {
        let next = (side + 1) % SIDES;
        indices.extend([(last + side) as u32, top, (last + next) as u32]);
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityKind, Transform};
    use std::f32::consts::FRAC_PI_2;

    fn entity(shape: ColliderShape) -> Entity {
        Entity::new("test", "Collider", EntityKind::Collider { shape })
    }

    fn extrema(vertices: &[[f32; 3]], axis: usize) -> (f32, f32) {
        vertices
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(min, max), v| {
                (min.min(v[axis]), max.max(v[axis]))
            })
    }

    fn assert_outward(mesh: &ColliderGeometry, center: [f32; 3]) {
        for &[a, b, c] in mesh.indices.as_chunks::<3>().0 {
            let [a, b, c] = [a, b, c].map(|i| mesh.vertices[i as usize]);
            let u = std::array::from_fn::<_, 3, _>(|i| b[i] - a[i]);
            let v = std::array::from_fn::<_, 3, _>(|i| c[i] - a[i]);
            let n = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            let radial = std::array::from_fn::<_, 3, _>(|i| a[i] + b[i] + c[i] - 3. * center[i]);
            assert!((0..3).map(|i| n[i] * radial[i]).sum::<f32>() > 0.);
        }
    }

    #[test]
    fn box_matches_original_collision_layout_with_reflection() -> Result<(), String> {
        let shape = ColliderShape::Box { size: [2., 4., 6.] };
        let mut e = entity(shape.clone());
        e.transform = Transform {
            translation: [1., 2., 3.],
            rotation: [0.; 3],
            scale: [-2., 0.5, 3.],
        };
        let mesh = collider_geometry(&e, &shape)?;
        assert_eq!(mesh.vertices.len(), 8);
        assert_eq!(mesh.indices.len(), 36);
        assert_eq!(mesh.vertices[0], [3., 1., -6.]);
        assert_eq!(mesh.indices[..6], [0, 1, 2, 0, 2, 3]);
        assert_outward(&mesh, e.transform.translation);
        assert_eq!(mesh.to_evaluated(&e)?.positions.len(), 36);
        Ok(())
    }

    #[test]
    fn box_vertices_match_prior_mcl1_arithmetic() -> Result<(), String> {
        let shape = ColliderShape::Box {
            size: [1.733, 2.383, 3.033],
        };
        let mut e = entity(shape.clone());
        e.transform = Transform {
            translation: [5.423, -1.245, 8.928],
            rotation: [0.237, -0.145, 1.555],
            scale: [-1.81, 0.137, 2.345],
        };
        let mesh = collider_geometry(&e, &shape)?;
        let corners = [
            [-1., -1., -1.],
            [1., -1., -1.],
            [1., 1., -1.],
            [-1., 1., -1.],
            [-1., -1., 1.],
            [1., -1., 1.],
            [1., 1., 1.],
            [-1., 1., 1.],
        ];
        let size = [1.733, 2.383, 3.033];
        for (actual, corner) in mesh.vertices.iter().zip(corners) {
            let [x, y, z] =
                std::array::from_fn(|i| corner[i] * size[i] * e.transform.scale[i] * 0.5);
            let [rx, ry, rz] = e.transform.rotation;
            let (sx, cx) = rx.sin_cos();
            let (sy, cy) = ry.sin_cos();
            let (sz, cz) = rz.sin_cos();
            let x1 = cz * x - sz * y;
            let y1 = sz * x + cz * y;
            let x2 = cy * x1 + sy * z;
            let z2 = -sy * x1 + cy * z;
            let expected = [
                x2 + e.transform.translation[0],
                cx * y1 - sx * z2 + e.transform.translation[1],
                sx * y1 + cx * z2 + e.transform.translation[2],
            ];
            assert_eq!(actual.map(f32::to_bits), expected.map(f32::to_bits));
        }
        Ok(())
    }

    #[test]
    fn sphere_applies_rotation_and_nonuniform_scale() -> Result<(), String> {
        let shape = ColliderShape::Sphere { radius: 1. };
        let mut e = entity(shape.clone());
        e.transform = Transform {
            translation: [10., 20., 30.],
            rotation: [0., 0., FRAC_PI_2],
            scale: [2., 3., -4.],
        };
        let mesh = collider_geometry(&e, &shape)?;
        for (axis, extent) in [3., 2., 4.].into_iter().enumerate() {
            let (min, max) = extrema(&mesh.vertices, axis);
            assert!((min - (e.transform.translation[axis] - extent)).abs() < 1e-5);
            assert!((max - (e.transform.translation[axis] + extent)).abs() < 1e-5);
        }
        assert_outward(&mesh, e.transform.translation);
        Ok(())
    }

    #[test]
    fn capsule_height_is_total_height_and_sphere_case_has_no_seam() -> Result<(), String> {
        let shape = ColliderShape::Capsule {
            radius: 1.,
            height: 6.,
        };
        let e = entity(shape.clone());
        let mesh = collider_geometry(&e, &shape)?;
        assert_eq!(extrema(&mesh.vertices, 1), (-3., 3.));
        assert_eq!(extrema(&mesh.vertices, 0), (-1., 1.));
        assert_outward(&mesh, e.transform.translation);

        let sphere = ColliderShape::Sphere { radius: 1. };
        let capsule = ColliderShape::Capsule {
            radius: 1.,
            height: 2.,
        };
        assert_eq!(
            collider_geometry(&e, &sphere)?,
            collider_geometry(&e, &capsule)?
        );
        assert!(
            collider_geometry(
                &e,
                &ColliderShape::Capsule {
                    radius: 1.,
                    height: 1.9
                }
            )
            .is_err()
        );
        Ok(())
    }

    #[test]
    fn rejects_unowned_mesh_and_bad_dimensions() {
        let e = entity(ColliderShape::Mesh);
        assert!(
            collider_geometry(&e, &ColliderShape::Mesh)
                .is_err_and(|error| error.contains("no geometry owner"))
        );
        assert!(collider_geometry(&e, &ColliderShape::Sphere { radius: f32::NAN }).is_err());
        assert!(
            collider_geometry(
                &e,
                &ColliderShape::Capsule {
                    radius: 0.,
                    height: 2.
                }
            )
            .is_err()
        );
    }
}
