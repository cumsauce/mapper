//! Evaluated geometry adapters shared by Mapper's read-only senses.
use super::{SurfaceHit, SurfaceSource, linked::load_linked_mesh};
use crate::{
    ColliderShape, EntityKind, Project,
    geometry::{EvaluatedMesh, collider_geometry, evaluate},
};
use scene_queries::{Bounds, TriangleIndex};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryScope {
    Visual,
    Collision,
    All,
}

#[derive(Debug, Serialize)]
pub struct Unavailable<'a> {
    pub entity_id: &'a str,
    pub reason: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

pub(super) struct Surface<'a> {
    pub id: &'a str,
    pub source: SurfaceSource,
    pub mesh: EvaluatedMesh,
    /// The linked model a `LinkedGeometry` surface was loaded from: the
    /// authored one, or one a generator placed for its owner `id`.
    pub linked: Option<crate::Entity>,
}

impl Surface<'_> {
    pub(super) fn triangles(&self) -> impl Iterator<Item = [[f32; 3]; 3]> + '_ {
        self.mesh
            .indices
            .as_chunks::<3>()
            .0
            .iter()
            .map(|indices| indices.map(|index| self.mesh.positions[index as usize]))
    }
}

/// How much detail a picture needs. Probes and measurements always take
/// [`Lod::Full`]: the geometry exactly as generated.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lod {
    /// Everything as generated.
    Full,
    /// As seen from this point: what is past its kind's `far` distance is
    /// drawn at its far level, and terrain gathered into 1.5 m cells.
    From([f32; 3]),
    /// For a framed picture this many pixels across: once a pixel covers
    /// more than [`COARSE_M`] meters, everything is drawn at its far level
    /// and terrain gathered into cells a pixel across.
    Framed(usize),
}

/// A framed picture coarser than this many meters a pixel draws far levels.
pub const COARSE_M: f32 = 0.15;

pub struct Geometry<'a> {
    pub(super) surfaces: Vec<Surface<'a>>,
    pub unavailable: Vec<Unavailable<'a>>,
}

impl<'a> Geometry<'a> {
    pub fn evaluate(
        project: &'a Project,
        root: Option<&Path>,
        scope: GeometryScope,
        ids: Option<&[String]>,
    ) -> Result<Self, String> {
        Self::evaluate_at(project, root, scope, ids, Lod::Full)
    }

    /// [`Geometry::evaluate`] at the detail a picture needs.
    pub fn evaluate_at(
        project: &'a Project,
        root: Option<&Path>,
        scope: GeometryScope,
        ids: Option<&[String]>,
        lod: Lod,
    ) -> Result<Self, String> {
        let selected = ids.map(|ids| ids.iter().map(String::as_str).collect::<BTreeSet<_>>());
        if let Some(selected) = &selected {
            for &id in selected {
                if !project
                    .entities
                    .get(id)
                    .is_some_and(|entity| !entity.hidden)
                {
                    return Err(format!("no visible entity with ID `{id}`"));
                }
            }
        }
        // An object with several materials arrives as several meshes.
        let mut meshes: BTreeMap<String, crate::geometry::EvaluatedMesh> = BTreeMap::new();
        let evaluated = match lod {
            Lod::Full => evaluate(project).map_err(|e| e.to_string())?.meshes,
            lod => leveled(project, selected.as_ref(), lod)?,
        };
        for mesh in evaluated {
            match meshes.get_mut(&mesh.entity_id) {
                Some(whole) => whole.append(mesh),
                None => {
                    meshes.insert(mesh.entity_id.clone(), mesh);
                }
            }
        }
        let mut geometry = Self {
            surfaces: vec![],
            unavailable: vec![],
        };
        // Generated blocks, roads and buildings, under their authored IDs.
        let wanted = |id: &str| selected.as_ref().is_none_or(|ids| ids.contains(id));
        for entity in project
            .entities
            .values()
            .filter(|e| !e.hidden && wanted(&e.id))
        {
            if let Some(mesh) = meshes.remove(entity.id.as_str()) {
                geometry.surfaces.push(Surface {
                    id: &entity.id,
                    source: SurfaceSource::MapGeometry,
                    mesh,
                    linked: None,
                });
            }
        }
        let (lowered, _) = crate::generate::lower(project);
        for entity in lowered.entities.values().filter(|e| !e.hidden) {
            let Some((id, _)) = project.entities.get_key_value(&entity.id).or_else(|| {
                project
                    .entities
                    .get_key_value(crate::instance::owner(&entity.id))
            }) else {
                continue;
            };
            let id = id.as_str();
            if !wanted(id) {
                continue;
            }
            match &entity.kind {
                EntityKind::Collider { shape } if scope != GeometryScope::Visual => {
                    let source = match shape {
                        ColliderShape::Box { .. } => Some(SurfaceSource::BoxCollider),
                        ColliderShape::Sphere { .. } => Some(SurfaceSource::SphereCollider),
                        ColliderShape::Capsule { .. } => Some(SurfaceSource::CapsuleCollider),
                        ColliderShape::Mesh => None,
                    };
                    match (
                        source,
                        collider_geometry(entity, shape).and_then(|mesh| mesh.to_evaluated(entity)),
                    ) {
                        (Some(source), Ok(mesh)) => geometry.surfaces.push(Surface {
                            id,
                            source,
                            mesh,
                            linked: None,
                        }),
                        (_, Err(error)) => geometry.unavailable.push(Unavailable {
                            entity_id: id,
                            reason: if source.is_none() {
                                "unsupported_collider"
                            } else {
                                "invalid_collider"
                            },
                            detail: Some(error),
                        }),
                        (None, Ok(_)) => unreachable!("ownerless mesh cannot yield geometry"),
                    }
                }
                EntityKind::LinkedProp { asset, .. } if scope != GeometryScope::Collision => {
                    let result = root
                        .ok_or_else(|| "No project directory for linked assets".to_owned())
                        .and_then(|root| load_linked_mesh(entity, root, asset));
                    match result {
                        Ok(mesh) => geometry.surfaces.push(Surface {
                            id,
                            source: SurfaceSource::LinkedGeometry,
                            mesh,
                            linked: Some(entity.clone()),
                        }),
                        Err(error) => geometry.unavailable.push(Unavailable {
                            entity_id: id,
                            reason: "linked_mesh_not_evaluated",
                            detail: Some(error),
                        }),
                    }
                }
                _ => {}
            }
        }
        // Authored order, whichever pass a surface came from.
        geometry.surfaces.sort_by(|a, b| a.id.cmp(b.id));
        Ok(geometry)
    }

    pub(crate) fn triangles(&self) -> impl Iterator<Item = [[f32; 3]; 3]> + '_ {
        self.surfaces.iter().flat_map(Surface::triangles)
    }

    pub fn bounds(&self) -> Option<Bounds> {
        Bounds::from_points(self.surfaces.iter().flat_map(|s| s.triangles().flatten()))
    }

    pub(super) fn indexed(&self) -> IndexedGeometry<'a> {
        let mut triangles = Vec::new();
        let mut owners = Vec::new();
        for surface in &self.surfaces {
            for triangle in surface.triangles() {
                triangles.push(triangle);
                owners.push((surface.id, surface.source));
            }
        }
        IndexedGeometry {
            index: TriangleIndex::new(triangles),
            owners,
        }
    }

    pub fn probe(&self, query: Probe) -> Result<Option<SurfaceHit<'a>>, String> {
        let index = self.indexed();
        match query {
            Probe::Ray {
                origin,
                direction,
                max_distance_m,
            } => {
                validate_point(origin)?;
                validate_point(direction)?;
                validate_distance(max_distance_m)?;
                let length = direction
                    .map(f64::from)
                    .iter()
                    .map(|v| v * v)
                    .sum::<f64>()
                    .sqrt();
                if length == 0. {
                    return Err("ray direction must be nonzero".into());
                }
                let direction = direction.map(|v| (f64::from(v) / length) as f32);
                Ok(index.raycast(origin, direction, max_distance_m.unwrap_or(f32::INFINITY)))
            }
            Probe::Nearest {
                point,
                max_distance_m,
            } => {
                validate_point(point)?;
                validate_distance(max_distance_m)?;
                Ok(index
                    .index
                    .nearest(point, max_distance_m.unwrap_or(f32::INFINITY))
                    .map(|hit| index.hit(hit.triangle, hit.point, hit.distance)))
            }
        }
    }
}

/// The map's meshes in the world at the detail `lod` asks for, of the
/// `selected` entities only.
fn leveled(
    project: &Project,
    selected: Option<&BTreeSet<&str>>,
    lod: Lod,
) -> Result<Vec<EvaluatedMesh>, String> {
    use crate::export::Range;
    let drawn = crate::export::draws(project)?;
    let wanted = |id: &str| selected.is_none_or(|ids| ids.contains(id));
    // The size of the cells terrain corners are gathered into; none draws
    // everything in full.
    let far_error = match lod {
        Lod::Full => None,
        Lod::From(_) => Some(1.5),
        Lod::Framed(pixels) => {
            let (mut lo, mut hi) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
            for draw in drawn.draws.iter().filter(|d| wanted(&d.id)) {
                if matches!(draw.range, Range::Far(_)) {
                    continue;
                }
                for mesh in &drawn.meshes[draw.meshes.clone()] {
                    for p in &mesh.positions {
                        let p = draw.placed(*p);
                        for a in 0..3 {
                            lo[a] = lo[a].min(p[a]);
                            hi[a] = hi[a].max(p[a]);
                        }
                    }
                }
            }
            let across = (0..3).map(|a| hi[a] - lo[a]).fold(0., f32::max);
            let pixel = across / pixels.max(1) as f32;
            (pixel > COARSE_M).then_some(pixel)
        }
    };
    let mut out = Vec::new();
    for draw in drawn.draws.iter().filter(|d| wanted(&d.id)) {
        let shown = match (lod, far_error, draw.range) {
            (_, _, Range::Always) => true,
            (Lod::From(eye), _, _) => draw.seen_from(eye),
            (_, coarse, Range::Near(_)) => coarse.is_none(),
            (_, coarse, Range::Far(_)) => coarse.is_some(),
        };
        if !shown {
            continue;
        }
        let terrain = matches!(
            project.entities.get(&draw.id).map(|e| &e.kind),
            Some(EntityKind::Terrain { .. })
        );
        for mesh in &drawn.meshes[draw.meshes.clone()] {
            let mut mesh = match far_error {
                Some(error) if terrain => crate::export::coarse(mesh, error),
                _ => mesh.clone(),
            };
            mesh.entity_id = draw.id.clone();
            for p in &mut mesh.positions {
                *p = draw.placed(*p);
            }
            for n in &mut mesh.normals {
                *n = draw.turned(*n);
            }
            out.push(mesh);
        }
    }
    Ok(out)
}

fn validate_point(point: [f32; 3]) -> Result<(), String> {
    if point.into_iter().all(f32::is_finite) {
        Ok(())
    } else {
        Err("coordinates must be finite".into())
    }
}

fn validate_distance(distance: Option<f32>) -> Result<(), String> {
    if distance.is_none_or(|v| v.is_finite() && v >= 0.) {
        Ok(())
    } else {
        Err("max_distance_m must be finite and nonnegative".into())
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Probe {
    Ray {
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance_m: Option<f32>,
    },
    Nearest {
        point: [f32; 3],
        max_distance_m: Option<f32>,
    },
}

pub(super) struct IndexedGeometry<'a> {
    index: TriangleIndex,
    owners: Vec<(&'a str, SurfaceSource)>,
}

impl<'a> IndexedGeometry<'a> {
    pub fn raycast(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max_distance: f32,
    ) -> Option<SurfaceHit<'a>> {
        let hit = self.index.raycast(origin, direction)?;
        (hit.distance <= max_distance).then(|| self.hit(hit.triangle, hit.point, hit.distance))
    }

    fn hit(&self, index: usize, position: [f32; 3], distance_m: f32) -> SurfaceHit<'a> {
        let (entity_id, source) = self.owners[index];
        SurfaceHit {
            entity_id,
            position,
            distance_m,
            source,
            normal: self.index.triangle(index).map(normal).unwrap_or_default(),
        }
    }
}

/// Evaluated geometry that owns its owners' IDs, so it outlives the
/// project it came from: a script's snapshot of the map, queried many times.
pub struct Space {
    index: TriangleIndex,
    owners: Vec<(String, SurfaceSource)>,
    bounds: Option<Bounds>,
    /// What could not be evaluated: entity, reason and detail.
    pub unavailable: Vec<(String, &'static str, Option<String>)>,
}

impl Geometry<'_> {
    /// An owned snapshot to query again and again.
    pub fn into_space(self) -> Space {
        let bounds = self.bounds();
        let mut triangles = Vec::new();
        let mut owners = Vec::new();
        for surface in &self.surfaces {
            for triangle in surface.triangles() {
                triangles.push(triangle);
                owners.push((surface.id.to_owned(), surface.source));
            }
        }
        Space {
            index: TriangleIndex::new(triangles),
            owners,
            bounds,
            unavailable: self
                .unavailable
                .into_iter()
                .map(|u| (u.entity_id.to_owned(), u.reason, u.detail))
                .collect(),
        }
    }
}

impl Space {
    pub fn bounds(&self) -> Option<Bounds> {
        self.bounds
    }

    /// The first surface along a ray, within `max` meters.
    pub fn raycast(
        &self,
        origin: [f32; 3],
        direction: [f32; 3],
        max: Option<f32>,
    ) -> Result<Option<SurfaceHit<'_>>, String> {
        validate_point(origin)?;
        validate_point(direction)?;
        validate_distance(max)?;
        let length = direction.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length == 0. {
            return Err("ray direction must be nonzero".into());
        }
        let direction = direction.map(|v| v / length);
        Ok(self
            .index
            .raycast(origin, direction)
            .filter(|hit| hit.distance <= max.unwrap_or(f32::INFINITY))
            .map(|hit| self.hit(hit.triangle, hit.point, hit.distance)))
    }

    /// The surface point nearest `point`, within `max` meters.
    pub fn nearest(
        &self,
        point: [f32; 3],
        max: Option<f32>,
    ) -> Result<Option<SurfaceHit<'_>>, String> {
        validate_point(point)?;
        validate_distance(max)?;
        Ok(self
            .index
            .nearest(point, max.unwrap_or(f32::INFINITY))
            .map(|hit| self.hit(hit.triangle, hit.point, hit.distance)))
    }

    /// The highest surface above or below a plan point.
    pub fn ground(&self, x: f32, z: f32) -> Option<SurfaceHit<'_>> {
        let top = self.bounds?.max[1] + 1.;
        self.raycast([x, top, z], [0., -1., 0.], None)
            .ok()
            .flatten()
    }

    fn hit(&self, index: usize, position: [f32; 3], distance_m: f32) -> SurfaceHit<'_> {
        let (entity_id, source) = &self.owners[index];
        SurfaceHit {
            entity_id,
            position,
            distance_m,
            source: *source,
            normal: self.index.triangle(index).map(normal).unwrap_or_default(),
        }
    }
}

fn normal([a, b, c]: [[f32; 3]; 3]) -> [f32; 3] {
    let [a, b, c] = [a, b, c].map(|p| p.map(f64::from));
    let u: [f64; 3] = std::array::from_fn(|i| b[i] - a[i]);
    let v: [f64; 3] = std::array::from_fn(|i| c[i] - a[i]);
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let length = cross.iter().map(|v| v * v).sum::<f64>().sqrt();
    if length == 0. {
        [0.; 3]
    } else {
        cross.map(|v| (v / length) as f32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushOperation, Entity};

    #[test]
    fn same_geometry_reports_bounds_and_hit_evidence() -> Result<(), String> {
        let mut project = Project::new("Probe");
        let floor = Entity::new(
            "floor",
            "Floor",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [4., 2., 4.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        project.entities.insert(floor.id.clone(), floor);
        let mut obstacle = Entity::new(
            "collider",
            "Collider",
            EntityKind::Collider {
                shape: ColliderShape::Box { size: [1.; 3] },
            },
        );
        obstacle.transform.translation = [0., 3., 0.];
        project.entities.insert(obstacle.id.clone(), obstacle);

        let visual = Geometry::evaluate(&project, None, GeometryScope::Visual, None)?;
        let bounds = visual.bounds().ok_or("visual bounds missing")?;
        assert!((bounds.max[1] - 1.).abs() < 1e-5);
        let ray = Probe::Ray {
            origin: [0., 5., 0.],
            direction: [0., -4., 0.],
            max_distance_m: None,
        };
        let hit = visual.probe(ray)?.ok_or("floor hit missing")?;
        assert_eq!(hit.entity_id, "floor");
        assert!((hit.distance_m - 4.).abs() < 1e-5);
        let collision = Geometry::evaluate(&project, None, GeometryScope::Collision, None)?;
        let hit = collision.probe(ray)?.ok_or("collider hit missing")?;
        assert_eq!(hit.source, SurfaceSource::BoxCollider);
        assert!((hit.distance_m - 1.5).abs() < 1e-5);
        assert!((hit.normal[1] - 1.).abs() < 1e-5);
        let nearest = Probe::Nearest {
            point: [0., 3.75, 0.],
            max_distance_m: Some(0.25),
        };
        let hit = collision
            .probe(nearest)?
            .ok_or("no nearest hit at distance limit")?;
        assert_eq!(hit.entity_id, "collider");
        assert!((hit.distance_m - 0.25).abs() < 1e-5);
        Ok(())
    }
}
