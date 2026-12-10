//! The Inspector's panel: described by `ui/inspector.luau` (see
//! `editor_ui.rs`), scrolled by the wheel.

use super::plugin_view::PluginRoot;
use super::*;
use slopkit::element::{Element, ElementRoot};

/// A new primary selection describes the Inspector again. When its trees
/// line up with the drawn ones (another object with the same sections),
/// they are swapped in place and slopkit touches only what differs;
/// otherwise the panel is drawn anew. (Every selection change goes through
/// `selection::set`, which redraws the other described panels.)
pub(super) fn refresh_selection(
    mut commands: Commands,
    mut inspectors: Query<(Entity, &mut SelectionInspector, Option<&Children>)>,
    mut roots: Query<(&PluginRoot, &described::RootPlace, &mut ElementRoot)>,
    view: Res<View>,
    session: Res<Session>,
    network: Option<Res<Network>>,
) {
    let Ok((container, mut inspector, children)) = inspectors.single_mut() else {
        return;
    };
    if inspector.rendered.as_ref() == Some(&view.selected) {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let fresh = inspector.rendered.is_none();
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
    let place = mapper::plugin::Place::Inspector;
    let made = described::made(&view, &facts, place, entity);
    // The drawn roots, in order; the same owners and counts swap in place.
    let drawn: Vec<Entity> = children
        .into_iter()
        .flatten()
        .copied()
        .filter(|child| roots.contains(*child))
        .collect();
    let shape = |trees: &[(String, Vec<Element>)]| -> Vec<(String, usize)> {
        trees
            .iter()
            .flat_map(|(owner, t)| (0..t.len()).map(move |i| (owner.clone(), i)))
            .collect()
    };
    let drawn_shape: Vec<(String, usize)> = drawn
        .iter()
        .filter_map(|e| roots.get(*e).ok())
        .map(|(PluginRoot(owner), described::RootPlace(_, index), _)| (owner.clone(), *index))
        .collect();
    if !fresh && drawn_shape == shape(&made) {
        let trees = made.into_iter().flat_map(|(_, t)| t);
        for (entity, tree) in drawn.iter().zip(trees) {
            if let Ok((_, _, mut root)) = roots.get_mut(*entity)
                && root.0 != tree
            {
                root.0 = tree;
            }
        }
        return;
    }
    commands
        .entity(container)
        .despawn_children()
        .with_children(|content| described::spawn_made(content, place, made));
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
