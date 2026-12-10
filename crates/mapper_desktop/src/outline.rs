//! The sidebar: its tab column, the Scene outline, Assets and World tabs, and
//! what a row dropped on a group does.

use super::described::{EditorPlace, Slot, Spot, TabBody};
use super::*;
use mapper::plugin::Place;

/// The sidebar: holders for the tab column and each tab's body, filled and
/// redrawn by `described::redescribe`; a body shows while its tab is open.
pub(super) fn spawn_sidebar(parent: &mut ChildSpawnerCommands, theme: &Theme, view: &View) {
    parent
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(12),
                top: px(12),
                bottom: px(12),
                width: px(OUTLINE),
                border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
                flex_shrink: 0.,
                ..default()
            },
            BackgroundColor(ds::OVERLAY),
            ds::overlay_shadow(),
        ))
        .with_children(|panel| {
            // The tabs, a column along the panel's left edge.
            panel.spawn((
                Node {
                    padding: UiRect::all(px(6)),
                    border: UiRect::right(px(1)),
                    flex_shrink: 0.,
                    ..column()
                },
                BorderColor::all(ds::LINE),
                Slot(Spot::Editor(EditorPlace::Tabs)),
            ));
            panel
                .spawn((
                    Node {
                        flex_grow: 1.,
                        min_width: px(0),
                        padding: UiRect::all(px(10)),
                        row_gap: px(theme.gap),
                        overflow: Overflow::scroll_y(),
                        ..column()
                    },
                    Sidebar,
                    // The wheel scrolls it (slopkit's scroll areas).
                    ScrollPosition::default(),
                    ds::element::Scrolls,
                ))
                .with_children(|outline| {
                    for (tab, spot) in [
                        (SidebarTab::Scene, Spot::Editor(EditorPlace::Scene)),
                        (SidebarTab::Assets, Spot::Shared(Place::Assets)),
                        (SidebarTab::World, Spot::Shared(Place::World)),
                        (SidebarTab::Plugin, Spot::Shared(Place::World)),
                    ] {
                        outline.spawn((
                            Node {
                                row_gap: px(theme.gap),
                                display: if view.tab == tab {
                                    Display::Flex
                                } else {
                                    Display::None
                                },
                                ..column()
                            },
                            Slot(spot),
                            TabBody(tab),
                        ));
                    }
                });
        });
}

/// The tab column's data: `{ tab, plugins }`: the open tab's name (`scene`,
/// `assets`, `world`, or `plugin:<id>`), and a tab for each plugin with
/// world sections, `{ id, name, icon }`.
pub(super) fn tabs(view: &View) -> serde_json::Value {
    let tab = match (view.tab, &view.plugin_tab) {
        (SidebarTab::Scene, _) => "scene".to_owned(),
        (SidebarTab::Assets, _) => "assets".to_owned(),
        (SidebarTab::Plugin, Some(plugin)) => format!("plugin:{plugin}"),
        _ => "world".to_owned(),
    };
    let plugins: Vec<_> = view
        .plugin_tools
        .iter()
        .filter(|e| e.has_world())
        .map(|e| serde_json::json!({ "id": e.plugin, "name": e.name, "icon": e.tab_icon }))
        .collect();
    serde_json::json!({ "tab": tab, "plugins": plugins })
}

/// The sidebar's tab bodies, which scroll under the mouse wheel.
#[derive(Component)]
pub(super) struct Sidebar;

/// Edits that move a dragged row to `group`. Dragging a selected row takes the
/// whole selection, and cuts go with their brush.
pub(super) fn regroup(
    view: &View,
    project: &mapper::Project,
    dragged: &str,
    group: Option<&str>,
) -> Vec<Command> {
    let mut ids = selection::chosen(view);
    if !ids.iter().any(|id| id == dragged) {
        ids = vec![dragged.into()];
    }
    let cuts = selection::children(project, &ids);
    ids.iter()
        .filter_map(|id| project.entities.get(id).cloned())
        .chain(cuts)
        .filter(|entity| entity.group.as_deref() != group)
        .map(|mut entity| {
            entity.group = group.map(str::to_owned);
            Command::Put { entity }
        })
        .collect()
}

pub(super) fn project_assets(root: &Path, search: &str) -> Vec<PathBuf> {
    fn visit(root: &Path, dir: &Path, search: &str, out: &mut Vec<PathBuf>) {
        if out.len() >= 250 {
            return;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let path = entry.path();
            if kind.is_dir() {
                visit(root, &path, search, out);
            } else if kind.is_file()
                && path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
                    s.eq_ignore_ascii_case("glb") || s.eq_ignore_ascii_case("gltf")
                })
            {
                if let Ok(relative) = path.strip_prefix(root) {
                    if relative.to_string_lossy().to_lowercase().contains(search) {
                        out.push(relative.to_owned());
                    }
                }
            }
        }
    }
    let mut out = Vec::new();
    visit(root, root, &search.to_lowercase(), &mut out);
    out.sort();
    out
}
