//! The sidebar: its tab row, the Scene outline, Assets and World tabs, and
//! what a row dropped on a group does.

use super::*;
use slopkit::element::{ButtonVariant, Element, ElementRoot, props};

/// What the sidebar holds: it is made anew only when this changes. What
/// its panels show (objects, selection, folds, searches, settings) is
/// described again in place instead (`View::redescribe`), and a change in
/// which trees there are bumps `View::sidebar_epoch`.
#[derive(Clone, PartialEq)]
pub(super) struct SidebarKey {
    tab: SidebarTab,
    plugins: Vec<(String, usize)>,
    epoch: u64,
}

impl SidebarKey {
    pub(super) fn of(view: &View) -> Self {
        Self {
            tab: view.tab,
            plugins: view
                .plugin_tools
                .iter()
                .map(|e| (e.plugin.clone(), e.tools.len()))
                .collect(),
            epoch: view.sidebar_epoch,
        }
    }
}

/// The sidebar: the Scene, Assets and World tabs. The tab row and the Scene
/// outline (`ui/scene.luau`, see `scene_ui.rs`) are described UI.
pub(super) fn spawn_sidebar(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    project: &mapper::Project,
    root: Option<&Path>,
) {
    let facts = plugin_view::Facts::of(project, root, view, true);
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
                padding: UiRect::all(px(10)),
                row_gap: px(theme.gap),
                overflow: Overflow::scroll_y(),
                ..column()
            },
            BackgroundColor(ds::OVERLAY),
            ds::overlay_shadow(),
            Sidebar,
            ScrollPosition(Vec2::new(0., view.sidebar_scroll)),
        ))
        .with_children(|outline| {
            outline.spawn((
                plugin_view::PluginRoot("editor".into()),
                ElementRoot(tabs(view)),
            ));
            match view.tab {
                SidebarTab::Scene => described::spawn_editor(
                    outline,
                    described::EditorPlace::Scene,
                    &super::scene_ui::model(view, project),
                ),
                SidebarTab::Assets => {
                    plugins::sections(outline, view, &facts, mapper::plugin::Place::Assets, None)
                }
                SidebarTab::World => {
                    plugins::sections(outline, view, &facts, mapper::plugin::Place::World, None)
                }
            }
        });
}

/// The sidebar's tab row; a tab sends `editor:tab:<tab>`. It is drawn again
/// with the sidebar when the tab changes.
fn tabs(view: &View) -> Element {
    let tab = |label: &str, name: &str, which: SidebarTab| {
        Element::of(props::Button {
            label: label.into(),
            action: format!("editor:tab:{name}"),
            on: view.tab == which,
            variant: ButtonVariant::Tab,
            ..default()
        })
    };
    Element::of(props::Row {}).children([
        tab("Scene", "scene", SidebarTab::Scene),
        tab("Assets", "assets", SidebarTab::Assets),
        tab("World", "world", SidebarTab::World),
    ])
}

/// The sidebar panel, which scrolls under the mouse wheel.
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

pub(super) fn scroll_sidebar(
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<Sidebar>>,
    mut view: ResMut<View>,
) {
    let (Ok(window), Ok((mut position, node))) = (window.single(), panels.single_mut()) else {
        return;
    };
    if scroll.delta.y == 0. || !over_sidebar(window) {
        return;
    }
    let step = match scroll.unit {
        MouseScrollUnit::Line => 30.,
        MouseScrollUnit::Pixel => 1.,
    };
    let end = (node.content_size.y - node.size.y).max(0.) * node.inverse_scale_factor;
    view.sidebar_scroll = (position.y - scroll.delta.y * step).clamp(0., end);
    position.y = view.sidebar_scroll;
}

fn over_sidebar(window: &Window) -> bool {
    window
        .cursor_position()
        .is_some_and(|cursor| cursor.x < OUTLINE + 12. && cursor.y > HEADER)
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
