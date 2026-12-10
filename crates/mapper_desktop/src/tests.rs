//! Tests of the editor window, by job, and the helpers they share.
use super::*;

mod brushing;
mod described_tabs;
mod navigation;
mod rendering;
mod scripted_ui;
mod selecting;

/// The Inspector's holder.
pub(super) fn inspector_slot() -> impl FnMut(&World) -> Result<Entity, String> {
    |world: &World| {
        world
            .iter_entities()
            .find(|e| {
                e.get::<described::Slot>()
                    == Some(&described::Slot(described::Spot::Shared(
                        mapper::plugin::Place::Inspector,
                    )))
            })
            .map(|e| e.id())
            .ok_or_else(|| "no Inspector holder".into())
    }
}

/// The editor's Scene outline roots (one, while the Scene tab shows).
pub(super) fn scene_roots() -> impl FnMut(&World) -> Result<Entity, String> {
    |world: &World| {
        let mut found = world
            .iter_entities()
            .filter(|e| {
                e.contains::<described::RootPlace>()
                    && e.get::<ChildOf>().is_some_and(|parent| {
                        world.get::<described::Slot>(parent.parent())
                            == Some(&described::Slot(described::Spot::Editor(
                                described::EditorPlace::Scene,
                            )))
                    })
            })
            .map(|e| e.id());
        match (found.next(), found.next()) {
            (Some(one), None) => Ok(one),
            _ => Err("not one Scene root".into()),
        }
    }
}

/// The outline item with `key` under a Scene root.
pub(super) fn scene_item(
    world: &World,
    root: Entity,
    key: &str,
) -> Option<slopkit::element::Element> {
    fn find(e: &slopkit::element::Element, key: &str) -> Option<slopkit::element::Element> {
        if e.key.as_deref() == Some(key) {
            return Some(e.clone());
        }
        e.children.iter().find_map(|c| find(c, key))
    }
    find(&world.get::<slopkit::element::ElementRoot>(root)?.0, key)
}
