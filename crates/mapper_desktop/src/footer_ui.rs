//! The status bar's data: the camera-mode hint, the brush's dimensions and
//! the status line. `ui/footer.luau` draws them; the editor's `ctx.footer`
//! carries this value.
use super::*;
use serde_json::{Value, json};

/// `{ hint, brush, status }`: the strings the status bar shows. `brush` is
/// "" with no brush draft.
pub fn model(view: &View, workspace: &mapper::workspace::Workspace) -> Value {
    let project = &workspace.editor.project;
    let hint = match view.camera_mode {
        CameraMode::Perspective => "Right-drag to look · A/D and Q/E to pan · W/S or scroll to fly",
        CameraMode::Orthographic => {
            "Right-drag to look · A/D and Q/E to pan · W/S or scroll to zoom"
        }
    };
    let status = if view.status.is_empty() {
        workspace
            .latest_activity
            .as_ref()
            .filter(|item| view.show_presence && item.author != "You")
            .map(|item| format!("{} · {}", item.author, item.description))
            .unwrap_or_else(|| format!("{} objects", project.entities.len()))
    } else {
        view.status.clone()
    };
    json!({
        "hint": hint,
        "brush": brush::brush_text(view),
        "status": status,
    })
}
