//! The Inspector's panel: described by `ui/inspector.luau` (see
//! `editor_ui.rs`), scrolled by the wheel.

use super::*;

/// A new selection redraws the Inspector, and the described panels in place
/// (the outline's highlight).
pub(super) fn refresh_selection(
    mut commands: Commands,
    mut inspectors: Query<(Entity, &mut SelectionInspector)>,
    mut outlined: Local<Vec<String>>,
    mut view: ResMut<View>,
    session: Res<Session>,
    network: Option<Res<Network>>,
) {
    let chosen = selection::chosen(&view);
    if *outlined != chosen {
        *outlined = chosen;
        view.redescribe = true;
    }
    let Ok((container, mut inspector)) = inspectors.single_mut() else {
        return;
    };
    if inspector.rendered.as_ref() == Some(&view.selected) {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    inspector.rendered = Some(view.selected.clone());
    let project = &workspace.editor.project;
    let host = network.as_ref().is_none_or(|network| network.0.is_host());
    let facts = plugin_view::Facts::of(project, workspace.root().ok(), &view, host);
    // What the Inspector shows is described by `ui/inspector.luau`, then
    // each plugin's sections for the selection.
    let entity = view
        .selected
        .as_ref()
        .and_then(|id| project.entities.get(id))
        .filter(|_| selection::chosen(&view).len() <= 1);
    commands
        .entity(container)
        .despawn_children()
        .with_children(|content| {
            plugins::sections(
                content,
                &view,
                &facts,
                mapper::plugin::Place::Inspector,
                entity,
            );
        });
}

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
