//! Deterministic evaluation of authored geometry into world-space triangles.
//! Axis-aligned brush CSG is exact; rotated additive boxes are emitted as
//! independent meshes, with intersecting rotated cuts refused explicitly.
mod colliders;

use crate::{BrushOperation, Entity, EntityKind, Face, FaceStyle, Mapping, Project, Transform};
pub(crate) use colliders::collider_geometry;
use std::{collections::BTreeMap, fmt};

#[derive(Debug, Clone, PartialEq)]
pub struct EvaluatedMesh {
    pub entity_id: String,
    pub positions: Vec<[f32; 3]>,
    pub normals: Vec<[f32; 3]>,
    pub uvs: Vec<[f32; 2]>,
    pub indices: Vec<u32>,
    pub material: Option<String>,
    /// The UVs count meters, to be divided by the material's own tile size.
    pub natural_tile: bool,
}
/// Face order used when boxes are emitted.
const FACES: [Face; 6] = [
    Face::Left,
    Face::Right,
    Face::Bottom,
    Face::Top,
    Face::Back,
    Face::Front,
];
/// A box brush's material and how it lies on each face.
#[derive(Clone, Copy)]
struct Skin<'a> {
    material: &'a Option<String>,
    mapping: &'a Mapping,
    faces: &'a BTreeMap<Face, FaceStyle>,
}
impl<'a> Skin<'a> {
    fn face(&self, face: Face) -> (&'a Option<String>, &'a Mapping) {
        self.faces
            .get(&face)
            .map_or((self.material, self.mapping), |style| {
                (&style.material, &style.mapping)
            })
    }
}
/// Projects a point onto a face, in texture repeats. V runs down the face.
fn face_uv(face: Face, [x, y, z]: [f32; 3], mapping: &Mapping) -> [f32; 2] {
    let [u, v] = match face {
        Face::Top => [x, z],
        Face::Bottom => [x, -z],
        Face::Front => [x, -y],
        Face::Back => [-x, -y],
        Face::Right => [-z, -y],
        Face::Left => [z, -y],
    };
    let [u, v] = [u - mapping.offset[0], v - mapping.offset[1]];
    let (sin, cos) = mapping.rotation.to_radians().sin_cos();
    let tile = mapping.tile.unwrap_or(1.);
    [(cos * u + sin * v) / tile, (cos * v - sin * u) / tile]
}
#[derive(Debug, Clone, Default, PartialEq)]
pub struct EvaluatedScene {
    pub meshes: Vec<EvaluatedMesh>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GeometryError(pub String);
impl fmt::Display for GeometryError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}
impl std::error::Error for GeometryError {}
impl EvaluatedMesh {
    fn new(entity: &Entity, material: &Option<String>) -> Self {
        Self {
            entity_id: entity.id.clone(),
            positions: vec![],
            normals: vec![],
            uvs: vec![],
            indices: vec![],
            material: material.clone(),
            natural_tile: false,
        }
    }
    /// Joins another part of the same object, for measuring its shape.
    pub(crate) fn append(&mut self, other: Self) {
        let base = self.positions.len() as u32;
        self.positions.extend(other.positions);
        self.normals.extend(other.normals);
        self.uvs.extend(other.uvs);
        self.indices
            .extend(other.indices.into_iter().map(|i| i + base));
    }
    fn triangle(&mut self, p: [[f32; 3]; 3], uv: [[f32; 2]; 3]) -> Result<(), GeometryError> {
        let a = sub(p[1], p[0]);
        let b = sub(p[2], p[0]);
        let n = [
            a[1] * b[2] - a[2] * b[1],
            a[2] * b[0] - a[0] * b[2],
            a[0] * b[1] - a[1] * b[0],
        ];
        let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
        if !len.is_finite() || len <= 1e-10 {
            return Err(GeometryError("degenerate or non-finite triangle".into()));
        }
        let base = u32::try_from(self.positions.len())
            .map_err(|_| GeometryError("mesh too large".into()))?;
        self.positions.extend(p);
        self.normals
            .extend([[n[0] / len, n[1] / len, n[2] / len]; 3]);
        self.uvs.extend(uv);
        self.indices.extend([base, base + 1, base + 2]);
        Ok(())
    }
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn transformed(p: [f32; 3], t: &Transform) -> [f32; 3] {
    let [x, y, z] = [p[0] * t.scale[0], p[1] * t.scale[1], p[2] * t.scale[2]];
    let (sx, cx) = t.rotation[0].sin_cos();
    let (sy, cy) = t.rotation[1].sin_cos();
    let (sz, cz) = t.rotation[2].sin_cos();
    // Intrinsic XYZ: R = Rx * Ry * Rz.
    let x1 = cz * x - sz * y;
    let y1 = sz * x + cz * y;
    let z1 = z;
    let x2 = cy * x1 + sy * z1;
    let y2 = y1;
    let z2 = -sy * x1 + cy * z1;
    [
        x2 + t.translation[0],
        cx * y2 - sx * z2 + t.translation[1],
        sx * y2 + cx * z2 + t.translation[2],
    ]
}
pub(crate) fn validate_transform(t: &Transform) -> Result<(), GeometryError> {
    if t.translation
        .iter()
        .chain(t.rotation.iter())
        .chain(t.scale.iter())
        .any(|v| !v.is_finite())
        || t.scale.contains(&0.0)
    {
        return Err(GeometryError(
            "transform must be finite with nonzero scale".into(),
        ));
    }
    Ok(())
}
struct Brush<'a> {
    entity: &'a Entity,
    min: [f32; 3],
    max: [f32; 3],
    operation: BrushOperation,
    skin: Skin<'a>,
}
fn contains(b: &Brush<'_>, p: [f32; 3]) -> bool {
    (0..3).all(|i| p[i] > b.min[i] && p[i] < b.max[i])
}
/// Evaluates all renderable surfaces. Linked assets, lights, markers and explicit
/// colliders remain authored metadata; mesh triangles can also be used as collision.
pub fn evaluate(project: &Project) -> Result<EvaluatedScene, GeometryError> {
    project
        .validate()
        .map_err(|e| GeometryError(e.to_string()))?;
    let mut scene = EvaluatedScene::default();
    let mut brushes = Vec::new();
    let mut oriented = Vec::new();
    for e in project.entities.values() {
        if e.hidden {
            continue;
        }
        match &e.kind {
            EntityKind::Brush {
                operation,
                size,
                material,
                mapping,
                faces,
                ..
            } => {
                let skin = Skin {
                    material,
                    mapping,
                    faces,
                };
                validate_transform(&e.transform)?;
                if size.iter().any(|x| !x.is_finite() || *x <= 0.) {
                    return Err(GeometryError(format!(
                        "brush {} must have positive finite dimensions",
                        e.id
                    )));
                }
                let half =
                    std::array::from_fn::<_, 3, _>(|i| size[i] * e.transform.scale[i].abs() / 2.);
                let min = std::array::from_fn(|i| e.transform.translation[i] - half[i]);
                let max = std::array::from_fn(|i| e.transform.translation[i] + half[i]);
                if min.iter().chain(max.iter()).any(|v| !v.is_finite()) {
                    return Err(GeometryError("brush bounds overflow".into()));
                }
                let rotated = e.transform.rotation.iter().any(|x| *x != 0.0);
                oriented.push((e, *operation, *size, skin, rotated));
                if !rotated {
                    brushes.push(Brush {
                        entity: e,
                        min,
                        max,
                        operation: *operation,
                        skin,
                    });
                }
            }
            EntityKind::MeshPatch {
                vertices,
                indices,
                uvs,
                material,
            } => {
                validate_transform(&e.transform)?;
                let mut mesh = EvaluatedMesh::new(e, material);
                for tri in indices.chunks_exact(3) {
                    let i = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                    let p = i.map(|j| transformed(vertices[j], &e.transform));
                    let uv = i.map(|j| {
                        if uvs.is_empty() {
                            [vertices[j][0], vertices[j][2]]
                        } else {
                            uvs[j]
                        }
                    });
                    emit_triangle(&mut mesh, p, uv, &e.transform)?;
                }
                scene.meshes.push(mesh);
            }
            EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                material,
            } => {
                validate_transform(&e.transform)?;
                if *width < 2
                    || *depth < 2
                    || !spacing.is_finite()
                    || *spacing <= 0.
                    || heights.iter().any(|v| !v.is_finite())
                {
                    return Err(GeometryError(format!(
                        "terrain {} requires a finite grid of at least 2 by 2",
                        e.id
                    )));
                }
                let mut mesh = EvaluatedMesh::new(e, material);
                let w = *width as usize;
                for z in 0..(*depth as usize - 1) {
                    for x in 0..(w - 1) {
                        let point = |x: usize, z: usize| {
                            let p = [x as f32 * spacing, heights[z * w + x], z as f32 * spacing];
                            (transformed(p, &e.transform), [p[0], p[2]])
                        };
                        let a = point(x, z);
                        let b = point(x + 1, z);
                        let c = point(x, z + 1);
                        let d = point(x + 1, z + 1);
                        emit_triangle(&mut mesh, [a.0, c.0, b.0], [a.1, c.1, b.1], &e.transform)?;
                        emit_triangle(&mut mesh, [b.0, c.0, d.0], [b.1, c.1, d.1], &e.transform)?;
                    }
                }
                scene.meshes.push(mesh);
            }
            _ => {}
        }
    }
    for (add, operation, size, _, rotated) in &oriented {
        if *operation != BrushOperation::Add {
            continue;
        }
        for (cut, cut_operation, cut_size, _, cut_rotated) in &oriented {
            if *cut_operation == BrushOperation::Subtract
                && (*rotated || *cut_rotated)
                && cuts(cut, add)
                && boxes_intersect(&add.transform, *size, &cut.transform, *cut_size)
            {
                return Err(GeometryError(format!(
                    "rotated brush `{}` intersects subtractor `{}`; rotated CSG is unsupported",
                    add.id, cut.id
                )));
            }
        }
    }
    evaluate_brushes(&brushes, &mut scene)?;
    for (entity, operation, size, skin, rotated) in oriented {
        if rotated && operation == BrushOperation::Add {
            scene.meshes.extend(rotated_box(entity, size, skin)?);
        }
    }
    scene.meshes.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
    Ok(scene)
}
fn emit_triangle(
    mesh: &mut EvaluatedMesh,
    mut points: [[f32; 3]; 3],
    mut uv: [[f32; 2]; 3],
    transform: &Transform,
) -> Result<(), GeometryError> {
    // Reflections reverse handedness; swap vertices and UVs together so normals
    // continue to point outwards and texture coordinates stay attached.
    if transform.scale.iter().product::<f32>() < 0.0 {
        points.swap(1, 2);
        uv.swap(1, 2);
    }
    mesh.triangle(points, uv)
}

fn rotated_box(
    entity: &Entity,
    size: [f32; 3],
    skin: Skin<'_>,
) -> Result<Vec<EvaluatedMesh>, GeometryError> {
    validate_transform(&entity.transform)?;
    if size.iter().any(|value| !value.is_finite() || *value <= 0.) {
        return Err(GeometryError(
            "box must have positive finite dimensions".into(),
        ));
    }
    let [x, y, z] = size.map(|v| v * 0.5);
    let faces = [
        [[-x, -y, -z], [-x, -y, z], [-x, y, z], [-x, y, -z]],
        [[x, -y, z], [x, -y, -z], [x, y, -z], [x, y, z]],
        [[-x, -y, z], [-x, -y, -z], [x, -y, -z], [x, -y, z]],
        [[-x, y, -z], [-x, y, z], [x, y, z], [x, y, -z]],
        [[x, -y, -z], [-x, -y, -z], [-x, y, -z], [x, y, -z]],
        [[-x, -y, z], [x, -y, z], [x, y, z], [-x, y, z]],
    ];
    let mut parts = Vec::new();
    for (name, face) in FACES.into_iter().zip(faces) {
        let (material, mapping) = skin.face(name);
        let mesh = part(&mut parts, entity, material, mapping);
        let scale = entity.transform.scale;
        let uv = face.map(|p| face_uv(name, std::array::from_fn(|i| p[i] * scale[i]), mapping));
        let p = face.map(|p| transformed(p, &entity.transform));
        for [a, b, c] in [[0, 1, 2], [0, 2, 3]] {
            emit_triangle(
                mesh,
                [p[a], p[b], p[c]],
                [uv[a], uv[b], uv[c]],
                &entity.transform,
            )?;
        }
    }
    Ok(parts)
}

/// The mesh collecting the faces that share a material and tile rule.
fn part<'a>(
    parts: &'a mut Vec<EvaluatedMesh>,
    entity: &Entity,
    material: &Option<String>,
    mapping: &Mapping,
) -> &'a mut EvaluatedMesh {
    let natural = mapping.tile.is_none();
    let at = parts
        .iter()
        .position(|m| m.material == *material && m.natural_tile == natural)
        .unwrap_or_else(|| {
            let mut mesh = EvaluatedMesh::new(entity, material);
            mesh.natural_tile = natural;
            parts.push(mesh);
            parts.len() - 1
        });
    &mut parts[at]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

// Separating-axis test for arbitrary oriented boxes. Strict separation also
// treats a shared boundary as non-intersecting, preserving adjacent brushes.
fn boxes_intersect(a: &Transform, size_a: [f32; 3], b: &Transform, size_b: [f32; 3]) -> bool {
    let axes = |t: &Transform| -> [[f32; 3]; 3] {
        let (sx, cx) = t.rotation[0].sin_cos();
        let (sy, cy) = t.rotation[1].sin_cos();
        let (sz, cz) = t.rotation[2].sin_cos();
        [
            [cy * cz, cx * sz + sx * sy * cz, sx * sz - cx * sy * cz],
            [-cy * sz, cx * cz - sx * sy * sz, sx * cz + cx * sy * sz],
            [sy, -sx * cy, cx * cy],
        ]
    };
    let aa = axes(a);
    let bb = axes(b);
    let ea = std::array::from_fn::<_, 3, _>(|i| size_a[i] * a.scale[i].abs() * 0.5);
    let eb = std::array::from_fn::<_, 3, _>(|i| size_b[i] * b.scale[i].abs() * 0.5);
    let delta = sub(b.translation, a.translation);
    let mut candidates = Vec::with_capacity(15);
    candidates.extend(aa);
    candidates.extend(bb);
    for x in aa {
        for y in bb {
            candidates.push(cross(x, y));
        }
    }
    for axis in candidates {
        let length = dot(axis, axis).sqrt();
        if length < 1e-6 {
            continue;
        }
        let n = axis.map(|v| v / length);
        let ra: f32 = (0..3).map(|i| ea[i] * dot(aa[i], n).abs()).sum();
        let rb: f32 = (0..3).map(|i| eb[i] * dot(bb[i], n).abs()).sum();
        if dot(delta, n).abs() >= ra + rb {
            return false;
        }
    }
    true
}

/// Whether the subtract brush `cut` applies to the additive brush `add`.
/// A grouped cut only reaches its own group.
fn cuts(cut: &Entity, add: &Entity) -> bool {
    let grouped_apart = cut.group.is_some() && cut.group != add.group;
    !grouped_apart
        && matches!(&cut.kind, EntityKind::Brush { targets, .. }
        if targets.is_empty() || targets.contains(&add.id))
}

/// Brush faces closer than this share one grid plane.
const PLANE_MERGE_M: f32 = 1e-4;

fn evaluate_brushes(
    brushes: &[Brush<'_>],
    scene: &mut EvaluatedScene,
) -> Result<(), GeometryError> {
    if brushes.is_empty() {
        return Ok(());
    }
    let mut axes: [Vec<f32>; 3] = std::array::from_fn(|_| vec![]);
    for b in brushes {
        for (i, axis) in axes.iter_mut().enumerate() {
            axis.extend([b.min[i], b.max[i]]);
        }
    }
    for axis in &mut axes {
        axis.sort_by(f32::total_cmp);
        // Faces meant to be flush can differ by f32 rounding. Keeping both
        // planes would make sliver cells with degenerate triangles.
        axis.dedup_by(|next, kept| *next - *kept <= PLANE_MERGE_M);
    }
    let dims = axes.each_ref().map(|a| a.len() - 1);
    let count = dims[0]
        .checked_mul(dims[1])
        .and_then(|n| n.checked_mul(dims[2]))
        .ok_or_else(|| GeometryError("brush grid too large".into()))?;
    if count > 1_000_000 {
        return Err(GeometryError("brush grid exceeds one million cells".into()));
    }
    let mut cells = vec![None; count];
    let index = |x: usize, y: usize, z: usize| (z * dims[1] + y) * dims[0] + x;
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let p = [
                    axes[0][x] / 2. + axes[0][x + 1] / 2.,
                    axes[1][y] / 2. + axes[1][y + 1] / 2.,
                    axes[2][z] / 2. + axes[2][z + 1] / 2.,
                ];
                cells[index(x, y, z)] = brushes.iter().position(|add| {
                    add.operation == BrushOperation::Add
                        && contains(add, p)
                        && !brushes.iter().any(|cut| {
                            cut.operation == BrushOperation::Subtract
                                && contains(cut, p)
                                && cuts(cut.entity, add.entity)
                        })
                });
            }
        }
    }
    let mut meshes: BTreeMap<usize, Vec<EvaluatedMesh>> = BTreeMap::new();
    for z in 0..dims[2] {
        for y in 0..dims[1] {
            for x in 0..dims[0] {
                let Some(owner) = cells[index(x, y, z)] else {
                    continue;
                };
                let [x0, y0, z0] = [axes[0][x], axes[1][y], axes[2][z]];
                let [x1, y1, z1] = [axes[0][x + 1], axes[1][y + 1], axes[2][z + 1]];
                let faces = [
                    (
                        x == 0 || cells[index(x.saturating_sub(1), y, z)].is_none(),
                        [[x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0]],
                    ),
                    (
                        x + 1 == dims[0] || cells[index(x + 1, y, z)].is_none(),
                        [[x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1]],
                    ),
                    (
                        y == 0 || cells[index(x, y.saturating_sub(1), z)].is_none(),
                        [[x0, y0, z1], [x0, y0, z0], [x1, y0, z0], [x1, y0, z1]],
                    ),
                    (
                        y + 1 == dims[1] || cells[index(x, y + 1, z)].is_none(),
                        [[x0, y1, z0], [x0, y1, z1], [x1, y1, z1], [x1, y1, z0]],
                    ),
                    (
                        z == 0 || cells[index(x, y, z.saturating_sub(1))].is_none(),
                        [[x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0]],
                    ),
                    (
                        z + 1 == dims[2] || cells[index(x, y, z + 1)].is_none(),
                        [[x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1]],
                    ),
                ];
                for (name, (visible, p)) in FACES.into_iter().zip(faces) {
                    if visible {
                        let brush = &brushes[owner];
                        let (material, mapping) = brush.skin.face(name);
                        let m = part(
                            meshes.entry(owner).or_default(),
                            brush.entity,
                            material,
                            mapping,
                        );
                        // World-aligned, so neighbouring brushes line up.
                        let uv = p.map(|p| face_uv(name, p, mapping));
                        m.triangle([p[0], p[1], p[2]], [uv[0], uv[1], uv[2]])?;
                        m.triangle([p[0], p[2], p[3]], [uv[0], uv[2], uv[3]])?;
                    }
                }
            }
        }
    }
    scene.meshes.extend(meshes.into_values().flatten());
    Ok(())
}

#[cfg(test)]
mod tests {
    #[test]
    fn grouped_cut_only_reaches_its_group() {
        let brush = |id: &str, group: Option<&str>| {
            let mut entity = super::Entity::new(
                id,
                id,
                super::EntityKind::Brush {
                    operation: crate::BrushOperation::Subtract,
                    size: [1.; 3],
                    material: None,
                    targets: vec![],
                    mapping: Default::default(),
                    faces: Default::default(),
                },
            );
            entity.group = group.map(Into::into);
            entity
        };
        let cut = brush("cut", Some("wall"));
        assert!(super::cuts(&cut, &brush("a", Some("wall"))));
        assert!(!super::cuts(&cut, &brush("b", None)));
        assert!(super::cuts(&brush("c", None), &brush("d", Some("wall"))));
    }
    use super::*;
    use crate::{Command, Editor};
    fn brush(id: &str, operation: BrushOperation, size: [f32; 3]) -> Entity {
        Entity::new(
            id,
            id,
            EntityKind::Brush {
                operation,
                size,
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
            },
        )
    }
    #[test]
    fn subtraction_produces_inner_surface_and_no_internal_faces() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        e.apply(vec![
            Command::Put {
                entity: brush("a", BrushOperation::Add, [4.; 3]),
            },
            Command::Put {
                entity: brush("b", BrushOperation::Subtract, [2.; 3]),
            },
        ])
        .unwrap();
        let scene = evaluate(&e.project).unwrap();
        let mesh = &scene.meshes[0];
        // Surface area of outer cube plus the inner cavity.
        let area: f32 = mesh
            .positions
            .chunks_exact(3)
            .map(|p| {
                let a = sub(p[1], p[0]);
                let b = sub(p[2], p[0]);
                let c = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt() / 2.
            })
            .sum();
        assert!((area - 120.).abs() < 1e-5);
        assert_eq!(mesh.positions.len(), mesh.normals.len());
        assert_eq!(mesh.positions.len(), mesh.uvs.len());
    }
    #[test]
    fn nearly_flush_brush_faces_leave_no_slivers() {
        let mut p = Project::new("flush");
        for (id, translation, size) in [
            ("wall", [4.9, 3.0, 0.0], [0.2, 6.0, 7.6]),
            ("roof", [0.0, 6.1, 0.0], [10.0, 0.2, 8.0]),
            ("step-a", [-1.46, 0.6, -3.2], [0.28, 1.2, 1.2]),
            ("step-b", [-1.18, 0.7, -3.2], [0.28, 1.4, 1.2]),
        ] {
            let mut b = brush(id, BrushOperation::Add, size);
            b.transform.translation = translation;
            p.entities.insert(b.id.clone(), b);
        }
        assert_eq!(evaluate(&p).unwrap().meshes.len(), 4);
    }
    #[test]
    fn targeted_cut_leaves_other_brushes_whole() {
        let mut p = Project::new("targets");
        let mut cut = brush("cut", BrushOperation::Subtract, [2.; 3]);
        let EntityKind::Brush { targets, .. } = &mut cut.kind else {
            unreachable!()
        };
        targets.push("slab".into());
        for e in [
            brush("slab", BrushOperation::Add, [4., 1., 4.]),
            brush("step", BrushOperation::Add, [1.; 3]),
            cut,
        ] {
            p.entities.insert(e.id.clone(), e);
        }
        let scene = evaluate(&p).unwrap();
        let reach = |id: &str| {
            scene
                .meshes
                .iter()
                .filter(|m| m.entity_id == id)
                .flat_map(|m| &m.positions)
                .fold(0.0_f32, |high, v| high.max(v[1]))
        };
        // The step stands inside the hole and keeps its full height.
        assert_eq!(reach("step"), 0.5);
        assert_eq!(reach("slab"), 0.5);
        p.validate().unwrap();
        p.entities.remove("slab");
        // A cutter whose targets are gone cuts nothing.
        assert_eq!(evaluate(&p).unwrap().meshes[0].entity_id, "step");
    }
    #[test]
    fn rotated_mirrored_box_has_outward_normals_and_uvs() {
        let mut project = Project::new("rotated");
        let mut b = brush("box", BrushOperation::Add, [2., 4., 6.]);
        b.transform.rotation = [0.2, 0.7, -0.4];
        b.transform.scale = [-2., 0.5, 1.5];
        b.transform.translation = [3., 4., 5.];
        project.entities.insert(b.id.clone(), b);
        let a = evaluate(&project).unwrap();
        let b = evaluate(&project).unwrap();
        assert_eq!(a, b);
        let mesh = &a.meshes[0];
        assert_eq!(mesh.indices.len(), 36);
        assert_eq!(mesh.uvs.len(), 36);
        for (p, n) in mesh.positions.iter().zip(&mesh.normals) {
            assert!(dot(sub(*p, [3., 4., 5.]), *n) > 0.0);
            assert!((dot(*n, *n) - 1.).abs() < 1e-5);
        }
        assert!(mesh.uvs.iter().all(|uv| uv.iter().all(|v| v.is_finite())));
    }
    #[test]
    fn rotated_subtraction_rejects_only_intersection() {
        let mut p = Project::new("cut");
        let mut add = brush("add", BrushOperation::Add, [6., 1., 1.]);
        add.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
        p.entities.insert(add.id.clone(), add);
        let mut cut = brush("cut", BrushOperation::Subtract, [0.5; 3]);
        cut.transform.translation = [1., 0., 1.];
        p.entities.insert(cut.id.clone(), cut.clone());
        // Inside the enclosing AABB, outside the oriented box.
        assert!(evaluate(&p).is_ok());
        cut.transform.translation = [0., 0., 0.];
        p.entities.insert(cut.id.clone(), cut.clone());
        assert!(
            evaluate(&p)
                .unwrap_err()
                .to_string()
                .contains("rotated CSG")
        );
        let add = p.entities.get_mut("add").unwrap();
        add.transform.rotation = [0.; 3];
        cut.transform.rotation[0] = 0.3;
        p.entities.insert(cut.id.clone(), cut);
        assert!(
            evaluate(&p)
                .unwrap_err()
                .to_string()
                .contains("rotated CSG")
        );
    }
    #[test]
    fn mirrored_patch_preserves_front_face_and_uv_pairing() {
        let mut p = Project::new("patch");
        let mut e = Entity::new(
            "p",
            "p",
            EntityKind::MeshPatch {
                vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                indices: vec![0, 1, 2],
                uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
                material: None,
            },
        );
        e.transform.scale = [-1., 2., 1.];
        p.entities.insert(e.id.clone(), e);
        let result = evaluate(&p).unwrap();
        let m = &result.meshes[0];
        assert!(m.normals[0][2] > 0.999);
        assert_eq!(m.uvs, vec![[0., 0.], [0., 1.], [1., 0.]]);
    }
    #[test]
    fn mesh_uvs_and_terrain_evaluate() {
        let mut e = Editor::new(Project::new("test")).unwrap();
        e.apply(vec![
            Command::Put {
                entity: Entity::new(
                    "mesh",
                    "mesh",
                    EntityKind::MeshPatch {
                        vertices: vec![[0., 0., 0.], [1., 0., 0.], [0., 1., 0.]],
                        indices: vec![0, 1, 2],
                        uvs: vec![[0., 0.], [1., 0.], [0., 1.]],
                        material: None,
                    },
                ),
            },
            Command::Put {
                entity: Entity::new(
                    "terrain",
                    "terrain",
                    EntityKind::Terrain {
                        width: 2,
                        depth: 2,
                        spacing: 1.,
                        heights: vec![0.; 4],
                        material: None,
                    },
                ),
            },
        ])
        .unwrap();
        let scene = evaluate(&e.project).unwrap();
        assert_eq!(scene.meshes[0].uvs, vec![[0., 0.], [1., 0.], [0., 1.]]);
        assert_eq!(scene.meshes[1].indices.len(), 6);
        assert!(scene.meshes[1].normals.iter().all(|n| n[1] > 0.99));
    }
}
