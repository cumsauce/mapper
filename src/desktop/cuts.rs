//! The Inspector's Cuts section: which solids a cut brush carves. Nothing
//! ticked means every solid it overlaps, as over MCP.
use super::{dialog, *};
use mapper::BrushOperation;

/// Rows for each solid a cut could carve, ticked when the cut names it.
pub fn section(parent: &mut ChildSpawnerCommands, project: &mapper::Project, cut: &MapEntity) {
    let EntityKind::Brush {
        operation: BrushOperation::Subtract,
        targets,
        ..
    } = &cut.kind
    else {
        return;
    };
    text(parent, "CUTS", 11., ds::DIM);
    text(
        parent,
        if targets.is_empty() {
            "Every solid it overlaps."
        } else {
            "Only the ticked solids."
        },
        12.,
        ds::DIM,
    );
    let rows = project
        .entities
        .values()
        .filter(|e| {
            matches!(
                e.kind,
                EntityKind::Brush {
                    operation: BrushOperation::Add,
                    ..
                }
            )
        })
        .map(|solid| {
            let action = Action::CutTarget(solid.id.clone());
            dialog::Row {
                label: solid.name.clone(),
                meta: String::new(),
                selected: false,
                select: action.clone(),
                icon: None,
                check: Some((targets.contains(&solid.id), action)),
            }
        })
        .collect();
    dialog::list(parent, rows, "No solids to cut.", None, None);
}

/// Adds or drops `solid` from the selected cut's targets.
pub fn toggle(
    workspace: &mut mapper::workspace::Workspace,
    cut: &MapEntity,
    solid: &str,
) -> Result<(), String> {
    let mut entity = cut.clone();
    let EntityKind::Brush { targets, .. } = &mut entity.kind else {
        return Ok(());
    };
    match targets.iter().position(|id| id == solid) {
        Some(at) => {
            targets.remove(at);
        }
        None => targets.push(solid.into()),
    }
    let description = format!("Changed what {} cuts", entity.name);
    workspace.edit("You".into(), description, vec![Command::Put { entity }])
}
