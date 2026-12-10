//! The window layout, rebuilt when the map or the view changes, and the selection-driven Inspector.

use super::*;

pub(super) fn rebuild_ui(
    mut commands: Commands,
    existing: Query<Entity, With<EditorUi>>,
    sidebars: Query<Entity, With<Sidebar>>,
    mut sidebar_key: Local<Option<SidebarKey>>,
    mut frame_key: Local<Option<FrameKey>>,
    session: Res<Session>,
    theme: Res<Theme>,
    icon: Option<Res<MapperIcon>>,
    network: Option<Res<Network>>,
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
    // A mode whose plugin is gone (disabled, or another project) ends.
    if view.plugin_mode.is_some() && plugins::mode_name(&view).is_none() {
        view.plugin_mode = None;
        view.plugin_active = None;
        view.tool = ObjectTool::Transform;
    }
    let proposals = workspace.proposals();
    // Nothing the Rust-built parts show changed: keep the window, and let
    // its described trees (header, footer, panels, dialog) redraw in place.
    let frame = FrameKey::of(&view, &workspace, &proposals, network.as_deref());
    if !existing.is_empty() && frame_key.as_ref() == Some(&frame) {
        view.redescribe = true;
        return;
    }
    *frame_key = Some(frame);
    // Keep the sidebar when nothing it shows changed; it is the costly part.
    let key = SidebarKey::of(&view);
    let kept_sidebar = sidebars
        .single()
        .ok()
        .filter(|_| sidebar_key.as_ref() == Some(&key));
    *sidebar_key = Some(key);
    if let Some(sidebar) = kept_sidebar {
        commands.entity(sidebar).remove::<ChildOf>();
        // What it shows may have changed (an edit, files on disk): its
        // trees are described again where they are.
        view.redescribe = true;
    }
    for entity in &existing {
        commands.entity(entity).despawn();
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
            header(
                root,
                &theme,
                &view,
                &workspace,
                network.as_deref(),
                icon.as_deref(),
            );
            workbench(
                root,
                &theme,
                &view,
                &workspace,
                &proposals,
                network.as_deref(),
                kept_sidebar,
            );
            footer(root, &theme, &view, &workspace);
            if view.settings.is_some() {
                let at = described::EditorPlace::Settings;
                let data = described::editor_data(at, &workspace, &view, network.as_deref());
                described::spawn_editor(root, at, &data);
            }
        });
}

/// What the window's Rust-built parts read: the tool strip and its menus,
/// the Inspector's people and suggestions, whether Settings is open, and the
/// sidebar. While it stays the same a rebuild redraws in place instead.
#[derive(PartialEq)]
pub(super) struct FrameKey {
    sidebar: SidebarKey,
    menu: Option<DesktopMenu>,
    snap: bool,
    mode: Option<String>,
    plugin_active: Option<(String, String)>,
    tool: ObjectTool,
    entity_choice: EntityChoice,
    light_type: mapper::LightType,
    definitions: Option<String>,
    presence: bool,
    people: Vec<(String, String, bool, bool)>,
    follow: Option<String>,
    host: bool,
    proposals: Vec<(u64, String, String)>,
    proposal: Option<u64>,
    settings: bool,
}

impl FrameKey {
    fn of(
        view: &View,
        workspace: &mapper::workspace::Workspace,
        proposals: &[mapper::workspace::ProposedEdit],
        network: Option<&Network>,
    ) -> Self {
        Self {
            sidebar: SidebarKey::of(view),
            menu: view.menu,
            snap: view.snap,
            mode: plugins::mode_name(view),
            plugin_active: view.plugin_active.clone(),
            tool: view.tool,
            entity_choice: view.entity_choice.clone(),
            light_type: view.light_type,
            definitions: workspace
                .editor
                .project
                .definitions
                .as_ref()
                .and_then(|d| serde_json::to_string(d).ok()),
            presence: view.show_presence,
            people: view
                .participants
                .iter()
                .map(|p| (p.id.clone(), p.name.clone(), p.agent, p.suggest))
                .collect(),
            follow: view.follow.clone(),
            host: network.is_some_and(|n| n.0.is_host()),
            proposals: proposals
                .iter()
                .map(|p| (p.id, p.author.clone(), p.description.clone()))
                .collect(),
            proposal: view.proposal,
            settings: view.settings.is_some(),
        }
    }
}

/// The title bar: the app icon, then the editor script's bar (`ui/header.luau`:
/// menus, project title, people). The window drags by the bar's empty space.
fn header(
    root: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    workspace: &mapper::workspace::Workspace,
    network: Option<&Network>,
    icon: Option<&MapperIcon>,
) {
    let at = described::EditorPlace::Header;
    let data = described::editor_data(at, workspace, view, network);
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
        if let Some(icon) = &icon {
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
        ))
        .with_children(|bar| {
            described::spawn_editor(bar, at, &data);
        });
    });
}

/// The sidebar, viewport overlays, tool strips and the Inspector.
fn workbench(
    root: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    workspace: &mapper::workspace::Workspace,
    proposals: &[mapper::workspace::ProposedEdit],
    network: Option<&Network>,
    kept_sidebar: Option<Entity>,
) {
    let project = &workspace.editor.project;
    root.spawn(Node {
        flex_grow: 1.,
        min_height: px(0),
        ..default()
    })
    .with_children(|workbench| {
        match kept_sidebar {
            Some(sidebar) => {
                let at = workbench.target_entity();
                workbench.commands().entity(sidebar).insert(ChildOf(at));
            }
            None => spawn_sidebar(workbench, &theme, &view, project, workspace.root().ok()),
        }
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
                viewport
                    .spawn(ds::viewport_group(Node {
                        align_self: AlignSelf::Center,
                        padding: UiRect::all(px(3)),
                        ..default()
                    }))
                    .with_children(|toolbar| {
                        title_menu(
                            toolbar,
                            &theme,
                            &view,
                            &plugins::mode_name(&view).unwrap_or_else(|| "Object".into()),
                            DesktopMenu::Mode,
                        );
                        toolbar.spawn(ds::divider(true));
                        toolbar
                            .spawn((
                                Node {
                                    align_items: AlignItems::Center,
                                    border_radius: BorderRadius::all(px(ds::RADIUS)),
                                    ..default()
                                },
                                BackgroundColor(
                                    if view.snap || view.menu == Some(DesktopMenu::Snap) {
                                        ds::toggle_fill(false)
                                    } else {
                                        Color::NONE
                                    },
                                ),
                            ))
                            .with_children(|snap| {
                                button(snap, &theme, "Snap to grid", Action::Snap, view.snap);
                                title_menu(snap, &theme, &view, "Snap settings", DesktopMenu::Snap);
                            });
                        toolbar.spawn(ds::divider(true));
                        title_menu(toolbar, &theme, &view, "Shading", DesktopMenu::Shading);
                    });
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
                        if view.plugin_mode.is_none() {
                            stack.spawn(tool_menu()).with_children(|tools| {
                                for (label, tool) in [
                                    ("Transform", ObjectTool::Transform),
                                    ("Draw brush", ObjectTool::Brush),
                                    ("Add entity", ObjectTool::Entity),
                                ] {
                                    button(
                                        tools,
                                        &theme,
                                        label,
                                        Action::ObjectTool(tool),
                                        view.tool == tool,
                                    );
                                }
                            });
                        }
                        tool_options(stack, &theme, &view, project.definitions.as_ref());
                        let facts = plugin_view::Facts::of(project, None, &view, true);
                        plugins::sections(
                            stack,
                            &view,
                            &facts,
                            mapper::plugin::Place::Toolbar,
                            None,
                        );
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
                        InspectorPanel,
                        ScrollPosition(Vec2::new(0., view.inspector_scroll)),
                    ))
                    .with_children(|inspector| {
                        text(inspector, "INSPECTOR", 11., ds::DIM);
                        inspector.spawn((
                            SelectionInspector::default(),
                            Node {
                                row_gap: px(ds::GAP),
                                ..column()
                            },
                        ));
                        if view.show_presence && !view.participants.is_empty() {
                            text(inspector, "Collaborators", 16., theme.fg);
                            for participant in &view.participants {
                                text(
                                    inspector,
                                    format!(
                                        "{}{}",
                                        participant.name,
                                        if participant.agent { " · agent" } else { "" }
                                    ),
                                    13.,
                                    theme.fg,
                                );
                                button(
                                    inspector,
                                    &theme,
                                    "Follow",
                                    Action::Follow(participant.id.clone()),
                                    view.follow.as_deref() == Some(&participant.id),
                                );
                                if network.as_ref().is_some_and(|n| n.0.is_host()) {
                                    button(
                                        inspector,
                                        &theme,
                                        if participant.suggest {
                                            "Revoke suggest"
                                        } else {
                                            "Allow suggest"
                                        },
                                        Action::Suggest(
                                            participant.id.clone(),
                                            !participant.suggest,
                                        ),
                                        participant.suggest,
                                    );
                                    button(
                                        inspector,
                                        &theme,
                                        "Disconnect",
                                        Action::Revoke(participant.id.clone()),
                                        false,
                                    );
                                }
                            }
                        }
                        if !proposals.is_empty() {
                            text(inspector, "Suggestions", 16., theme.fg);
                        }
                        for proposal in proposals {
                            text(
                                inspector,
                                format!("{} · {}", proposal.author, proposal.description),
                                13.,
                                theme.fg,
                            );
                            inspector
                                .spawn(Node {
                                    column_gap: px(theme.gap),
                                    ..default()
                                })
                                .with_children(|row| {
                                    button(
                                        row,
                                        &theme,
                                        "Preview",
                                        Action::Preview(proposal.id),
                                        view.proposal == Some(proposal.id),
                                    );
                                    button(
                                        row,
                                        &theme,
                                        "Accept",
                                        Action::Review(proposal.id, true),
                                        false,
                                    );
                                    button(
                                        row,
                                        &theme,
                                        "Reject",
                                        Action::Review(proposal.id, false),
                                        false,
                                    );
                                });
                        }
                    });
            });
    });
}

/// The status bar.
fn footer(
    root: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    workspace: &mapper::workspace::Workspace,
) {
    let at = described::EditorPlace::Footer;
    let data = described::editor_data(at, workspace, view, None);
    root.spawn((
        Node {
            height: px(28),
            padding: UiRect::horizontal(px(12)),
            align_items: AlignItems::Center,
            column_gap: px(16),
            ..default()
        },
        BackgroundColor(theme.panel),
    ))
    .with_children(|foot| {
        described::spawn_editor(foot, at, &data);
    });
}

pub(super) fn project_title(workspace: &mapper::workspace::Workspace) -> String {
    format!(
        "{}{}",
        workspace.editor.project.name,
        if workspace.dirty() { "  •" } else { "" }
    )
}
