//! Where described UI is drawn and how it is redrawn. The window is built
//! once; every part of it that shows anything is a holder ([`Slot`]) for a
//! place: one plugins share, or one of the editor's own. Its children are
//! the place's trees, each under a root marked with its owner
//! ([`PluginRoot`]) and which of its trees it is ([`RootPlace`]).
//!
//! Any change a panel shows sets `View::redescribe`, and [`redescribe`] then
//! describes every shown place again. Trees that line up with the drawn
//! ones are swapped in place, and slopkit touches only what differs; a place
//! whose trees came or went is drawn again in its holder alone. A script
//! whose inputs did not change is not run again (`UiScript::place`), so
//! describing everything stays cheap, and nothing is ever rebuilt whole.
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
    /// The bar at the viewport's top right: snapping and shading.
    Viewbar,
    /// The row of tools at the viewport's top left: the editor's own, then
    /// each plugin's strips.
    Tools,
    /// The row under the tools: the active tool's options, the editor's and
    /// the plugins' (whatever a plugin's toolbar gives that is not a strip).
    Options,
    /// The people editing and their suggestions, under the Inspector.
    People,
    /// The sidebar's tab column, along its left edge.
    Tabs,
}

impl EditorPlace {
    /// Its field in the editor script's table and in `ctx`.
    pub fn name(self) -> &'static str {
        match self {
            EditorPlace::Scene => "scene",
            EditorPlace::Settings => "settings",
            EditorPlace::Header => "header",
            EditorPlace::Footer => "footer",
            EditorPlace::Viewbar => "viewbar",
            EditorPlace::Tools => "tools",
            EditorPlace::Options => "options",
            EditorPlace::People => "people",
            EditorPlace::Tabs => "tabs",
        }
    }
}

/// Where a tree is drawn: a place plugins share, or one of the editor's.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Spot {
    Shared(Place),
    Editor(EditorPlace),
}

/// Which of the trees its owner put in a place a drawn tree is.
#[derive(Component)]
pub struct RootPlace(pub(super) usize);

/// A node that holds a place's trees (and the rules between owners), and
/// nothing else.
#[derive(Component, Clone, Copy, Debug, PartialEq)]
pub struct Slot(pub Spot);

/// A holder shown only while its sidebar tab is open.
#[derive(Component, Clone, Copy)]
pub(super) struct TabBody(pub(super) SidebarTab);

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
        EditorPlace::Viewbar => super::tools_ui::viewbar(view),
        EditorPlace::Tools | EditorPlace::Options => super::tools_ui::tools(view, workspace),
        EditorPlace::People => super::people_ui::model(view, workspace, network),
        EditorPlace::Tabs => super::outline::tabs(view),
    }
}

/// What the editor's script puts in one of its own places, from that
/// place's data alone: the outline lists every object, and handing that to
/// the title bar too would make every redraw pay for it. A place with no
/// data (Settings while closed) is empty.
pub fn described_editor(at: EditorPlace, data: &serde_json::Value) -> Vec<Element> {
    let entry = editor();
    let Some(script) = &entry.ui else {
        return Vec::new();
    };
    if data.is_null() {
        return Vec::new();
    }
    let key = at.name();
    let ctx = serde_json::json!({ "plugin": entry.plugin, key: data });
    match script.place(Where::Editor(key), &ctx, &BTreeMap::new()) {
        Ok(made) => made,
        Err(error) => vec![Element::of(props::Note {
            text: format!("editor: {error}"),
        })],
    }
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

/// Whether a spot is a panel, where a rule sets owners apart.
fn ruled(spot: Spot) -> bool {
    matches!(
        spot,
        Spot::Shared(Place::World | Place::Inspector | Place::Assets)
    )
}

/// Draws trees `made` gave under `parent`.
fn spawn_made(parent: &mut ChildSpawnerCommands, spot: Spot, made: Vec<(String, Vec<Element>)>) {
    let mut drawn = false;
    for (plugin, trees) in made {
        if ruled(spot) && drawn && !trees.is_empty() {
            parent.spawn(ds::divider(false));
        }
        drawn |= !trees.is_empty();
        for (index, element) in trees.into_iter().enumerate() {
            parent.spawn((
                PluginRoot(plugin.clone()),
                RootPlace(index),
                ElementRoot(element),
            ));
        }
    }
}

/// Describe every shown place again. Trees that line up with the drawn ones
/// are swapped in place, so a drag goes on and only what changed is
/// touched; a place whose trees came or went is drawn again in its holder.
#[allow(clippy::type_complexity)]
pub fn redescribe(
    mut commands: Commands,
    mut view: ResMut<View>,
    session: Res<Session>,
    network: Option<Res<Network>>,
    mut slots: Query<(
        Entity,
        &Slot,
        Option<&Children>,
        Option<&TabBody>,
        &mut Node,
    )>,
    mut roots: Query<(&PluginRoot, &RootPlace, &mut ElementRoot)>,
    mut sidebars: Query<&mut ScrollPosition, With<super::outline::Sidebar>>,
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
    // The Inspector shows one object; several selected show their count.
    let selected = view
        .selected
        .as_ref()
        .and_then(|id| project.entities.get(id))
        .filter(|_| selection::chosen(&view).len() <= 1);
    // What shared places are described from, made once and only if one is shown.
    let mut facts = None;
    for (slot, Slot(spot), children, tab, mut node) in &mut slots {
        if let Some(TabBody(tab)) = tab {
            let shown = *tab == view.tab;
            let display = if shown { Display::Flex } else { Display::None };
            if node.display != display {
                node.display = display;
                // A tab opens at its top.
                if shown {
                    for mut scroll in &mut sidebars {
                        scroll.y = 0.;
                    }
                }
            }
            if !shown {
                continue;
            }
        }
        let made = match spot {
            Spot::Shared(place) => {
                let facts = facts.get_or_insert_with(|| {
                    let host = network.is_none_or(|n| n.0.is_host());
                    Facts::of(project, workspace.root().ok(), &view, host)
                });
                let mut all = made(&view, facts, *place, selected);
                // The World tab is the editor's; each plugin's world
                // sections are a tab of their own.
                match tab {
                    Some(TabBody(SidebarTab::World)) => all.retain(|(p, _)| p == "editor"),
                    Some(TabBody(SidebarTab::Plugin)) => {
                        all.retain(|(p, _)| view.plugin_tab.as_ref() == Some(p))
                    }
                    _ => {}
                }
                all
            }
            Spot::Editor(at) => {
                let data = editor_data(*at, &workspace, &view, network);
                let mut all = vec![("editor".to_owned(), described_editor(*at, &data))];
                // Plugins' toolbars join the rows: strips with the tools,
                // the rest (hints, options) under them.
                if matches!(at, EditorPlace::Tools | EditorPlace::Options) {
                    let facts = facts.get_or_insert_with(|| {
                        let host = network.is_none_or(|n| n.0.is_host());
                        Facts::of(project, workspace.root().ok(), &view, host)
                    });
                    let tools = *at == EditorPlace::Tools;
                    for (plugin, trees) in made(&view, facts, Place::Toolbar, None) {
                        let trees = trees
                            .into_iter()
                            .filter(|t| (t.kind == "strip") == tools)
                            .collect();
                        all.push((plugin, trees));
                    }
                }
                all
            }
        };
        // The drawn roots in order; the same owners, counts and rules swap
        // in place.
        let children: Vec<Entity> = children.into_iter().flatten().copied().collect();
        let drawn: Vec<Entity> = children
            .iter()
            .copied()
            .filter(|child| roots.contains(*child))
            .collect();
        let drawn_shape: Vec<(String, usize)> = drawn
            .iter()
            .filter_map(|e| roots.get(*e).ok())
            .map(|(PluginRoot(owner), RootPlace(index), _)| (owner.clone(), *index))
            .collect();
        let shape: Vec<(String, usize)> = made
            .iter()
            .flat_map(|(owner, trees)| (0..trees.len()).map(move |i| (owner.clone(), i)))
            .collect();
        let owners = made.iter().filter(|(_, trees)| !trees.is_empty()).count();
        let rules = if ruled(*spot) {
            owners.saturating_sub(1)
        } else {
            0
        };
        if drawn_shape == shape && children.len() == drawn.len() + rules {
            let trees = made.into_iter().flat_map(|(_, trees)| trees);
            for (entity, tree) in drawn.iter().zip(trees) {
                if let Ok((_, _, mut root)) = roots.get_mut(*entity)
                    && root.0 != tree
                {
                    root.0 = tree;
                }
            }
            continue;
        }
        let spot = *spot;
        commands
            .entity(slot)
            .despawn_children()
            .with_children(|parent| spawn_made(parent, spot, made));
    }
}
