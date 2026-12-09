//! The window layout, rebuilt when the map or the view changes, and the selection-driven Inspector.

use super::*;

pub(super) fn rebuild_ui(
    mut commands: Commands,
    existing: Query<Entity, With<EditorUi>>,
    sidebars: Query<Entity, With<Sidebar>>,
    mut sidebar_key: Local<Option<SidebarKey>>,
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
    // Keep the sidebar when nothing it shows changed; it is the costly part.
    let key = SidebarKey::of(&view, workspace.generation);
    let kept_sidebar = sidebars
        .single()
        .ok()
        // The Assets tab lists files on disk, which change behind our back.
        .filter(|_| key.tab != SidebarTab::Assets && sidebar_key.as_ref() == Some(&key));
    *sidebar_key = Some(key);
    if let Some(sidebar) = kept_sidebar {
        commands.entity(sidebar).remove::<ChildOf>();
    }
    for entity in &existing {
        commands.entity(entity).despawn();
    }
    let project = &workspace.editor.project;
    let proposals = workspace.proposals();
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
                text(top, "Mapper", 16., theme.fg);
                for (label, menu) in [
                    ("File", DesktopMenu::File),
                    ("View", DesktopMenu::View),
                    ("Settings", DesktopMenu::Settings),
                ] {
                    title_menu(top, &theme, &view, label, menu);
                }
                top.spawn(ds::divider(true));
                // The project this map belongs to, when it has a name.
                if let Some(name) = workspace
                    .root()
                    .ok()
                    .and_then(|folder| mapper::plugin::project(folder).ok())
                    .map(|(_, settings)| settings.name)
                    .filter(|name| !name.is_empty())
                {
                    text(top, format!("{name} ›"), 13., theme.dim);
                }
                top.spawn((
                    ProjectTitle,
                    SharedText,
                    Text::new(project_title(&workspace)),
                    TextFont {
                        font_size: FontSize::Px(14.),
                        ..default()
                    },
                    TextColor(theme.fg),
                ));
                if let Some(filename) = workspace.path.as_deref().and_then(Path::file_name) {
                    text(
                        top,
                        format!("/ {}", filename.to_string_lossy()),
                        13.,
                        theme.dim,
                    );
                }
                top.spawn((
                    Node {
                        flex_grow: 1.,
                        align_self: AlignSelf::Stretch,
                        ..default()
                    },
                    BackgroundColor(Color::NONE),
                    Pickable::default(),
                    Hovered::default(),
                    TitlebarDragRegion,
                ));
                if view.show_presence {
                    for participant in
                        view.participants
                            .iter()
                            .take(if view.show_all_participants {
                                usize::MAX
                            } else {
                                3
                            })
                    {
                        let initials: String = participant
                            .name
                            .split_whitespace()
                            .take(2)
                            .filter_map(|word| word.chars().next())
                            .collect();
                        let palette = [
                            Color::srgb(0.36, 0.43, 0.67),
                            Color::srgb(0.48, 0.37, 0.56),
                            Color::srgb(0.30, 0.52, 0.46),
                            Color::srgb(0.62, 0.43, 0.33),
                            Color::srgb(0.43, 0.45, 0.32),
                        ];
                        let seed = participant
                            .id
                            .bytes()
                            .fold(0_u32, |n, b| n.wrapping_mul(31).wrapping_add(u32::from(b)));
                        top.spawn((
                            Button,
                            Hovered::default(),
                            Action::Follow(participant.id.clone()),
                            Node {
                                min_width: px(30),
                                min_height: px(30),
                                justify_content: JustifyContent::Center,
                                align_items: AlignItems::Center,
                                border_radius: BorderRadius::all(px(6)),
                                ..default()
                            },
                            BackgroundColor(palette[seed as usize % palette.len()]),
                        ))
                        .observe(activate)
                        .with_children(|avatar| {
                            text(avatar, initials.to_uppercase(), 12., theme.fg)
                        });
                    }
                    if view.participants.len() > 3 {
                        button(
                            top,
                            &theme,
                            &format!("+{}", view.participants.len() - 3),
                            Action::MoreParticipants,
                            view.show_all_participants,
                        );
                    }
                }
            });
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
                                        button(
                                            snap,
                                            &theme,
                                            "Snap to grid",
                                            Action::Snap,
                                            view.snap,
                                        );
                                        title_menu(
                                            snap,
                                            &theme,
                                            &view,
                                            "Snap settings",
                                            DesktopMenu::Snap,
                                        );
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
                                plugins::toolbar(stack, &theme, &view);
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
                text(
                    foot,
                    match view.camera_mode {
                        CameraMode::Perspective => {
                            "Right-drag to look · A/D and Q/E to pan · W/S or scroll to fly"
                        }
                        CameraMode::Orthographic => {
                            "Right-drag to look · A/D and Q/E to pan · W/S or scroll to zoom"
                        }
                    },
                    12.,
                    theme.dim,
                );
                foot.spawn(Node {
                    flex_grow: 1.,
                    ..default()
                });
                foot.spawn((
                    BrushDimensionsLabel,
                    Text::default(),
                    TextFont {
                        font_size: FontSize::Px(12.),
                        ..default()
                    },
                    TextColor(theme.accent),
                ));
                let status = if view.status.is_empty() {
                    workspace
                        .latest_activity
                        .as_ref()
                        .filter(|item| view.show_presence && item.author != "You")
                        .map(|item| format!("{} · {}", item.author, item.description))
                        .unwrap_or_else(|| format!("{} objects", project.entities.len()))
                } else {
                    view.status.clone()
                };
                shortcut_text(foot, &status, 12., theme.fg);
            });
            if let Some(state) = &view.settings {
                settings::spawn(root, state);
            }
        });
}

pub(super) fn project_title(workspace: &mapper::workspace::Workspace) -> String {
    format!(
        "{}{}",
        workspace.editor.project.name,
        if workspace.dirty() { "  •" } else { "" }
    )
}
