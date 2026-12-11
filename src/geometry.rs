//! Deterministic evaluation of authored geometry into world-space triangles.
//! Brushes of any shape and angle are cut and joined by the solid kernel.
mod brushes;
mod colliders;

use crate::{BrushShape, Entity, EntityKind, Face, FaceStyle, Mapping, Project, Transform};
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
    /// The level of detail of the patch it came from.
    pub detail: crate::Detail,
}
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
/// Projects along whichever axis the surface faces most.
pub(crate) fn box_uv(normal: [f32; 3], p: [f32; 3], mapping: &Mapping) -> [f32; 2] {
    let [x, y, z] = normal;
    let face = if y.abs() >= x.abs().max(z.abs()) {
        if y > 0. { Face::Top } else { Face::Bottom }
    } else if x.abs() > z.abs() {
        if x > 0. { Face::Right } else { Face::Left }
    } else if z > 0. {
        Face::Front
    } else {
        Face::Back
    };
    face_uv(face, p, mapping)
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
            detail: crate::Detail::All,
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
pub(crate) fn transformed(p: [f32; 3], t: &Transform) -> [f32; 3] {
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
/// Evaluates all renderable surfaces. Linked assets, lights, markers and explicit
/// colliders remain authored metadata; mesh triangles can also be used as collision.
pub fn evaluate(project: &Project) -> Result<EvaluatedScene, GeometryError> {
    evaluate_levels(project, false)
}

/// [`evaluate`], with `far` also the patches only drawn in the distance
/// ([`crate::Detail::Far`]), which only export wants.
pub(crate) fn evaluate_levels(
    project: &Project,
    far: bool,
) -> Result<EvaluatedScene, GeometryError> {
    project
        .validate()
        .map_err(|e| GeometryError(e.to_string()))?;
    let authored = project;
    let (lowered, _) = crate::generate::lower(project);
    let project = lowered.as_ref();
    let mut scene = EvaluatedScene::default();
    let mut solids = Vec::new();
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
                shape,
                ..
            } => {
                validate_transform(&e.transform)?;
                if size.iter().any(|x| !x.is_finite() || *x <= 0.) {
                    return Err(GeometryError(format!(
                        "brush {} must have positive finite dimensions",
                        e.id
                    )));
                }
                solids.push(brushes::Brush {
                    entity: e,
                    operation: *operation,
                    size: *size,
                    shape: *shape,
                    skin: Skin {
                        material,
                        mapping,
                        faces,
                    },
                });
            }
            EntityKind::MeshPatch {
                vertices,
                indices,
                uvs,
                material,
                uvs_in_meters,
                detail,
            } => {
                if *detail == crate::Detail::Far && !far {
                    continue;
                }
                validate_transform(&e.transform)?;
                let mut mesh = EvaluatedMesh::new(e, material);
                mesh.natural_tile = uvs.is_empty() || *uvs_in_meters;
                mesh.detail = *detail;
                for tri in indices.as_chunks::<3>().0 {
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
                ..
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
                let field = crate::heightfield::Field::of(&e.kind).ok_or_else(|| {
                    GeometryError(format!("terrain {} heights do not fill its grid", e.id))
                })?;
                let mut mesh = EvaluatedMesh::new(e, material);
                mesh.natural_tile = true;
                let drawn = field.mesh();
                let t = &e.transform;
                let origin = transformed([0.; 3], t);
                let mirrored = t.scale.iter().product::<f32>() < 0.0;
                let up = sub(transformed([0., 1., 0.], t), origin);
                for (p, slope) in drawn.positions.iter().zip(&drawn.slopes) {
                    mesh.positions.push(transformed(*p, t));
                    mesh.uvs.push([p[0], p[2]]);
                    // Normals turn with the terrain and stretch against its scale.
                    let n = sub(
                        transformed(
                            [
                                slope[0] / t.scale[0],
                                slope[1] / t.scale[1],
                                slope[2] / t.scale[2],
                            ],
                            &Transform {
                                translation: [0.; 3],
                                rotation: t.rotation,
                                scale: [1.; 3],
                            },
                        ),
                        [0.; 3],
                    );
                    let len = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-12);
                    let sign = if n[0] * up[0] + n[1] * up[1] + n[2] * up[2] < 0. {
                        -1.
                    } else {
                        1.
                    };
                    mesh.normals
                        .push([sign * n[0] / len, sign * n[1] / len, sign * n[2] / len]);
                }
                for tri in drawn.indices.chunks(3) {
                    if mirrored {
                        mesh.indices.extend([tri[0], tri[2], tri[1]]);
                    } else {
                        mesh.indices.extend_from_slice(tri);
                    }
                }
                scene.meshes.push(mesh);
            }
            _ => {}
        }
    }
    brushes::evaluate(&solids, &mut scene)?;
    gather(&mut scene, authored);
    scene.meshes.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
    Ok(scene)
}
/// Names generated meshes after the entity that was authored, and joins
/// those sharing a material so a block of copies draws as few meshes.
fn gather(scene: &mut EvaluatedScene, authored: &Project) {
    let mut joined: BTreeMap<(String, Option<String>, bool, crate::Detail), EvaluatedMesh> =
        BTreeMap::new();
    let mut kept = Vec::new();
    for mut mesh in std::mem::take(&mut scene.meshes) {
        if authored.entities.contains_key(&mesh.entity_id) {
            kept.push(mesh);
            continue;
        }
        mesh.entity_id = crate::instance::owner(&mesh.entity_id).to_owned();
        let key = (
            mesh.entity_id.clone(),
            mesh.material.clone(),
            mesh.natural_tile,
            mesh.detail,
        );
        match joined.get_mut(&key) {
            Some(into) => into.append(mesh),
            None => {
                joined.insert(key, mesh);
            }
        }
    }
    kept.extend(joined.into_values());
    scene.meshes = kept;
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

/// Whether the subtract brush `cut` applies to the additive brush `add`.
/// A grouped cut only reaches its own group.
fn cuts(cut: &Entity, add: &Entity) -> bool {
    let grouped_apart = cut.group.is_some() && cut.group != add.group;
    !grouped_apart
        && matches!(&cut.kind, EntityKind::Brush { targets, .. }
        if targets.is_empty() || targets.contains(&add.id))
}

/// The highest terrain under a point.
pub fn ground(project: &Project, p: [f32; 2]) -> Option<f32> {
    ground_among(&terrains(project), p)
}

/// The map's terrains, to look heights up among many times.
pub fn terrains(project: &Project) -> Vec<&crate::Entity> {
    project
        .entities
        .values()
        .filter(|e| matches!(e.kind, crate::EntityKind::Terrain { .. }))
        .collect()
}

/// [`ground`] among the given terrains.
pub fn ground_among(terrains: &[&crate::Entity], p: [f32; 2]) -> Option<f32> {
    terrains
        .iter()
        .filter_map(|e| terrain_height(e, p))
        .reduce(f32::max)
}

/// One terrain's height under a point, if it is a visible, unrotated
/// terrain that reaches there.
pub fn terrain_height(e: &crate::Entity, p: [f32; 2]) -> Option<f32> {
    let field = crate::heightfield::Field::of(&e.kind)?;
    let t = &e.transform;
    if e.hidden || t.rotation != [0.; 3] {
        return None;
    }
    let local = [
        (p[0] - t.translation[0]) / t.scale[0],
        (p[1] - t.translation[2]) / t.scale[2],
    ];
    field
        .height(local)
        .map(|y| t.translation[1] + y * t.scale[1])
}

/// The cells of the terrain that is highest under a point: the world plan
/// point of its first sample and the plan size of the finest cells drawn
/// within `reach` meters of it. Each cell is drawn as two triangles split
/// from its +x corner to its +z corner; coarser cells line up with finer.
pub fn ground_grid(
    terrains: &[&crate::Entity],
    p: [f32; 2],
    reach: f32,
) -> Option<([f32; 2], [f32; 2])> {
    let (_, e) = highest_terrain(terrains, p)?;
    let field = crate::heightfield::Field::of(&e.kind)?;
    let t = &e.transform;
    let local = [
        (p[0] - t.translation[0]) / t.scale[0],
        (p[1] - t.translation[2]) / t.scale[2],
    ];
    let cell = field.finest_near(local, reach / t.scale[0].abs().max(1e-6));
    Some((
        [t.translation[0], t.translation[2]],
        [cell * t.scale[0], cell * t.scale[2]],
    ))
}

/// The terrain highest under a plan point, and its height there.
fn highest_terrain<'a>(
    terrains: &[&'a crate::Entity],
    p: [f32; 2],
) -> Option<(f32, &'a crate::Entity)> {
    terrains
        .iter()
        .filter_map(|e| terrain_height(e, p).map(|y| (y, *e)))
        .max_by(|a, b| a.0.total_cmp(&b.0))
}

/// Plan triangles filling `ring` less `holes` (world `[x, z]`), cut along
/// the triangles of the terrain highest under the ring's first point that
/// is over one, so a surface draped from them lies over one terrain
/// triangle each. None when no corner is over a terrain.
pub fn ground_pieces(
    terrains: &[&crate::Entity],
    ring: &[[f32; 2]],
    holes: &[Vec<[f32; 2]>],
) -> Option<Result<Vec<[[f32; 2]; 3]>, String>> {
    let (_, e) = ring.iter().find_map(|p| highest_terrain(terrains, *p))?;
    let field = crate::heightfield::Field::of(&e.kind)?;
    let t = &e.transform;
    let local = |p: &[f32; 2]| {
        [
            (p[0] - t.translation[0]) / t.scale[0],
            (p[1] - t.translation[2]) / t.scale[2],
        ]
    };
    let ring: Vec<[f32; 2]> = ring.iter().map(local).collect();
    let holes: Vec<Vec<[f32; 2]>> = holes
        .iter()
        .map(|h| h.iter().map(local).collect())
        .collect();
    let world = |p: [f32; 2]| {
        [
            t.translation[0] + p[0] * t.scale[0],
            t.translation[2] + p[1] * t.scale[2],
        ]
    };
    Some(
        field
            .pieces(&ring, &holes)
            .map(|pieces| pieces.into_iter().map(|tri| tri.map(world)).collect()),
    )
}

/// The local point that [`transformed`] moves to `p`.
pub(crate) fn untransformed(p: [f32; 3], t: &Transform) -> [f32; 3] {
    let [x, y, z] = [
        p[0] - t.translation[0],
        p[1] - t.translation[1],
        p[2] - t.translation[2],
    ];
    let (sx, cx) = t.rotation[0].sin_cos();
    let (sy, cy) = t.rotation[1].sin_cos();
    let (sz, cz) = t.rotation[2].sin_cos();
    // Undo X, then Y, then Z: the transpose of R = Rx * Ry * Rz.
    let (y1, z1) = (cx * y + sx * z, -sx * y + cx * z);
    let x1 = x;
    let (x2, z2) = (cy * x1 - sy * z1, sy * x1 + cy * z1);
    let y2 = y1;
    let (x3, y3) = (cz * x2 + sz * y2, -sz * x2 + cz * y2);
    let unscale = |v: f32, s: f32| if s == 0. { 0. } else { v / s };
    [
        unscale(x3, t.scale[0]),
        unscale(y3, t.scale[1]),
        unscale(z2, t.scale[2]),
    ]
}

#[cfg(test)]
mod tests {
    use crate::BrushOperation;
    #[test]
    fn untransformed_undoes_transformed() {
        let t = crate::Transform {
            translation: [3., -1., 7.],
            rotation: [0.4, -1.1, 2.3],
            scale: [2., 0.5, 1.5],
        };
        let p = [0.3, 1.7, -2.2];
        let back = super::untransformed(super::transformed(p, &t), &t);
        for k in 0..3 {
            assert!((back[k] - p[k]).abs() < 1e-4, "{back:?} vs {p:?}");
        }
    }
    fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
        a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
    }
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
                    shape: Default::default(),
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
                shape: Default::default(),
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
            .as_chunks::<3>()
            .0
            .iter()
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
    /// Signed volume of every mesh, which is the solid volume when closed.
    fn volume(p: &Project) -> f32 {
        evaluate(p)
            .unwrap()
            .meshes
            .iter()
            .flat_map(|m| m.positions.as_chunks::<3>().0.iter())
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]];
                let cross = [
                    b[1] * c[2] - b[2] * c[1],
                    b[2] * c[0] - b[0] * c[2],
                    b[0] * c[1] - b[1] * c[0],
                ];
                dot(a, cross) / 6.
            })
            .sum()
    }
    #[test]
    fn turned_brushes_cut_each_other() {
        let mut p = Project::new("cut");
        let mut add = brush("add", BrushOperation::Add, [6., 1., 1.]);
        add.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
        p.entities.insert(add.id.clone(), add);
        let mut cut = brush("cut", BrushOperation::Subtract, [0.5, 2., 0.5]);
        cut.transform.rotation[1] = std::f32::consts::FRAC_PI_4;
        p.entities.insert(cut.id.clone(), cut);
        assert!((volume(&p) - (6. - 0.25)).abs() < 1e-3);
    }
    #[test]
    fn shapes_fill_their_size_and_take_cuts() {
        for (shape, solid) in [
            (BrushShape::Box, 8.),
            (BrushShape::Wedge, 4.),
            (BrushShape::Stairs { steps: 2 }, 6.),
            (
                BrushShape::Cylinder { sides: 64 },
                2. * std::f32::consts::PI,
            ),
        ] {
            let mut p = Project::new("shape");
            let mut add = brush("add", BrushOperation::Add, [2.; 3]);
            if let EntityKind::Brush { shape: own, .. } = &mut add.kind {
                *own = shape;
            }
            p.entities.insert(add.id.clone(), add);
            assert!((volume(&p) - solid).abs() < 0.02, "{shape:?}");
            let mut cut = brush("cut", BrushOperation::Subtract, [4., 1., 4.]);
            cut.transform.translation[1] = -0.5;
            p.entities.insert(cut.id.clone(), cut);
            assert!(volume(&p) < solid * 0.75, "{shape:?}");
        }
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
                uvs_in_meters: Default::default(),
                detail: Default::default(),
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
                        uvs_in_meters: Default::default(),
                        detail: Default::default(),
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
                        layers: Default::default(),
                        holes: Vec::new(),
                        tiles: Default::default(),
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
