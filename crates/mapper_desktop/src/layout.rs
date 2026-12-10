//! The window layout. It is built once: every part that shows anything is a
//! holder for a described place (`described::Slot`), drawn and redrawn in
//! place by `described::redescribe`, so nothing is ever torn down whole.

use super::described::{EditorPlace, Slot, Spot};
use super::*;
use mapper::plugin::Place;

/// Builds the window the first time; after that a change (an edit, a
/// setting, `View::ui_generation` cleared) redraws its places in place.
pub(super) fn rebuild_ui(
    mut commands: Commands,
    existing: Query<(), With<EditorUi>>,
    session: Res<Session>,
    theme: Res<Theme>,
    icon: Option<Res<MapperIcon>>,
    mut view: ResMut<View>,
) {
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    if view.ui_generation == Some(workspace.generation) {
        return;
    }
    view.ui_generation = Some(workspace.generation);
    view.plugin_tools = plugins::enabled(&workspace);
    // A picked tool whose plugin is gone (disabled, or another project) is
    // put down.
    if let Some((plugin, _)) = &view.plugin_active
        && !view.plugin_tools.iter().any(|e| &e.plugin == plugin)
    {
        view.plugin_active = None;
        view.tool = ObjectTool::Transform;
    }
    view.redescribe = true;
    if !existing.is_empty() {
        return;
    }
    commands
        .spawn((
            EditorUi,
            TabGroup::new(0),
            Node {
                position_type: PositionType::Absolute,
                width: percent(100),
                height: percent(100),
                ..column()
            },
        ))
        .with_children(|root| {
            header(root, &theme, icon.as_deref());
            workbench(root, &theme, &view);
            root.spawn((
                Node {
                    height: px(28),
                    padding: UiRect::horizontal(px(12)),
                    align_items: AlignItems::Center,
                    column_gap: px(16),
                    ..default()
                },
                BackgroundColor(theme.panel),
                Slot(Spot::Editor(EditorPlace::Footer)),
            ));
            // The Settings dialog covers the window itself while it is open.
            root.spawn((
                Node {
                    position_type: PositionType::Absolute,
                    ..default()
                },
                Pickable::IGNORE,
                Slot(Spot::Editor(EditorPlace::Settings)),
            ));
        });
}

/// The title bar: the app icon, then the editor script's bar
/// (`ui/header.luau`: menus, project title, people). The window drags by
/// the bar's empty space.
fn header(root: &mut ChildSpawnerCommands, theme: &Theme, icon: Option<&MapperIcon>) {
    root.spawn((
        Node {
            min_height: px(HEADER),
            padding: UiRect {
                left: px(if cfg!(target_os = "macos") { 82. } else { 14. }),
                right: px(14),
                top: px(8),
                bottom: px(8),
            },
            align_items: AlignItems::Center,
            column_gap: px(theme.gap),
            ..default()
        },
        BackgroundColor(ds::BG),
    ))
    .with_children(|top| {
        // Behind everything else: a press that reaches it drags the window.
        top.spawn((
            Node {
                position_type: PositionType::Absolute,
                left: px(0),
                right: px(0),
                top: px(0),
                bottom: px(0),
                ..default()
            },
            BackgroundColor(Color::NONE),
            Pickable::default(),
            Hovered::default(),
            TitlebarDragRegion,
        ));
        if let Some(icon) = icon {
            top.spawn((
                Node {
                    width: px(32.),
                    height: px(32.),
                    flex_shrink: 0.,
                    ..default()
                },
                ImageNode::new(icon.0.clone()),
                Pickable::IGNORE,
            ));
        }
        // The script's two rows, apart; the space between lets presses
        // through to the drag region.
        top.spawn((
            Node {
                flex_grow: 1.,
                align_items: AlignItems::Center,
                justify_content: JustifyContent::SpaceBetween,
                column_gap: px(theme.gap),
                ..default()
            },
            Pickable::IGNORE,
            Slot(Spot::Editor(EditorPlace::Header)),
        ));
    });
}

/// The sidebar, the bar and tool strips over the viewport, and the
/// Inspector.
fn workbench(root: &mut ChildSpawnerCommands, theme: &Theme, view: &View) {
    root.spawn(Node {
        flex_grow: 1.,
        min_height: px(0),
        ..default()
    })
    .with_children(|workbench| {
        spawn_sidebar(workbench, theme, view);
        workbench
            .spawn((
                Node {
                    flex_grow: 1.,
                    padding: UiRect {
                        left: px(OUTLINE + 24.),
                        right: px(INSPECTOR + 24.),
                        top: px(12),
                        ..default()
                    },
                    row_gap: px(theme.gap),
                    flex_direction: FlexDirection::Column,
                    align_items: AlignItems::Start,
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|viewport| {
                viewport.spawn((
                    // At the top right, clear of the tool column.
                    ds::viewport_group(Node {
                        align_self: AlignSelf::End,
                        padding: UiRect::all(px(3)),
                        ..default()
                    }),
                    Slot(Spot::Editor(EditorPlace::Viewbar)),
                ));
                viewport
                    .spawn((
                        Node {
                            position_type: PositionType::Absolute,
                            left: px(OUTLINE + 24.),
                            top: px(12),
                            row_gap: px(ds::GAP),
                            align_items: AlignItems::Start,
                            ..column()
                        },
                        Pickable::IGNORE,
                    ))
                    .with_children(|stack| {
                        // The tools in a row (the editor's, then each
                        // plugin's strips), and their options in a row under.
                        for spot in [
                            Spot::Editor(EditorPlace::Tools),
                            Spot::Editor(EditorPlace::Options),
                        ] {
                            stack.spawn((
                                Node {
                                    column_gap: px(ds::GAP),
                                    align_items: AlignItems::Start,
                                    ..default()
                                },
                                Pickable::IGNORE,
                                Slot(spot),
                            ));
                        }
                    });
            });
        workbench
            .spawn((Node {
                position_type: PositionType::Absolute,
                right: px(12),
                top: px(12),
                bottom: px(12),
                width: px(INSPECTOR),
                flex_shrink: 0.,
                row_gap: px(12),
                ..column()
            },))
            .with_children(|panels| {
                panels
                    .spawn((
                        Node {
                            flex_shrink: 1.,
                            min_height: px(0),
                            max_height: percent(100),
                            padding: UiRect::all(px(12)),
                            row_gap: px(theme.gap),
                            overflow: Overflow::scroll_y(),
                            border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
                            ..column()
                        },
                        BackgroundColor(ds::OVERLAY),
                        ds::overlay_shadow(),
                        // The wheel scrolls it (slopkit's scroll areas).
                        ScrollPosition::default(),
                        ds::element::Scrolls,
                    ))
                    .with_children(|inspector| {
                        text(inspector, "INSPECTOR", 11., ds::DIM);
                        for (spot, gap) in [
                            (Spot::Shared(Place::Inspector), ds::GAP),
                            (Spot::Editor(EditorPlace::People), theme.gap),
                        ] {
                            inspector.spawn((
                                Node {
                                    row_gap: px(gap),
                                    ..column()
                                },
                                Slot(spot),
                            ));
                        }
                    });
            });
    });
}

pub(super) fn project_title(workspace: &mapper::workspace::Workspace) -> String {
    format!(
        "{}{}",
        workspace.editor.project.name,
        if workspace.dirty() { "  •" } else { "" }
    )
}
