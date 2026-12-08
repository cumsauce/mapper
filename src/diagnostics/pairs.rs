//! Pairwise surface clearance over the same world geometry as other senses.
use super::{
    SurfaceSource,
    solids::{SolidMeasurement, measure_solids},
    surfaces::{Geometry, Unavailable},
};
use scene_queries::{Bounds, TriangleIndex};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct PairReport<'a> {
    pub measurement: Option<SurfaceMeasurement>,
    pub solid: Option<SolidMeasurement>,
    pub solid_unavailable: Vec<Unavailable<'a>>,
    pub unavailable: Vec<Unavailable<'a>>,
}

#[derive(Debug, Serialize)]
pub struct SurfaceMeasurement {
    pub source_a: SurfaceSource,
    pub source_b: SurfaceSource,
    pub distance_m: f32,
    pub point_a: [f32; 3],
    pub point_b: [f32; 3],
    pub box_axis_gap_m: [f64; 3],
    pub meets_clearance: Option<bool>,
}

pub fn measure_pair<'a>(
    mut geometry: Geometry<'a>,
    a: &'a str,
    b: &'a str,
    clearance_m: Option<f32>,
    solid_overlap: bool,
) -> Result<PairReport<'a>, String> {
    if a == b {
        return Err("choose two distinct entity IDs".into());
    }
    if clearance_m.is_some_and(|distance| !distance.is_finite() || distance < 0.) {
        return Err("clearance_m must be finite and nonnegative".into());
    }

    let mut pair = [None, None];
    for (slot, id) in pair.iter_mut().zip([a, b]) {
        *slot = geometry
            .surfaces
            .iter()
            .find(|surface| surface.id == id)
            .and_then(|surface| {
                let triangles: Vec<_> = surface.triangles().collect();
                let bounds = Bounds::from_points(triangles.iter().copied().flatten())?;
                Some((surface.source, bounds, TriangleIndex::new(triangles)))
            });
        if slot.is_none() && !geometry.unavailable.iter().any(|item| item.entity_id == id) {
            geometry.unavailable.push(Unavailable {
                entity_id: id,
                reason: "no_surface_in_scope",
                detail: None,
            });
        }
    }
    let [index_a, index_b] = pair;
    let measurement = index_a.zip(index_b).and_then(
        |((source_a, box_a, index_a), (source_b, box_b, index_b))| {
            let hit = index_a.nearest_pair(&index_b, f32::INFINITY)?;
            Some(SurfaceMeasurement {
                source_a,
                source_b,
                distance_m: hit.distance,
                point_a: hit.point_a,
                point_b: hit.point_b,
                box_axis_gap_m: box_a.axis_gaps(box_b),
                meets_clearance: clearance_m.map(|minimum| hit.distance >= minimum),
            })
        },
    );
    let (solid, solid_unavailable) = if solid_overlap {
        measure_solids(&geometry, [a, b], measurement.as_ref())
    } else {
        (None, vec![])
    };
    Ok(PairReport {
        measurement,
        solid,
        solid_unavailable,
        unavailable: geometry.unavailable,
    })
}

#[cfg(test)]
mod tests {
    use super::super::surfaces::GeometryScope;
    use super::*;
    use crate::{ColliderShape, Entity, EntityKind, Project};

    #[test]
    fn reports_diagonal_clearance_and_witnesses() -> Result<(), String> {
        let mut project = Project::new("Clearance");
        for (id, translation) in [("a", [0.; 3]), ("b", [2., 2., 0.])] {
            let mut entity = Entity::new(
                id,
                id,
                EntityKind::Collider {
                    shape: ColliderShape::Box { size: [1.; 3] },
                },
            );
            entity.transform.translation = translation;
            project.entities.insert(id.to_owned(), entity);
        }

        let geometry = Geometry::evaluate(&project, None, GeometryScope::Collision, None)?;
        let report = measure_pair(geometry, "a", "b", Some(1.5), true)?;
        let hit = report.measurement.ok_or("expected witnesses")?;
        assert!((hit.distance_m - 2_f32.sqrt()).abs() < 1e-5);
        assert_eq!(hit.meets_clearance, Some(false));
        assert!((hit.point_a[0] - 0.5).abs() < 1e-5);
        assert!((hit.point_b[0] - 1.5).abs() < 1e-5);
        Ok(())
    }
}
