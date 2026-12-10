//! The Inspector's panel: described by `ui/inspector.luau` (see
//! `editor_ui.rs`) and redrawn with every other place
//! (`described::redescribe`), scrolled by the wheel.

use super::*;

/// The mouse wheel over the Inspector scrolls it, as `scroll_sidebar` does
/// the outline.
pub(super) fn scroll_inspector(
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<InspectorPanel>>,
    mut view: ResMut<View>,
) {
    let (Ok(window), Ok((mut position, node))) = (window.single(), panels.single_mut()) else {
        return;
    };
    let over = window
        .cursor_position()
        .is_some_and(|cursor| cursor.x > window.width() - INSPECTOR - 12. && cursor.y > HEADER);
    if scroll.delta.y == 0. || !over {
        return;
    }
    let step = match scroll.unit {
        MouseScrollUnit::Line => 30.,
        MouseScrollUnit::Pixel => 1.,
    };
    let end = (node.content_size.y - node.size.y).max(0.) * node.inverse_scale_factor;
    view.inspector_scroll = (position.y - scroll.delta.y * step).clamp(0., end);
    position.y = view.inspector_scroll;
}
