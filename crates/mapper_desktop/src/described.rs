//! Where described UI is drawn and how it is redrawn. Each tree sits under
//! its own root, marked with its owner ([`PluginRoot`]) and its spot
//! ([`RootPlace`]): a place plugins share, or one of the editor's own. Any
//! change a panel shows sets `View::redescribe`, and [`redescribe`] then
//! describes every drawn tree again in place. A script whose inputs did not
//! change is not run again (`UiScript::place`), and slopkit touches only
//! what differs, so describing everything stays cheap.
use super::plugin_ui::Where;
use super::plugin_view::{Facts, PluginRoot, described, editor, entries};
use super::*;
use mapper::plugin::Place;
use slopkit::element::{Element, ElementRoot, props};
use std::collections::BTreeMap;

/// A part of the window only the editor's own script describes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum EditorPlace {
    Scene,
    Settings,
    Header,
    Footer,
}

/// Where a tree is drawn: a place plugins share, or one of the editor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spot {
    Shared(Place),
    Editor(EditorPlace),
}

/// Where a drawn tree came from: its spot, and which of the trees its
/// owner put there.
#[derive(Component)]
pub struct RootPlace(pub(super) Spot, pub(super) usize);

/// The data one of the editor's places is described from: its `ctx` field.
pub fn editor_data(
    at: EditorPlace,
    workspace: &mapper::workspace::Workspace,
    view: &View,
    network: Option<&Network>,
) -> serde_json::Value {
    match at {
        EditorPlace::Scene => super::scene_ui::model(view, &workspace.editor.project),
        EditorPlace::Settings => view
            .settings
            .as_ref()
            .map(super::settings::model)
            .unwrap_or_default(),
        EditorPlace::Header => super::header_ui::model(view, workspace, network),
        EditorPlace::Footer => super::footer_ui::model(view, workspace),
    }
}

/// What the editor's script puts in one of its own places, from that
/// place's data alone: the outline lists every object, and handing that to
/// the title bar too would make every redraw pay for it.
pub fn described_editor(at: EditorPlace, data: &serde_json::Value) -> Vec<Element> {
    let entry = editor();
    let Some(script) = &entry.ui else {
        return Vec::new();
    };
    let (at, key) = match at {
        EditorPlace::Scene => (Where::Scene, "scene"),
        EditorPlace::Settings => (Where::Settings, "settings"),
        EditorPlace::Header => (Where::Header, "header"),
        EditorPlace::Footer => (Where::Footer, "footer"),
    };
    let ctx = serde_json::json!({ "plugin": entry.plugin, key: data });
    match script.place(at, &ctx, &BTreeMap::new()) {
        Ok(made) => made,
        Err(error) => vec![Element::of(props::Note {
            text: format!("editor: {error}"),
        })],
    }
}

/// Draw one of the editor's own places from its data ([`editor_data`]),
/// each tree under its own root.
pub fn spawn_editor(parent: &mut ChildSpawnerCommands, at: EditorPlace, data: &serde_json::Value) {
    for (index, element) in described_editor(at, data).into_iter().enumerate() {
        parent.spawn((
            PluginRoot("editor".into()),
            RootPlace(Spot::Editor(at), index),
            ElementRoot(element),
        ));
    }
}

/// Draw what the editor and every plugin put in a place, each tree under its
/// own root.
pub fn spawn(
    parent: &mut ChildSpawnerCommands,
    view: &View,
    facts: &Facts,
    place: Place,
    entity: Option<&MapEntity>,
) {
    spawn_made(parent, place, made(view, facts, place, entity));
}

/// Each plugin's trees for `place`, in drawing order.
pub fn made(
    view: &View,
    facts: &Facts,
    place: Place,
    entity: Option<&MapEntity>,
) -> Vec<(String, Vec<Element>)> {
    entries(view)
        .map(|entry| {
            let trees = described(view, entry, place, entity, facts);
            (entry.plugin.clone(), trees)
        })
        .collect()
}

/// Draws trees `made` gave, a rule between owners in a panel.
pub fn spawn_made(
    parent: &mut ChildSpawnerCommands,
    place: Place,
    made: Vec<(String, Vec<Element>)>,
) {
    let mut drawn = false;
    for (plugin, trees) in made {
        // In a panel, a rule sets each owner's sections apart.
        if drawn
            && !trees.is_empty()
            && matches!(place, Place::World | Place::Inspector | Place::Assets)
        {
            parent.spawn(ds::divider(false));
        }
        drawn |= !trees.is_empty();
        for (index, element) in trees.into_iter().enumerate() {
            parent.spawn((
                PluginRoot(plugin.clone()),
                RootPlace(Spot::Shared(place), index),
                ElementRoot(element),
            ));
        }
    }
}

/// Describe every drawn tree again where it is, so a drag goes on and only
/// what changed is touched. When trees came or went, the window is rebuilt,
/// the sidebar with it.
pub fn redescribe(
    mut view: ResMut<View>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut roots: Query<(&PluginRoot, &RootPlace, &mut ElementRoot)>,
) {
    if !view.redescribe {
        return;
    }
    view.redescribe = false;
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let project = &workspace.editor.project;
    let network = network.as_deref();
    let selected = view
        .selected
        .as_ref()
        .and_then(|id| project.entities.get(id));
    // What shared places are described from, made once and only if one is drawn.
    let mut facts = None;
    let mut made: BTreeMap<(String, Spot), Vec<Element>> = BTreeMap::new();
    for (PluginRoot(owner), RootPlace(spot, _), _) in &roots {
        if made.contains_key(&(owner.clone(), *spot)) {
            continue;
        }
        let Some(entry) = entries(&view).find(|e| &e.plugin == owner) else {
            continue;
        };
        let trees = match spot {
            Spot::Shared(place) => {
                let facts = facts.get_or_insert_with(|| {
                    let host = network.is_none_or(|n| n.0.is_host());
                    Facts::of(project, workspace.root().ok(), &view, host)
                });
                described(&view, entry, *place, selected, facts)
            }
            Spot::Editor(at) => {
                described_editor(*at, &editor_data(*at, &workspace, &view, network))
            }
        };
        made.insert((owner.clone(), *spot), trees);
    }
    let mut changed_shape = made.iter().any(|((owner, spot), trees)| {
        let drawn = roots
            .iter()
            .filter(|(o, p, _)| &o.0 == owner && p.0 == *spot)
            .count();
        drawn != trees.len()
    });
    for (PluginRoot(owner), RootPlace(spot, index), mut root) in &mut roots {
        match made
            .get(&(owner.clone(), *spot))
            .and_then(|t| t.get(*index))
        {
            Some(tree) if root.0 != *tree => root.0 = tree.clone(),
            Some(_) => {}
            None => changed_shape = true,
        }
    }
    if changed_shape {
        view.sidebar_epoch += 1;
        view.ui_generation = None;
    }
}
