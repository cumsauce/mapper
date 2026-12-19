//! Deterministic evaluation of authored geometry into world-space triangles.
//! Brushes of any shape and angle are cut and joined by the solid kernel.
mod brushes;
mod colliders;
mod terrain;
#[cfg(test)]
mod tests;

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
    /// Feeds what it draws (its triangles, material and detail, not whose it
    /// is) to `state`, for telling whether a mesh changed.
    pub fn hash_drawn(&self, state: &mut impl std::hash::Hasher) {
        use std::hash::Hash;
        self.material.hash(state);
        (self.natural_tile, self.detail as u8).hash(state);
        self.indices.hash(state);
        for list in [
            self.positions.as_flattened(),
            self.normals.as_flattened(),
            self.uvs.as_flattened(),
        ] {
            hash_floats(list, state);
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
/// Feeds the floats' bits to `state` a block at a time, which a hasher takes
/// many times faster than a float at a time.
pub(crate) fn hash_floats(values: &[f32], state: &mut impl std::hash::Hasher) {
    state.write_usize(values.len());
    let mut block = [0u8; 4096];
    for chunk in values.chunks(block.len() / 4) {
        for (bytes, v) in block.as_chunks_mut::<4>().0.iter_mut().zip(chunk) {
            *bytes = v.to_bits().to_ne_bytes();
        }
        state.write(&block[..chunk.len() * 4]);
    }
}
fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
pub(crate) fn transformed(p: [f32; 3], t: &Transform) -> [f32; 3] {
    Placing::of(t).at(p)
}
/// A transform with its angles' sines and cosines worked out once, for
/// placing many points.
#[derive(Clone, Copy)]
pub(crate) struct Placing {
    translation: [f32; 3],
    scale: [f32; 3],
    /// `(sin, cos)` of the turn about x, y and z.
    turn: [(f32, f32); 3],
}
impl Placing {
    pub(crate) fn of(t: &Transform) -> Self {
        Self {
            translation: t.translation,
            scale: t.scale,
            turn: t.rotation.map(f32::sin_cos),
        }
    }
    /// Where the transform puts `p`.
    pub(crate) fn at(&self, p: [f32; 3]) -> [f32; 3] {
        let t = self;
        let [x, y, z] = [p[0] * t.scale[0], p[1] * t.scale[1], p[2] * t.scale[2]];
        let [(sx, cx), (sy, cy), (sz, cz)] = t.turn;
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
    // Each entity's triangles depend on it alone: every core takes entities
    // in turn, and the results come back in the entities' order.
    let shown: Vec<&Entity> = project.entities.values().filter(|e| !e.hidden).collect();
    for part in crate::parallel::map(&shown, |e| part_of(e, far)) {
        match part? {
            Part::None => {}
            Part::Solid(brush) => solids.push(brush),
            Part::Mesh(mesh) => scene.meshes.push(mesh),
        }
    }
    brushes::evaluate(&solids, &mut scene)?;
    gather(&mut scene, authored);
    scene.meshes.sort_by(|a, b| a.entity_id.cmp(&b.entity_id));
    Ok(scene)
}
/// What one entity adds to the scene.
enum Part<'a> {
    None,
    /// A brush, for the solid kernel to cut and join with the others.
    Solid(brushes::Brush<'a>),
    Mesh(EvaluatedMesh),
}

/// What `e` draws by itself; `far` as for [`evaluate_levels`].
fn part_of(e: &Entity, far: bool) -> Result<Part<'_>, GeometryError> {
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
            Ok(Part::Solid(brushes::Brush {
                entity: e,
                operation: *operation,
                size: *size,
                shape: *shape,
                skin: Skin {
                    material,
                    mapping,
                    faces,
                },
            }))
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
                return Ok(Part::None);
            }
            validate_transform(&e.transform)?;
            let mut mesh = EvaluatedMesh::new(e, material);
            mesh.natural_tile = uvs.is_empty() || *uvs_in_meters;
            mesh.detail = *detail;
            mesh.positions.reserve_exact(indices.len());
            mesh.normals.reserve_exact(indices.len());
            mesh.uvs.reserve_exact(indices.len());
            mesh.indices.reserve_exact(indices.len());
            let placing = Placing::of(&e.transform);
            for tri in indices.as_chunks::<3>().0 {
                let i = [tri[0] as usize, tri[1] as usize, tri[2] as usize];
                let p = i.map(|j| placing.at(vertices[j]));
                let uv = i.map(|j| {
                    if uvs.is_empty() {
                        [vertices[j][0], vertices[j][2]]
                    } else {
                        uvs[j]
                    }
                });
                emit_triangle(&mut mesh, p, uv, &e.transform)?;
            }
            Ok(Part::Mesh(mesh))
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
            let mesh = terrain::mesh(e, field, material);
            Ok(Part::Mesh(mesh))
        }
        _ => Ok(Part::None),
    }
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
