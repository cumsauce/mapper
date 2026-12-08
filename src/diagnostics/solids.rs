//! Optional volume diagnostics for closed map surfaces.
use super::{
    pairs::SurfaceMeasurement,
    surfaces::{Geometry, Unavailable},
};
use scene_solids::{ClosedSolid, VertexIdentity};
use serde::Serialize;

#[derive(Debug, Serialize)]
#[serde(rename_all = "snake_case")]
enum SolidRelation {
    Disjoint,
    Touching,
    Overlapping,
    AContainsB,
    BContainsA,
    Coincident,
}

#[derive(Debug, Serialize)]
pub struct SolidMeasurement {
    relation: SolidRelation,
    volume_a_m3: f64,
    volume_b_m3: f64,
    intersection_volume_m3: f64,
    intersection_bounds: Option<[[f64; 3]; 2]>,
}

pub(super) fn measure_solids<'a>(
    geometry: &Geometry<'a>,
    ids: [&'a str; 2],
    surface: Option<&SurfaceMeasurement>,
) -> (Option<SolidMeasurement>, Vec<Unavailable<'a>>) {
    let mut unavailable = Vec::new();
    let [a, b] = ids.map(|id| {
        let Some(surface) = geometry.surfaces.iter().find(|surface| surface.id == id) else {
            unavailable.push(Unavailable {
                entity_id: id,
                reason: "surface_unavailable",
                detail: None,
            });
            return None;
        };
        let vertices = surface
            .mesh
            .positions
            .iter()
            .map(|vertex| vertex.map(f64::from))
            .collect::<Vec<_>>();
        match ClosedSolid::from_indexed_mesh(
            &vertices,
            surface.mesh.indices.as_chunks::<3>().0,
            VertexIdentity::ExactCoincident,
        ) {
            Ok(solid) => Some(solid),
            Err(error) => {
                unavailable.push(Unavailable {
                    entity_id: id,
                    reason: "closed_solid_unavailable",
                    detail: Some(error.to_string()),
                });
                None
            }
        }
    });
    let Some((a, b)) = a.zip(b) else {
        return (None, unavailable);
    };
    let intersection = match a.intersection(&b) {
        Ok(intersection) => intersection,
        Err(error) => {
            unavailable.extend(ids.map(|id| Unavailable {
                entity_id: id,
                reason: "solid_intersection_failed",
                detail: Some(error.to_string()),
            }));
            return (None, unavailable);
        }
    };
    let a_volume = a.volume();
    let b_volume = b.volume();
    let intersection_volume = intersection.volume;
    let tolerance = a_volume.min(b_volume) * 1e-6;
    let relation = if intersection_volume <= tolerance {
        if surface.is_some_and(|hit| hit.distance_m <= 1e-6) {
            SolidRelation::Touching
        } else {
            SolidRelation::Disjoint
        }
    } else {
        match (
            a_volume - intersection_volume <= tolerance,
            b_volume - intersection_volume <= tolerance,
        ) {
            (true, true) => SolidRelation::Coincident,
            (false, true) => SolidRelation::AContainsB,
            (true, false) => SolidRelation::BContainsA,
            (false, false) => SolidRelation::Overlapping,
        }
    };
    (
        Some(SolidMeasurement {
            relation,
            volume_a_m3: a_volume,
            volume_b_m3: b_volume,
            intersection_volume_m3: intersection_volume,
            intersection_bounds: intersection.bounds.map(|bounds| [bounds.min, bounds.max]),
        }),
        unavailable,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ColliderShape, Entity, EntityKind, Project,
        diagnostics::{pairs::measure_pair, surfaces::GeometryScope},
    };

    #[test]
    fn solid_containment_is_distinct_from_surface_clearance() -> Result<(), String> {
        let mut project = Project::new("Containment");
        for (id, size) in [("outer", 4.), ("inner", 2.)] {
            let entity = Entity::new(
                id,
                id,
                EntityKind::Collider {
                    shape: ColliderShape::Box { size: [size; 3] },
                },
            );
            project.entities.insert(id.to_owned(), entity);
        }
        let geometry = Geometry::evaluate(&project, None, GeometryScope::Collision, None)?;
        let report = measure_pair(geometry, "outer", "inner", None, true)?;
        let hit = report.measurement.ok_or("missing surface gap")?;
        assert!((hit.distance_m - 1.).abs() < 1e-5);
        let solid = report.solid.ok_or("missing volume result")?;
        assert!(matches!(solid.relation, SolidRelation::AContainsB));
        assert!((solid.intersection_volume_m3 - 8.).abs() < 1e-5);
        Ok(())
    }
}
