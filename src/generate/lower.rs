//! Lowering: the map with every generated kind and prefab instance turned
//! into the plain entities everything else reads.
use crate::{
    EntityKind, Project,
    instance::{MOST, Placement, place},
};
use std::borrow::Cow;

/// Whether an entity of this kind is lowered away: an instance, or a kind
/// some generator builds.
pub(crate) fn generated(kind: &EntityKind) -> bool {
    match kind {
        EntityKind::Custom { kind, .. } => super::handles(kind),
        EntityKind::Instance { .. } => true,
        _ => false,
    }
}

/// Named results the generators publish, such as `lanes` and `signals`.
pub fn lower_data(project: &Project) -> std::collections::BTreeMap<String, serde_json::Value> {
    super::generate(project).data
}

/// The map with every generated entity and instance turned into plain
/// entities, whose IDs start with `owner#`. Also what could not be built.
pub fn lower(project: &Project) -> (Cow<'_, Project>, Vec<String>) {
    if !project.entities.values().any(|e| generated(&e.kind)) {
        return (Cow::Borrowed(project), Vec::new());
    }
    let made = super::generate(project);
    let mut out = made.entities;
    let mut placements = made.placements;
    let mut warnings = made.warnings;
    if !made.stand_ins.is_empty() {
        let kinds: Vec<String> = made.stand_ins.into_iter().collect();
        warnings.push(format!(
            "placeholder models in use for: {}",
            kinds.join(", ")
        ));
    }
    for entity in project.entities.values() {
        if let EntityKind::Instance { prefab, pivot } = &entity.kind {
            placements.push(Placement {
                id: format!("{}#", entity.id),
                prefab: prefab.clone(),
                piece: false,
                pivot: *pivot,
                transform: entity.transform.clone(),
                hidden: entity.hidden,
                group: entity.group.clone(),
            });
        }
    }
    for placement in placements {
        place(project, &made.pieces, placement, 0, &mut out, &mut warnings);
    }
    if out.len() >= MOST {
        warnings.push(format!("stopped at {MOST} generated entities"));
    }
    let mut lowered = project.clone();
    lowered.entities.retain(|_, e| !generated(&e.kind));
    for entity in out {
        lowered.entities.insert(entity.id.clone(), entity);
    }
    warnings.sort();
    warnings.dedup();
    (Cow::Owned(lowered), warnings)
}
