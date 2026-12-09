//! Axis-aligned sections of the evaluated map and its box colliders.
use super::{
    SurfaceSource,
    surfaces::{Geometry, GeometryScope, Surface, Unavailable},
};
use crate::Project;
use scene_queries::{Bounds, SectionAxis};
use serde::Serialize;
use std::{collections::HashSet, path::Path};

type Segment = [[f64; 2]; 2];

#[derive(Debug, Serialize)]
struct SectionEntity<'a> {
    entity_id: &'a str,
    source: SurfaceSource,
    segments: Vec<Segment>,
}

#[derive(Debug, Serialize)]
pub struct SectionReport<'a> {
    sections: Vec<SectionEntity<'a>>,
    unavailable: Vec<Unavailable<'a>>,
    total_segments: usize,
    next_offset: Option<usize>,
}

#[derive(Debug, Clone, Copy)]
pub struct SectionRequest<'a> {
    pub axis: SectionAxis,
    pub at_m: f32,
    pub entity_ids: Option<&'a [String]>,
    pub include_colliders: bool,
    pub offset: usize,
    pub limit: usize,
}

/// Evaluate the map before selecting entities so legacy cutter effects are
/// included. Return open segments, which can span multiple entity owners.
pub fn section_map<'a>(
    project: &'a Project,
    root: Option<&Path>,
    request: SectionRequest<'_>,
) -> Result<SectionReport<'a>, String> {
    let SectionRequest {
        axis,
        at_m,
        entity_ids,
        include_colliders,
        offset,
        limit,
    } = request;
    if !at_m.is_finite() {
        return Err("at_m must be finite".into());
    }
    if !(1..=4096).contains(&limit) {
        return Err("limit must be between 1 and 4096".into());
    }
    let scope = if include_colliders {
        GeometryScope::All
    } else {
        GeometryScope::Visual
    };
    let geometry = Geometry::evaluate(project, root, scope, entity_ids)?;
    let mut sections = Vec::new();
    let mut total_segments = 0;
    for surface in &geometry.surfaces {
        let segments = page_segments(surface, axis, at_m, offset, limit, &mut total_segments);
        if !segments.is_empty() {
            sections.push(SectionEntity {
                entity_id: surface.id,
                source: surface.source,
                segments,
            });
        }
    }
    let end = offset.saturating_add(limit);
    Ok(SectionReport {
        sections,
        unavailable: geometry.unavailable,
        total_segments,
        next_offset: (end < total_segments).then_some(end),
    })
}

fn page_segments(
    surface: &Surface<'_>,
    axis: SectionAxis,
    at_m: f32,
    offset: usize,
    limit: usize,
    total: &mut usize,
) -> Vec<Segment> {
    let Some(bounds) = Bounds::from_points(surface.mesh.positions.iter().copied()) else {
        return vec![];
    };
    let k = axis.index();
    if at_m < bounds.min[k] || at_m > bounds.max[k] {
        return vec![];
    }
    let mut seen = HashSet::new();
    let mut segments = Vec::new();
    for triangle in surface.triangles() {
        let Some(segment) = axis.triangle_segment(triangle, at_m) else {
            continue;
        };
        let key = segment.map(|point| point.map(f64::to_bits));
        if seen.insert(key) {
            if *total >= offset && *total - offset < limit {
                segments.push(segment);
            }
            *total += 1;
        }
    }
    segments
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushOperation, ColliderShape, Entity, EntityKind};

    #[test]
    fn section_pages_map_and_collider_segments_with_stable_owners() -> Result<(), String> {
        let mut project = Project::new("Section");
        let wall = Entity::new(
            "wall",
            "Wall",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        let mut collider = Entity::new(
            "box",
            "Box",
            EntityKind::Collider {
                shape: ColliderShape::Box { size: [2.; 3] },
            },
        );
        collider.transform.translation[0] = 4.;
        project.entities.insert(wall.id.clone(), wall);
        project.entities.insert(collider.id.clone(), collider);
        let request = SectionRequest {
            axis: SectionAxis::Y,
            at_m: 0.,
            entity_ids: None,
            include_colliders: true,
            offset: 0,
            limit: 8,
        };
        let first = section_map(&project, None, request)?;
        assert_eq!(first.total_segments, 16);
        assert_eq!(first.next_offset, Some(8));
        assert_eq!(first.sections[0].entity_id, "box");
        assert_eq!(first.sections[0].source, SurfaceSource::BoxCollider);
        let second = section_map(
            &project,
            None,
            SectionRequest {
                offset: 8,
                ..request
            },
        )?;
        assert_eq!(second.next_offset, None);
        assert_eq!(second.sections[0].entity_id, "wall");
        assert_eq!(second.sections[0].source, SurfaceSource::MapGeometry);
        assert_eq!(second.sections[0].segments.len(), 8);
        let request = SectionRequest {
            include_colliders: false,
            ..request
        };
        assert_eq!(section_map(&project, None, request)?.total_segments, 8);
        assert_eq!(
            section_map(
                &project,
                None,
                SectionRequest {
                    at_m: 3.,
                    ..request
                }
            )?
            .total_segments,
            0
        );
        Ok(())
    }

    #[test]
    fn section_keeps_segments_from_open_meshes() -> Result<(), String> {
        let mut project = Project::new("Open mesh");
        let patch = Entity::new(
            "patch",
            "Patch",
            EntityKind::MeshPatch {
                vertices: vec![[-1., 0., 0.], [1., 0., 0.], [-1., 2., 0.]],
                indices: vec![0, 1, 2],
                uvs: vec![],
                material: None,
                uvs_in_meters: Default::default(),
                detail: Default::default(),
            },
        );
        project.entities.insert(patch.id.clone(), patch);
        let response = section_map(
            &project,
            None,
            SectionRequest {
                axis: SectionAxis::Y,
                at_m: 1.,
                entity_ids: Some(&["patch".into()]),
                include_colliders: true,
                offset: 0,
                limit: 32,
            },
        )?;
        assert_eq!(response.total_segments, 1);
        let [from, to] = response.sections[0].segments[0];
        assert!((from[0] + 1.).abs() < 1e-5);
        assert!(to[0].abs() < 1e-5);
        Ok(())
    }
}
