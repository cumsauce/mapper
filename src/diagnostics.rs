//! Read-only, headless map checks over a project snapshot.
pub mod audit;
pub mod coincident;
mod linked;
pub(crate) use linked::{CollisionFrom, collision_model};
pub mod pairs;
pub mod routes;
pub mod sections;
mod solids;
pub mod surfaces;
pub mod views;

use crate::{EntityKind, Project};
use scene_queries::{PointContainment, TriangleIndex};
use serde::Serialize;
use surfaces::{Geometry, GeometryScope};

const SURFACE_EPSILON: f32 = 0.0001;
const UP: [f32; 3] = [0., 1., 0.];
const DOWN: [f32; 3] = [0., -1., 0.];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SurfaceSource {
    MapGeometry,
    BoxCollider,
    SphereCollider,
    CapsuleCollider,
    LinkedGeometry,
}

#[derive(Debug, Serialize)]
pub struct SurfaceHit<'a> {
    pub entity_id: &'a str,
    pub position: [f32; 3],
    pub distance_m: f32,
    pub source: SurfaceSource,
    pub normal: [f32; 3],
}

#[derive(Debug, Serialize)]
pub struct SpawnCheck<'a> {
    pub marker_id: &'a str,
    /// Null if unsupported colliders make the result incomplete.
    pub passed: Option<bool>,
    /// Closest surface below the marker, including back faces.
    pub below: Option<SurfaceHit<'a>>,
    pub supported: bool,
    /// Explicit solid colliders that enclose the spawn marker.
    pub inside_colliders: Vec<&'a str>,
    /// First obstruction within the requested vertical clearance.
    pub obstruction: Option<SurfaceHit<'a>>,
}

#[derive(Debug, Serialize)]
pub struct SpawnReport<'a> {
    pub checks: Vec<SpawnCheck<'a>>,
    pub unsupported_colliders: Vec<&'a str>,
}

/// Check visible markers with category `spawn`. Use the evaluated brush, patch,
/// and terrain surfaces plus authored colliders. Linked props are visual;
/// their gameplay collision needs to be authored separately.
pub fn check_spawns<'a>(
    project: &'a Project,
    marker_id: Option<&str>,
    standing_height_m: f32,
    max_drop_m: f32,
) -> Result<SpawnReport<'a>, String> {
    if !standing_height_m.is_finite()
        || standing_height_m <= SURFACE_EPSILON
        || !max_drop_m.is_finite()
        || max_drop_m < 0.
    {
        return Err(
            "standing_height_m must exceed 0.0001 and max_drop_m must be nonnegative, both finite"
                .into(),
        );
    }

    let markers: Vec<_> = project
        .entities
        .values()
        .filter(|entity| {
            !entity.hidden
                && matches!(&entity.kind, EntityKind::Marker {category} if category == "spawn")
                && marker_id.is_none_or(|id| entity.id == id)
        })
        .collect();
    if markers.is_empty() {
        return match marker_id {
            Some(id) => Err(format!("no visible spawn marker with ID `{id}`")),
            None => Ok(SpawnReport {
                checks: vec![],
                unsupported_colliders: vec![],
            }),
        };
    }

    let geometry = Geometry::evaluate(project, None, GeometryScope::Collision, None)?;
    let unsupported_colliders: Vec<_> = geometry
        .unavailable
        .iter()
        .map(|obj| obj.entity_id)
        .collect();
    let index = geometry.indexed();
    let colliders: Vec<_> = geometry
        .surfaces
        .iter()
        .filter(|surface| surface.source != SurfaceSource::MapGeometry)
        .map(|surface| {
            (
                surface.id,
                TriangleIndex::new(surface.triangles().collect()),
            )
        })
        .collect();

    let checks = markers
        .into_iter()
        .map(|marker| {
            let mut origin = marker.transform.translation;
            origin[1] += SURFACE_EPSILON;
            let (below, supported) = index
                .raycast(origin, DOWN, max_drop_m + SURFACE_EPSILON)
                .map_or((None, false), |mut hit| {
                    let facing_up = hit.normal[1] > 0.;
                    hit.distance_m = (hit.distance_m - SURFACE_EPSILON).max(0.);
                    (Some(hit), facing_up)
                });
            let obstruction = below.as_ref().filter(|_| supported).and_then(|floor| {
                let mut origin = floor.position;
                origin[1] += SURFACE_EPSILON;
                index
                    .raycast(origin, UP, standing_height_m - SURFACE_EPSILON)
                    .map(|mut hit| {
                        hit.distance_m += SURFACE_EPSILON;
                        hit
                    })
            });
            let inside_colliders: Vec<_> = colliders
                .iter()
                .filter(|(_, collider)| {
                    collider.classify_closed_point(marker.transform.translation, SURFACE_EPSILON)
                        == Some(PointContainment::Inside)
                })
                .map(|(id, _)| *id)
                .collect();
            SpawnCheck {
                marker_id: &marker.id,
                passed: if inside_colliders.is_empty() {
                    unsupported_colliders
                        .is_empty()
                        .then_some(supported && obstruction.is_none())
                } else {
                    Some(false)
                },
                below,
                supported,
                inside_colliders,
                obstruction,
            }
        })
        .collect();
    Ok(SpawnReport {
        checks,
        unsupported_colliders,
    })
}

/// A model in the project folder and the space it takes at identity.
#[derive(Debug, serde::Serialize)]
pub struct Asset {
    pub asset: String,
    pub size: Option<[f32; 3]>,
    pub min: Option<[f32; 3]>,
    pub max: Option<[f32; 3]>,
    pub triangles: usize,
    /// Why it could not be measured.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

/// The project's glTF models, up to 500, and whether more were left out.
pub fn list_assets(root: &std::path::Path, query: &str) -> (Vec<Asset>, bool) {
    fn visit(dir: &std::path::Path, found: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let hidden = entry.file_name().to_string_lossy().starts_with('.');
            match entry.file_type() {
                Ok(kind) if kind.is_dir() && !hidden => visit(&path, found),
                Ok(kind)
                    if kind.is_file()
                        && path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                            e.eq_ignore_ascii_case("glb") || e.eq_ignore_ascii_case("gltf")
                        }) =>
                {
                    found.push(path)
                }
                _ => {}
            }
        }
    }
    let mut found = Vec::new();
    visit(root, &mut found);
    let query = query.to_lowercase();
    let mut paths: Vec<_> = found
        .iter()
        .filter_map(|path| path.strip_prefix(root).ok())
        .filter(|path| path.to_string_lossy().to_lowercase().contains(&query))
        .collect();
    paths.sort();
    let truncated = paths.len() > 500;
    let assets = paths
        .into_iter()
        .take(500)
        .map(|path| {
            let entity = crate::Entity::new(
                "asset",
                "asset",
                crate::EntityKind::LinkedProp {
                    asset: path.to_owned(),
                    source: None,
                    body: Default::default(),
                },
            );
            let mut asset = Asset {
                asset: path.to_string_lossy().into_owned(),
                size: None,
                min: None,
                max: None,
                triangles: 0,
                error: None,
            };
            match linked::load_linked_mesh(&entity, root, path) {
                Ok(mesh) => {
                    asset.triangles = mesh.indices.len() / 3;
                    if let Some(bounds) =
                        scene_queries::Bounds::from_points(mesh.positions.iter().copied())
                    {
                        let (min, max) = (bounds.min, bounds.max);
                        asset.size = Some(std::array::from_fn(|i| max[i] - min[i]));
                        asset.min = Some(min);
                        asset.max = Some(max);
                    }
                }
                Err(error) => asset.error = Some(error),
            }
            asset
        })
        .collect();
    (assets, truncated)
}

/// The highest terrain, brush or mesh patch surface at (x, z).
pub fn ground_height(project: &crate::Project, x: f32, z: f32) -> Result<Option<f32>, String> {
    let mut ground = project.clone();
    ground
        .entities
        .retain(|_, e| !matches!(e.kind, crate::EntityKind::LinkedProp { .. }));
    let geometry =
        surfaces::Geometry::evaluate(&ground, None, surfaces::GeometryScope::Visual, None)?;
    Ok(crate::shaping::height_at(geometry.triangles(), x, z))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushOperation, ColliderShape, Entity};

    fn fixture() -> Project {
        let mut project = Project::new("Spawn check");
        let mut floor = Entity::new(
            "floor",
            "Floor",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [4., 1., 4.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        floor.transform.translation = [0., -0.5, 0.];
        let mut spawn = Entity::new(
            "entry",
            "Entry",
            EntityKind::Marker {
                category: "spawn".into(),
            },
        );
        spawn.transform.translation = [0., 0.2, 0.];
        project.entities.insert(floor.id.clone(), floor);
        project.entities.insert(spawn.id.clone(), spawn);
        project
    }

    #[test]
    fn finds_floor_and_low_box_collider() -> Result<(), String> {
        let mut project = fixture();
        let report = check_spawns(&project, Some("entry"), 1.8, 0.5)?;
        let check = &report.checks[0];
        assert_eq!(check.passed, Some(true));
        let hit = check.below.as_ref().ok_or("missing floor hit")?;
        assert_eq!(hit.entity_id, "floor");
        assert!((hit.distance_m - 0.2).abs() < 1e-5);

        let mut obstruction = Entity::new(
            "ceiling",
            "Ceiling",
            EntityKind::Collider {
                shape: ColliderShape::Box {
                    size: [2., 0.2, 2.],
                },
            },
        );
        obstruction.transform.translation = [0., 1.5, 0.];
        obstruction.transform.rotation[1] = 0.3;
        project.entities.insert(obstruction.id.clone(), obstruction);
        let report = check_spawns(&project, None, 1.8, 0.5)?;
        assert_eq!(report.checks[0].passed, Some(false));
        let hit = report.checks[0]
            .obstruction
            .as_ref()
            .ok_or("missing obstruction")?;
        assert_eq!(hit.entity_id, "ceiling");
        assert_eq!(hit.source, SurfaceSource::BoxCollider);
        assert!((hit.distance_m - 1.4).abs() < 1e-5);
        assert_eq!(
            check_spawns(&project, None, 1.2, 0.5)?.checks[0].passed,
            Some(true)
        );
        Ok(())
    }

    #[test]
    fn rejects_spawn_inside_collider_even_with_a_floor_and_no_overhead_hit() -> Result<(), String> {
        let mut project = fixture();
        let mut cover = Entity::new(
            "volume",
            "Volume",
            EntityKind::Collider {
                shape: ColliderShape::Box { size: [2., 5., 2.] },
            },
        );
        cover.transform.translation[1] = 1.5;
        project.entities.insert(cover.id.clone(), cover);
        let report = check_spawns(&project, None, 1.8, 0.5)?;
        let check = &report.checks[0];
        assert!(check.supported);
        assert!(check.obstruction.is_none());
        assert_eq!(check.inside_colliders, ["volume"]);
        assert_eq!(check.passed, Some(false));
        Ok(())
    }

    #[test]
    fn reports_no_floor_and_incomplete_collision_separately() -> Result<(), String> {
        let mut project = fixture();
        assert_eq!(
            check_spawns(&project, None, 1.8, 0.1)?.checks[0].passed,
            Some(false)
        );
        project.entities.insert(
            "ownerless".into(),
            Entity::new(
                "ownerless",
                "Ownerless mesh",
                EntityKind::Collider {
                    shape: ColliderShape::Mesh,
                },
            ),
        );
        let report = check_spawns(&project, None, 1.8, 0.5)?;
        assert_eq!(report.unsupported_colliders, ["ownerless"]);
        assert_eq!(report.checks[0].passed, None);
        project
            .entities
            .get_mut("entry")
            .ok_or("missing spawn")?
            .hidden = true;
        assert!(check_spawns(&project, None, 1.8, 0.5)?.checks.is_empty());
        assert!(check_spawns(&project, Some("entry"), 1.8, 0.5).is_err());
        Ok(())
    }
}
