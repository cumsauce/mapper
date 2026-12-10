//! The Inspector's Cuts section: which solids a cut brush carves. Nothing
//! ticked means every solid it overlaps, as over MCP.
use super::*;
use mapper::BrushOperation;

/// For a cut: whether it carves every solid it overlaps (`any`), and each
/// solid it could carve, `{ id, name, on }`. Null for anything else.
pub fn model(project: &mapper::Project, cut: &MapEntity) -> serde_json::Value {
    let EntityKind::Brush {
        operation: BrushOperation::Subtract,
        targets,
        ..
    } = &cut.kind
    else {
        return serde_json::Value::Null;
    };
    let solids: Vec<_> = project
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
            serde_json::json!({
                "id": solid.id,
                "name": solid.name,
                "on": targets.contains(&solid.id),
            })
        })
        .collect();
    serde_json::json!({ "any": targets.is_empty(), "solids": solids })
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
