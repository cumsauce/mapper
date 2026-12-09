//! The sidebar: Scene outline, Assets and World tabs, drag and drop of rows.

use super::*;

pub(super) fn refresh_visibility(
    mut commands: Commands,
    mut view: ResMut<View>,
    session: Res<Session>,
    mut names: Query<(&SceneRowName, &mut TextColor)>,
    eyes: Query<(Entity, &SceneVisibilityIcon, &ChildOf)>,
    mut title: Query<&mut Text, With<ProjectTitle>>,
) {
    if view.visibility_updates.is_empty() {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    let entities = &workspace.editor.project.entities;
    for (name, mut color) in &mut names {
        if view.visibility_updates.contains(&name.0)
            && let Some(object) = entities.get(&name.0)
        {
            color.0 = if object.hidden { ds::FAINT } else { ds::FG };
        }
    }
    for (icon, eye, parent) in &eyes {
        if view.visibility_updates.contains(&eye.0)
            && let Some(object) = entities.get(&eye.0)
        {
            let (glyph, action) = if object.hidden {
                (ds::Icon::Hide, "Show")
            } else {
                (ds::Icon::Eye, "Hide")
            };
            commands.entity(icon).insert(PendingIcon(glyph));
            commands
                .entity(parent.parent())
                .insert(AccessibleLabel(format!("{action} {}", object.name)));
        }
    }
    if let Ok(mut title) = title.single_mut() {
        title.0 = project_title(&workspace);
    }
    view.visibility_updates.clear();
}

/// What the sidebar shows: it is rebuilt only when this changes, so menus,
/// tools and selection leave its rows (one per object) alone.
#[derive(Clone, PartialEq)]
pub(super) struct SidebarKey {
    pub(super) generation: u64,
    pub(super) tab: SidebarTab,
    pub(super) collapsed: std::collections::BTreeSet<String>,
    pub(super) asset_search: String,
    pub(super) locating: bool,
    pub(super) menu: Option<DesktopMenu>,
    pub(super) plugins: Vec<(String, usize)>,
    plugin_args:
        std::collections::BTreeMap<(String, String), serde_json::Map<String, serde_json::Value>>,
}

impl SidebarKey {
    pub(super) fn of(view: &View, generation: u64) -> Self {
        let world = view.tab == SidebarTab::World;
        Self {
            generation,
            tab: view.tab,
            collapsed: view.collapsed.clone(),
            asset_search: view.asset_search.clone(),
            locating: world && view.locating,
            menu: view.menu.filter(|_| world),
            plugins: view
                .plugin_tools
                .iter()
                .map(|e| (e.plugin.clone(), e.tools.len()))
                .collect(),
            plugin_args: if world {
                view.plugin_args.clone()
            } else {
                Default::default()
            },
        }
    }
}

/// The sidebar: the Scene, Assets and World tabs.
pub(super) fn spawn_sidebar(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    project: &mapper::Project,
    root: Option<&Path>,
) {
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
            // Rows take their own drops; this one is the space
            // around them, which ungroups.
            OutlineDrop(None),
            ScrollPosition(Vec2::new(0., view.sidebar_scroll)),
        ))
        .observe(drop_on_outline)
        .with_children(|outline| {
            outline
                .spawn(Node {
                    column_gap: px(theme.gap),
                    ..default()
                })
                .with_children(|row| {
                    for (label, tab) in [
                        ("Scene", SidebarTab::Scene),
                        ("Assets", SidebarTab::Assets),
                        ("World", SidebarTab::World),
                    ] {
                        let action = Action::Tab(tab);
                        button(row, &theme, label, action, view.tab == tab);
                    }
                });
            if view.tab == SidebarTab::World {
                let sunlit = has_sun(project);
                world_panel(outline, &theme, &view, &project.world, sunlit);
                plugins::buttons(outline, &theme, &view, mapper::plugin::Place::World, None);
            }
            if view.tab == SidebarTab::Assets {
                text(outline, "Search project assets · Enter", 12., theme.dim);
                outline.spawn((
                    AssetSearch,
                    ds::text_field(),
                    EditableText::new(&view.asset_search),
                    TextFont {
                        font_size: FontSize::Px(13.),
                        ..default()
                    },
                    TextColor(theme.fg),
                    Node {
                        min_height: px(theme.row),
                        width: percent(100),
                        padding: UiRect::all(px(5)),
                        ..default()
                    },
                    BackgroundColor(theme.field),
                ));
                if let Some(root) = root {
                    for asset in project_assets(root, &view.asset_search) {
                        button(
                            outline,
                            &theme,
                            asset.to_string_lossy(),
                            Action::PlaceAsset(asset.clone()),
                            false,
                        );
                    }
                }
                button(outline, &theme, "Import linked asset…", Action::Add, false);
            }
            if view.tab == SidebarTab::Scene {
                let mut groups: Vec<&str> = project
                    .entities
                    .values()
                    .filter_map(|entity| entity.group.as_deref())
                    .collect();
                groups.sort_unstable();
                groups.dedup();
                let chosen = selection::chosen(&view);
                for group in groups {
                    let all = selection::members(project, group)
                        .iter()
                        .all(|id| chosen.contains(id));
                    if !outline_heading(outline, &view, group, all) {
                        continue;
                    }
                    for object in project
                        .entities
                        .values()
                        .filter(|entity| entity.group.as_deref() == Some(group))
                        .filter(|entity| !nested(project, entity))
                    {
                        outline_branch(outline, project, object, &view, 1);
                    }
                }
                for object in project
                    .entities
                    .values()
                    .filter(|entity| entity.group.is_none())
                    .filter(|entity| !nested(project, entity))
                    // Plugin runs are records, not objects.
                    .filter(|e| !matches!(e.kind, EntityKind::PluginRun { .. }))
                {
                    outline_branch(outline, project, object, &view, 0);
                }
            }
        });
}

/// The sidebar panel, which scrolls under the mouse wheel.
#[derive(Component)]
pub(super) struct Sidebar;

/// Where an outline line puts what is dropped on it; `None` is ungrouped.
#[derive(Component, Clone)]
pub(super) struct OutlineDrop(Option<String>);

/// A group's line. Clicking it selects the group, and its arrow folds it.
/// Returns whether it is unfolded.
pub(super) fn outline_heading(
    parent: &mut ChildSpawnerCommands,
    view: &View,
    group: &str,
    active: bool,
) -> bool {
    let key = format!("g:{group}");
    let open = !view.collapsed.contains(&key);
    let (fold, verb) = if open {
        (ds::Icon::Chevron, "Collapse")
    } else {
        (ds::Icon::ChevronRight, "Expand")
    };
    parent
        .spawn((
            Button,
            Action::SelectGroup(group.to_owned()),
            AccessibleLabel(format!("Select group {group}")),
            ds::piece(ds::Kind::Row),
        ))
        .insert((
            ds::Ui::new(ds::Kind::Row).on(active),
            OutlineDrop(Some(group.to_owned())),
            Hovered::default(),
            Node {
                height: px(28),
                flex_shrink: 0.,
                width: percent(100),
                align_items: AlignItems::Center,
                column_gap: px(6),
                overflow: Overflow::clip_x(),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .observe(drag_over_outline)
        .observe(drag_off_outline)
        .observe(drop_on_outline)
        .with_children(|row| {
            row.spawn((
                Button,
                Action::ToggleOutline(key),
                AccessibleLabel(format!("{verb} {group}")),
                Node {
                    width: px(14),
                    flex_shrink: 0.,
                    ..default()
                },
            ))
            .observe(activate)
            .with_children(|button| {
                button.spawn((PendingIcon(fold), Pickable::IGNORE));
            });
            row.spawn((PendingIcon(ds::Icon::FolderOpen), Pickable::IGNORE));
            row.spawn((
                Text::new(group.to_owned()),
                SharedText,
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(ds::DIM),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
                Node {
                    min_width: px(0),
                    overflow: Overflow::clip_x(),
                    ..default()
                },
            ));
        });
    open
}

pub(super) fn drag_over_outline(
    mut over: On<PointerDragEnter>,
    rows: Query<(), With<SceneRow>>,
    mut commands: Commands,
) {
    if rows.contains(over.dragged) {
        commands
            .entity(over.entity)
            .insert(Outline::new(px(1), px(-1), ds::ACCENT));
    }
    over.propagate(false);
}

pub(super) fn drag_off_outline(mut off: On<PointerDragLeave>, mut commands: Commands) {
    commands.entity(off.entity).remove::<Outline>();
    off.propagate(false);
}

pub(super) fn drop_on_outline(
    mut drop: On<PointerDragDrop>,
    rows: Query<&SceneRow>,
    targets: Query<&OutlineDrop>,
    session: Res<Session>,
    mut view: ResMut<View>,
    mut commands: Commands,
) {
    drop.propagate(false);
    commands.entity(drop.entity).remove::<Outline>();
    let (Ok(row), Ok(target)) = (rows.get(drop.dropped), targets.get(drop.entity)) else {
        return;
    };
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let commands = regroup(
        &view,
        &workspace.editor.project,
        &row.0,
        target.0.as_deref(),
    );
    if commands.is_empty() {
        return;
    }
    let description = match &target.0 {
        Some(group) => format!("Moved to {group}"),
        None => "Removed from group".into(),
    };
    view.status = match workspace.edit("You".into(), description.clone(), commands) {
        Ok(()) => description,
        Err(error) => error,
    };
    view.ui_generation = None;
}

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

pub(super) fn over_sidebar(window: &Window) -> bool {
    window
        .cursor_position()
        .is_some_and(|cursor| cursor.x < OUTLINE + 12. && cursor.y > HEADER)
}

/// Whether the outline lists `entity` under the brush it cuts.
pub(super) fn nested(project: &mapper::Project, entity: &MapEntity) -> bool {
    selection::parent_of(entity)
        .and_then(|id| project.entities.get(id))
        .is_some_and(|parent| parent.group == entity.group)
}

/// A row and, indented under it, its child cuts.
pub(super) fn outline_branch(
    outline: &mut ChildSpawnerCommands,
    project: &mapper::Project,
    object: &MapEntity,
    view: &View,
    depth: usize,
) {
    let selected = selection::chosen(view);
    let cuts: Vec<_> = selection::children(project, std::slice::from_ref(&object.id))
        .into_iter()
        .filter(|child| nested(project, child))
        .collect();
    let open = !view.collapsed.contains(&format!("e:{}", object.id));
    let fold = (!cuts.is_empty()).then_some(open);
    outline_row(outline, object, &selected, depth, fold);
    for child in cuts.iter().filter(|_| open) {
        outline_row(outline, child, &selected, depth + 1, None);
    }
}

pub(super) fn outline_row(
    parent: &mut ChildSpawnerCommands,
    object: &MapEntity,
    selected: &[String],
    depth: usize,
    fold: Option<bool>,
) {
    let active = selected.contains(&object.id);
    parent
        .spawn((
            Button,
            Action::Select(object.id.clone()),
            AccessibleLabel(format!("Select {}", object.name)),
            ds::piece(ds::Kind::Row),
        ))
        .insert((
            ds::Ui::new(ds::Kind::Row).on(active),
            SceneRow(object.id.clone()),
            OutlineDrop(object.group.clone()),
            Node {
                height: px(30),
                flex_shrink: 0.,
                width: percent(100),
                align_items: AlignItems::Center,
                // Fold arrows hang in the margin, so icons at one level line
                // up with or without one.
                padding: UiRect::left(
                    px((depth * 12 + if fold.is_some() { 0 } else { 20 }) as f32),
                ),
                column_gap: px(6),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .observe(drag_over_outline)
        .observe(drag_off_outline)
        .observe(drop_on_outline)
        .with_children(|row| {
            if object.group.is_some() {
                // The guide that ties a member to its folder.
                row.spawn((
                    Node {
                        position_type: PositionType::Absolute,
                        left: px(7),
                        top: px(-8),
                        bottom: px(0),
                        width: px(1),
                        ..default()
                    },
                    BackgroundColor(ds::FAINT.with_alpha(0.5)),
                    Pickable::IGNORE,
                ));
            }
            if let Some(open) = fold {
                let (icon, verb) = if open {
                    (ds::Icon::Chevron, "Collapse")
                } else {
                    (ds::Icon::ChevronRight, "Expand")
                };
                row.spawn((
                    Button,
                    Action::ToggleOutline(format!("e:{}", object.id)),
                    AccessibleLabel(format!("{verb} {}", object.name)),
                    Node {
                        width: px(14),
                        flex_shrink: 0.,
                        ..default()
                    },
                ))
                .observe(activate)
                .with_children(|button| {
                    button.spawn((PendingIcon(icon), ds::Ink::Icon, Pickable::IGNORE));
                });
            }
            row.spawn((PendingIcon(ds::Icon::Part), ds::Ink::Icon, Pickable::IGNORE));
            row.spawn((
                Text::new(object.name.clone()),
                SceneRowName(object.id.clone()),
                SharedText,
                TextFont {
                    font_size: FontSize::Px(13.),
                    ..default()
                },
                TextColor(if object.hidden { ds::FAINT } else { ds::FG }),
                TextLayout::no_wrap(),
                Pickable::IGNORE,
                Node {
                    flex_grow: 1.,
                    flex_basis: px(0),
                    min_width: px(0),
                    overflow: Overflow::clip_x(),
                    ..default()
                },
            ));
            let label = format!(
                "{} {}",
                if object.hidden { "Show" } else { "Hide" },
                object.name
            );
            row.spawn((
                Button,
                Action::ToggleObject(object.id.clone()),
                ds::piece(ds::Kind::IconButton),
                AccessibleLabel(label),
            ))
            .insert(Node {
                width: px(28),
                height: px(28),
                flex_shrink: 0.,
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                ..default()
            })
            .observe(activate)
            .with_children(|eye| {
                eye.spawn((
                    SceneVisibilityIcon(object.id.clone()),
                    PendingIcon(if object.hidden {
                        ds::Icon::Hide
                    } else {
                        ds::Icon::Eye
                    }),
                    ds::Ink::Icon,
                    Pickable::IGNORE,
                ));
            });
        });
}

pub(super) fn project_assets(root: &Path, search: &str) -> Vec<PathBuf> {
    pub(super) fn visit(root: &Path, dir: &Path, search: &str, out: &mut Vec<PathBuf>) {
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

pub(super) fn asset_search_input(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<&EditableText, With<AssetSearch>>,
    mut view: ResMut<View>,
) {
    if !keys.just_pressed(KeyCode::Enter) {
        return;
    }
    if let Some(input) = focus.get().and_then(|id| inputs.get(id).ok()) {
        view.asset_search = input.value().to_string();
        focus.clear();
        view.ui_generation = None;
    }
}
