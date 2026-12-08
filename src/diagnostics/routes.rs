//! Mapper route checks over the project's evaluated collision geometry.
use super::surfaces::{Geometry, GeometryScope, Unavailable};
use crate::{EntityKind, Project};
use scene_queries::walk::{Part, WalkSpec, analyze_route};
use serde::Serialize;

#[derive(Debug, Serialize)]
pub struct RouteCheck<'a> {
    pub reachable: Option<bool>,
    pub computed_reachable: bool,
    pub message: String,
    pub cell_m: f32,
    pub unavailable: Vec<Unavailable<'a>>,
}

pub fn check_route(project: &Project, route: WalkSpec) -> Result<RouteCheck<'_>, String> {
    let geometry = Geometry::evaluate(project, None, GeometryScope::Collision, None)?;
    let parts: Vec<_> = geometry
        .surfaces
        .iter()
        .map(|surface| Part {
            name: surface.id.to_owned(),
            triangles: surface.triangles().collect(),
        })
        .collect();
    let report = analyze_route(&parts, &route, false)?;
    Ok(RouteCheck {
        reachable: geometry.unavailable.is_empty().then_some(report.reachable),
        computed_reachable: report.reachable,
        message: report.message,
        cell_m: report.cell_m,
        unavailable: geometry.unavailable,
    })
}

pub fn marker_position(project: &Project, id: &str) -> Result<[f32; 3], String> {
    project
        .entities
        .get(id)
        .filter(|e| !e.hidden && matches!(e.kind, EntityKind::Marker { .. }))
        .map(|e| e.transform.translation)
        .ok_or_else(|| format!("no visible marker with ID `{id}`"))
}
