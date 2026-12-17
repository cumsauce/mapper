//! Read-only scene readiness checks. Export validation prepares the real BSN
//! package in memory and never writes or removes files.
use super::{
    linked::{local_file, read_buffer_uri},
    surfaces::{Geometry, GeometryScope},
};
use crate::{
    ColliderShape, EntityKind, Project,
    geometry::{collider_geometry, validate_transform},
};
use serde::Serialize;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Readiness {
    Ready,
    Blocked,
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuditScope {
    Authoring,
    Viewport,
    Senses,
    BsnExport,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    Error,
    Warning,
}

#[derive(Debug, Serialize)]
pub struct Issue<'a> {
    pub severity: Severity,
    pub scopes: Vec<AuditScope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub entity_id: Option<&'a str>,
    pub code: &'static str,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct AuditReport<'a> {
    pub authoring: Readiness,
    pub viewport: Readiness,
    pub senses: Readiness,
    pub bsn_export: Readiness,
    /// None when the map has no project directory.
    pub checked_output: Option<PathBuf>,
    /// True when the output location was inferred in the project directory.
    pub output_assumption: bool,
    /// Static checks only. GPU and target-engine runtime are not started.
    pub issues: Vec<Issue<'a>>,
}

impl<'a> AuditReport<'a> {
    fn status_mut(&mut self, scope: AuditScope) -> &mut Readiness {
        match scope {
            AuditScope::Authoring => &mut self.authoring,
            AuditScope::Viewport => &mut self.viewport,
            AuditScope::Senses => &mut self.senses,
            AuditScope::BsnExport => &mut self.bsn_export,
        }
    }

    fn issue(
        &mut self,
        severity: Severity,
        scopes: &[AuditScope],
        entity_id: Option<&'a str>,
        code: &'static str,
        message: String,
    ) {
        for &scope in scopes {
            let status = self.status_mut(scope);
            *status = match (severity, *status) {
                (Severity::Error, _) => Readiness::Blocked,
                (Severity::Warning, Readiness::Ready) => Readiness::Unknown,
                (_, status) => status,
            };
        }
        self.issues.push(Issue {
            severity,
            scopes: scopes.to_vec(),
            entity_id,
            code,
            message,
        });
    }
}

const ALL: &[AuditScope] = &[
    AuditScope::Authoring,
    AuditScope::Viewport,
    AuditScope::Senses,
    AuditScope::BsnExport,
];

/// Audit the current project without altering its state or the filesystem.
///
/// An omitted output path checks a same-project BSN destination. Explicit
/// output paths use the real exporter's destination and asset checks. A map
/// without a project directory has unknown destination/asset readiness.
pub fn audit_map<'a>(
    project: &'a Project,
    root: Option<&Path>,
    output_path: Option<&Path>,
) -> AuditReport<'a> {
    let checked_output =
        root.map(|root| output_path.map_or_else(|| root.join("mapper-audit.bsn"), Path::to_owned));
    let mut report = AuditReport {
        authoring: Readiness::Ready,
        viewport: Readiness::Ready,
        senses: Readiness::Ready,
        bsn_export: Readiness::Ready,
        checked_output: checked_output.clone(),
        output_assumption: output_path.is_none(),
        issues: Vec::new(),
    };

    let project_error = project.validate().err();
    if let Some(error) = &project_error {
        report.issue(
            Severity::Error,
            ALL,
            None,
            "invalid_project",
            error.to_string(),
        );
    }

    let definitions_valid = project
        .definitions
        .as_ref()
        .is_none_or(|definitions| definitions.validate().is_ok());
    for (key, entity) in &project.entities {
        let id = Some(entity.id.as_str());
        if key.is_empty() || key != &entity.id {
            report.issue(
                Severity::Error,
                ALL,
                id,
                "invalid_entity_id",
                format!("entity key `{key}` does not match its nonempty ID"),
            );
        }
        if let Err(error) = crate::validate_entity(entity) {
            report.issue(
                Severity::Error,
                ALL,
                id,
                "invalid_entity",
                error.to_string(),
            );
        }
        if definitions_valid
            && let Some(definitions) = &project.definitions
            && let Err(error) = definitions.validate_components(&entity.components)
        {
            report.issue(Severity::Error, ALL, id, "invalid_components", error);
        }
        if entity.hidden {
            continue;
        }
        if let EntityKind::Brush { targets, .. } = &entity.kind {
            for target in targets {
                let additive = project.entities.get(target).is_some_and(|other| {
                    matches!(
                        other.kind,
                        EntityKind::Brush {
                            operation: crate::BrushOperation::Add,
                            ..
                        }
                    )
                });
                if !additive {
                    report.issue(
                        Severity::Warning,
                        &[AuditScope::Authoring],
                        id,
                        "cut_target_missing",
                        format!("cut target `{target}` is not an additive brush"),
                    );
                }
            }
        }
        if let Err(error) = validate_transform(&entity.transform) {
            report.issue(
                Severity::Error,
                &[AuditScope::Viewport, AuditScope::Senses],
                id,
                "invalid_transform",
                error.to_string(),
            );
        }
        if let EntityKind::Collider { shape } = &entity.kind
            && let Err(error) = collider_geometry(entity, shape)
        {
            report.issue(
                Severity::Error,
                &[AuditScope::Senses, AuditScope::BsnExport],
                id,
                if matches!(shape, ColliderShape::Mesh) {
                    "ownerless_mesh_collider"
                } else {
                    "invalid_collider"
                },
                error,
            );
        }
        if let EntityKind::LinkedProp { asset, .. } = &entity.kind {
            match root {
                None => report.issue(
                    Severity::Warning,
                    &[AuditScope::Viewport],
                    id,
                    "project_directory_missing",
                    format!(
                        "cannot check linked asset `{}` without a project directory",
                        asset.display()
                    ),
                ),
                Some(root) => {
                    if let Err(error) = check_viewport_asset(root, asset) {
                        report.issue(
                            Severity::Error,
                            &[AuditScope::Viewport],
                            id,
                            "linked_asset_unavailable",
                            error,
                        );
                    }
                }
            }
        }
    }

    if project_error.is_none() {
        match Geometry::evaluate(project, root, GeometryScope::All, None) {
            Ok(geometry) => {
                for unavailable in geometry.unavailable {
                    // Collider validation is already recorded with both
                    // senses and export scopes in the entity pass.
                    if matches!(
                        unavailable.reason,
                        "unsupported_collider" | "invalid_collider"
                    ) {
                        continue;
                    }
                    report.issue(
                        if root.is_none() && unavailable.reason == "linked_mesh_not_evaluated" {
                            Severity::Warning
                        } else {
                            Severity::Error
                        },
                        &[AuditScope::Senses],
                        Some(unavailable.entity_id),
                        unavailable.reason,
                        unavailable
                            .detail
                            .unwrap_or_else(|| unavailable.reason.into()),
                    );
                }
            }
            Err(error) => report.issue(
                Severity::Error,
                &[
                    AuditScope::Viewport,
                    AuditScope::Senses,
                    AuditScope::BsnExport,
                ],
                None,
                "geometry_invalid",
                error,
            ),
        }
    }

    if project_error.is_none()
        && let Ok(scene) = crate::geometry::evaluate(project)
    {
        coincident_issues(&mut report, project, &scene.meshes);
    }

    match (root, checked_output.as_deref()) {
        (Some(root), Some(output)) => {
            if let Err(error) = crate::export::validate_project_export(project, root, output) {
                report.issue(
                    Severity::Error,
                    &[AuditScope::BsnExport],
                    None,
                    "export_preflight_failed",
                    error,
                );
            }
        }
        _ => report.issue(
            Severity::Warning,
            &[AuditScope::BsnExport],
            None,
            "project_directory_missing",
            "Save the map to choose a project directory before checking BSN export".into(),
        ),
    }
    report
}

/// Verify referenced glTF and image paths with the same root-scoped resolver
/// as the headless linked geometry loader. Actual Bevy/GPU loading is outside
/// the static report.
fn check_viewport_asset(root: &Path, asset: &Path) -> Result<(), String> {
    let root = root
        .canonicalize()
        .map_err(|error| format!("project directory: {error}"))?;
    let resolved = local_file(&root, &root, asset)?;
    let gltf = gltf::Gltf::open(&resolved)
        .map_err(|error| format!("glTF `{}`: {error}", asset.display()))?;
    let parent = resolved
        .parent()
        .ok_or("linked asset has no parent directory")?;
    for buffer in gltf.buffers() {
        let len = match buffer.source() {
            gltf::buffer::Source::Bin => gltf
                .blob
                .as_ref()
                .ok_or("GLB buffer is missing its binary chunk")?
                .len(),
            gltf::buffer::Source::Uri(uri) => read_buffer_uri(&root, parent, uri)?.len(),
        };
        if len < buffer.length() {
            return Err(format!(
                "glTF buffer {} is shorter than declared",
                buffer.index()
            ));
        }
    }
    for image in gltf.images() {
        if let gltf::image::Source::Uri { uri, .. } = image.source() {
            read_buffer_uri(&root, parent, uri)?;
        }
    }
    Ok(())
}

/// How many coincident pairs audit names one by one.
const COINCIDENT_LISTED: usize = 20;

/// Faces that coincide and z-fight, worst first.
fn coincident_issues<'a>(
    report: &mut AuditReport<'a>,
    project: &'a crate::Project,
    meshes: &[crate::geometry::EvaluatedMesh],
) {
    let found = super::coincident::coincident(meshes);
    let owner = |id: &str| {
        project
            .entities
            .get_key_value(id)
            .or_else(|| project.entities.get_key_value(crate::instance::owner(id)))
            .map(|(k, _)| k.as_str())
    };
    let named = |id: &str, material: &Option<String>| match material {
        Some(m) => format!("`{id}` ({m})"),
        None => format!("`{id}`"),
    };
    for c in found.iter().take(COINCIDENT_LISTED) {
        let a = named(&c.entity_a, &c.material_a);
        let b = named(&c.entity_b, &c.material_b);
        let with = if c.entity_a == c.entity_b && c.material_a == c.material_b {
            format!("{a} overlaps itself")
        } else {
            format!("{a} and {b} share")
        };
        report.issue(
            Severity::Warning,
            &[AuditScope::Viewport, AuditScope::BsnExport],
            owner(&c.entity_a),
            "coincident_faces",
            format!(
                "{with} {:.2} m² of faces within {} mm of one plane ({} triangle pairs, near [{:.2}, {:.2}, {:.2}], facing [{:.2}, {:.2}, {:.2}]): they z-fight; move one off the other or leave the hidden one out",
                c.area_m2,
                super::coincident::GAP_M * 1000.,
                c.triangles,
                c.at[0],
                c.at[1],
                c.at[2],
                c.facing[0],
                c.facing[1],
                c.facing[2],
            ),
        );
    }
    if found.len() > COINCIDENT_LISTED {
        report.issue(
            Severity::Warning,
            &[AuditScope::Viewport, AuditScope::BsnExport],
            None,
            "coincident_faces",
            format!(
                "{} more pairs of coincident faces ({:.1} m² in all)",
                found.len() - COINCIDENT_LISTED,
                found[COINCIDENT_LISTED..]
                    .iter()
                    .map(|c| c.area_m2)
                    .sum::<f64>()
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ColliderShape, Entity, EntityKind};
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct Fixture(PathBuf);
    impl Fixture {
        fn new() -> Result<Self, String> {
            let path = std::env::temp_dir().join(format!(
                "mapper-audit-{}-{}",
                std::process::id(),
                NEXT.fetch_add(1, Ordering::Relaxed)
            ));
            std::fs::create_dir(&path).map_err(|error| error.to_string())?;
            Ok(Self(path))
        }
    }
    impl Drop for Fixture {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn ready_map_preflight_is_read_only() -> Result<(), String> {
        let dir = Fixture::new()?;
        let project = Project::new("Readiness");
        let report = audit_map(&project, Some(&dir.0), None);
        assert_eq!(report.authoring, Readiness::Ready);
        assert_eq!(report.viewport, Readiness::Ready);
        assert_eq!(report.senses, Readiness::Ready);
        assert_eq!(report.bsn_export, Readiness::Ready);
        assert!(report.output_assumption);
        assert_eq!(
            std::fs::read_dir(&dir.0)
                .map_err(|error| error.to_string())?
                .count(),
            0
        );

        let wrong_extension = dir.0.join("map.json");
        let report = audit_map(&project, Some(&dir.0), Some(&wrong_extension));
        assert_eq!(report.bsn_export, Readiness::Blocked);
        assert_eq!(report.viewport, Readiness::Ready);
        assert!(!report.output_assumption);
        assert!(!wrong_extension.exists());
        Ok(())
    }

    #[test]
    fn ownerless_mesh_blocks_senses_and_export_with_entity_id() -> Result<(), String> {
        let dir = Fixture::new()?;
        let mut project = Project::new("Colliders");
        let collider = Entity::new(
            "bad",
            "Bad",
            EntityKind::Collider {
                shape: ColliderShape::Mesh,
            },
        );
        project.entities.insert(collider.id.clone(), collider);
        let report = audit_map(&project, Some(&dir.0), None);
        assert_eq!(report.authoring, Readiness::Ready);
        assert_eq!(report.viewport, Readiness::Ready);
        assert_eq!(report.senses, Readiness::Blocked);
        assert_eq!(report.bsn_export, Readiness::Blocked);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.code == "ownerless_mesh_collider"
                    && issue.entity_id == Some("bad"))
        );
        Ok(())
    }

    #[test]
    fn linked_asset_absence_and_unknown_root_are_distinct() -> Result<(), String> {
        let dir = Fixture::new()?;
        let mut project = Project::new("Linked asset");
        let asset = Entity::new(
            "prop",
            "Prop",
            EntityKind::LinkedProp {
                asset: "missing.glb".into(),
                source: None,
                body: Default::default(),
            },
        );
        project.entities.insert(asset.id.clone(), asset);
        let report = audit_map(&project, Some(&dir.0), None);
        assert_eq!(report.viewport, Readiness::Blocked);
        assert_eq!(report.senses, Readiness::Blocked);
        assert_eq!(report.bsn_export, Readiness::Blocked);
        assert!(report.issues.iter().any(
            |issue| issue.code == "linked_asset_unavailable" && issue.entity_id == Some("prop")
        ));
        let report = audit_map(&project, None, None);
        assert_eq!(report.viewport, Readiness::Unknown);
        assert_eq!(report.senses, Readiness::Unknown);
        assert_eq!(report.bsn_export, Readiness::Unknown);
        Ok(())
    }

    #[test]
    fn terrain_can_render_while_bsn_height_encoding_is_blocked() -> Result<(), String> {
        let dir = Fixture::new()?;
        let mut project = Project::new("Terrain");
        let mut terrain = Entity::new(
            "terrain",
            "Terrain",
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
        );
        terrain.transform.rotation[1] = 0.2;
        project.entities.insert(terrain.id.clone(), terrain);
        let report = audit_map(&project, Some(&dir.0), None);
        assert_eq!(report.viewport, Readiness::Ready);
        assert_eq!(report.senses, Readiness::Ready);
        assert_eq!(report.bsn_export, Readiness::Blocked);
        assert!(
            report
                .issues
                .iter()
                .any(|issue| issue.message.contains("terrain heights"))
        );
        Ok(())
    }
}
