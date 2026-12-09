//! Shared widgets of the window: text, buttons, dropdowns, tooltips, menus.

use super::*;

/// [`text`] with the Mac key symbols the fonts lack drawn as icons.
pub(super) fn shortcut_text(
    parent: &mut ChildSpawnerCommands,
    content: &str,
    size: f32,
    color: Color,
) {
    let key = |c: char| match c {
        '⌘' => Some(ds::Icon::Command),
        '⇧' => Some(ds::Icon::Shift),
        _ => None,
    };
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            ..default()
        })
        .with_children(|line| {
            let mut run = String::new();
            for c in content.chars() {
                let Some(icon) = key(c) else {
                    // Spaces beside an icon would otherwise be trimmed away.
                    run.push(if c == ' ' { '\u{a0}' } else { c });
                    continue;
                };
                if !run.is_empty() {
                    text(line, std::mem::take(&mut run), size, color);
                }
                line.spawn((PendingIcon(icon), InlineIcon(color)));
            }
            if !run.is_empty() {
                text(line, run, size, color);
            }
        });
}

pub(super) fn text(
    parent: &mut ChildSpawnerCommands,
    content: impl Into<String>,
    size: f32,
    color: Color,
) {
    parent.spawn((
        Text::new(content),
        SharedText,
        ds::Ink::Main,
        TextFont {
            font_size: FontSize::Px(size),
            ..default()
        },
        TextColor(color),
    ));
}

/// A floating vertical menu in the viewport's tool column.
pub(super) fn tool_menu() -> impl Bundle {
    (
        Node {
            min_width: px(40),
            row_gap: px(2),
            padding: UiRect::all(px(4)),
            border_radius: BorderRadius::all(px(ds::OVERLAY_RADIUS)),
            ..column()
        },
        BackgroundColor(ds::OVERLAY),
        ds::overlay_shadow(),
    )
}

/// The options strip under the tools: one icon per setting, each opening a
/// menu to its right. Transform has no settings, so it has no strip.
pub(super) fn tool_options(
    column: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    definitions: Option<&mapper::definitions::Definitions>,
) {
    let entry = |label: &str, icon, action, selected| MenuEntry {
        selected,
        icon: Some(icon),
        ..MenuEntry::new(label, action)
    };
    match view.tool {
        ObjectTool::Transform | ObjectTool::Plugin => {}
        ObjectTool::Brush => {
            column.spawn(tool_menu()).with_children(|strip| {
                let boxes = Action::ObjectTool(ObjectTool::Brush);
                let mut shapes = vec![entry("Box", ds::Icon::Cube, boxes.clone(), true)];
                // Only box brushes exist so far.
                shapes.extend(
                    [
                        ("Cylinder", ds::Icon::Cylinder),
                        ("Wedge", ds::Icon::Wedge),
                        ("Sphere", ds::Icon::Sphere),
                    ]
                    .map(|(label, icon)| MenuEntry {
                        disabled: true,
                        ..entry(label, icon, boxes.clone(), false)
                    }),
                );
                dropdown(
                    strip,
                    theme,
                    view,
                    DesktopMenu::BrushShape,
                    "Shape",
                    false,
                    shapes,
                );
            });
        }
        ObjectTool::Entity => {
            column.spawn(tool_menu()).with_children(|strip| {
                let entity = view.entity_choice == EntityChoice::Entity;
                let action = Action::SetEntityChoice(EntityChoice::Entity);
                strip_button(strip, "Entity", ds::Icon::Diamond, action, entity);

                let types = [
                    ("Point", ds::Icon::Light, LightType::Point),
                    ("Spot", ds::Icon::Cone, LightType::Spot),
                    ("Directional", ds::Icon::Sun, LightType::Directional),
                    ("Rect", ds::Icon::Square, LightType::Rect),
                ]
                .map(|(label, icon, value)| {
                    let selected = view.light_type == value;
                    entry(label, icon, Action::SetLightType(value), selected)
                });
                let light = view.entity_choice == EntityChoice::Light;
                let menu = DesktopMenu::LightType;
                dropdown(strip, theme, view, menu, "Light", light, types.into());

                // Types from loaded project definitions get their own menu.
                let templates: Vec<_> = definitions
                    .iter()
                    .flat_map(|d| &d.templates)
                    .map(|t| {
                        let value = EntityChoice::Template(t.id.clone());
                        let selected = view.entity_choice == value;
                        let action = Action::SetEntityChoice(value);
                        entry(&t.label, ds::Icon::Part, action, selected)
                    })
                    .collect();
                if !templates.is_empty() {
                    let chosen = templates.iter().any(|t| t.selected);
                    let menu = DesktopMenu::EntityType;
                    dropdown(strip, theme, view, menu, "Type", chosen, templates);
                }
            });
        }
    }
}

/// The name shown beside a tool button after a short hover.
#[derive(Component)]
pub(super) struct Tooltip {
    pub(super) label: String,
    pub(super) hovered_for: f32,
    pub(super) popup: Option<Entity>,
}

impl Tooltip {
    pub(super) fn new(label: String) -> Self {
        Self {
            label,
            hovered_for: 0.,
            popup: None,
        }
    }
}

pub(super) fn tooltips(
    mut commands: Commands,
    time: Res<Time>,
    view: Res<View>,
    mut buttons: Query<(Entity, &Hovered, &mut Tooltip)>,
) {
    for (button, hovered, mut tooltip) in &mut buttons {
        if !hovered.0 || view.menu.is_some() {
            tooltip.hovered_for = 0.;
            if let Some(popup) = tooltip.popup.take() {
                commands.entity(popup).despawn();
            }
            continue;
        }
        tooltip.hovered_for += time.delta_secs();
        if tooltip.popup.is_some() || tooltip.hovered_for < 0.4 {
            continue;
        }
        let popup = commands
            .spawn((
                ChildOf(button),
                Node {
                    position_type: PositionType::Absolute,
                    left: px(42),
                    top: px(4),
                    padding: UiRect::axes(px(8), px(4)),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(6)),
                    ..default()
                },
                BackgroundColor(ds::RAISE),
                BorderColor::all(ds::FIELD),
                GlobalZIndex(11),
                Pickable::IGNORE,
            ))
            .with_children(|popup| {
                text(popup, tooltip.label.clone(), 12., ds::FG);
            })
            .id();
        tooltip.popup = Some(popup);
    }
}

pub(super) fn strip_button(
    parent: &mut ChildSpawnerCommands,
    label: impl Into<String>,
    icon: ds::Icon,
    action: Action,
    on: bool,
) {
    let kind = ds::Kind::IconButton;
    let label = label.into();
    parent
        .spawn((
            Button,
            action,
            ds::piece(kind),
            Tooltip::new(label.clone()),
            AccessibleLabel(label),
        ))
        .insert((
            ds::Ui::new(kind).on(on),
            Node {
                width: px(32),
                height: px(32),
                justify_content: JustifyContent::Center,
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
        ))
        .observe(activate)
        .with_children(|row| {
            row.spawn((PendingIcon(icon), ds::Ink::Icon));
        });
}

pub(super) fn dropdown(
    strip: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    menu: DesktopMenu,
    name: &str,
    on: bool,
    choices: Vec<MenuEntry>,
) {
    let open = view.menu == Some(menu);
    let Some(current) = choices.iter().find(|c| c.selected).or(choices.first()) else {
        return;
    };
    let icon = current.icon.unwrap_or(ds::Icon::Part);
    let label = format!("{name}: {}", current.label);
    strip.spawn(Node::default()).with_children(|anchor| {
        strip_button(anchor, label, icon, Action::Menu(menu), on || open);
        // A corner caret marks the menu without taking any space.
        anchor
            .spawn((
                Node {
                    position_type: PositionType::Absolute,
                    right: px(0),
                    bottom: px(0),
                    ..default()
                },
                Pickable::IGNORE,
            ))
            .with_children(|corner| {
                corner.spawn((PendingIcon(ds::Icon::Corner), Pickable::IGNORE));
            });
        if open {
            menu_popup(anchor, theme, choices, px(0), px(32. + 10.), 156.);
        }
    });
}

pub(super) fn button(
    parent: &mut ChildSpawnerCommands,
    _theme: &Theme,
    label: impl Into<String>,
    action: Action,
    active: bool,
) {
    let (kind, icon) = match &action {
        Action::Select(_) => (ds::Kind::Row, Some(ds::Icon::Part)),
        Action::Tab(_) => (ds::Kind::Tab, None),
        Action::RemoveAtmosphere => (ds::Kind::IconButton, Some(ds::Icon::X)),
        Action::AddSun => (ds::Kind::Button, Some(ds::Icon::Sun)),
        Action::ToggleLocation => (
            ds::Kind::Button,
            Some(if active {
                ds::Icon::Chevron
            } else {
                ds::Icon::ChevronRight
            }),
        ),
        Action::Menu(DesktopMenu::Atmosphere) => (ds::Kind::Button, Some(ds::Icon::Plus)),
        Action::Menu(DesktopMenu::Face | DesktopMenu::Material) | Action::ResetFace => {
            (ds::Kind::Button, None)
        }
        Action::Menu(_) => (ds::Kind::ViewportChip, None),
        Action::ObjectTool(ObjectTool::Transform) => (ds::Kind::IconButton, Some(ds::Icon::Move)),
        Action::ObjectTool(ObjectTool::Brush) => (ds::Kind::IconButton, Some(ds::Icon::Cube)),
        Action::ObjectTool(ObjectTool::Entity) => {
            (ds::Kind::IconButton, Some(ds::Icon::CirclePlus))
        }
        Action::Snap => (ds::Kind::IconButton, Some(ds::Icon::Magnet)),
        // A choice: the current one is filled.
        Action::SetBrushOperation(_) => (ds::Kind::IconButton, None),
        Action::Grid => (ds::Kind::ViewportChip, Some(ds::Icon::Grid)),
        Action::Open => (ds::Kind::Button, Some(ds::Icon::FolderOpen)),
        Action::EditInModeler | Action::LinkSource => {
            (ds::Kind::IconButton, Some(ds::Icon::Pencil))
        }
        Action::ToggleObject(_) => (
            ds::Kind::IconButton,
            Some(if active {
                ds::Icon::Eye
            } else {
                ds::Icon::Hide
            }),
        ),
        _ => (ds::Kind::Button, None),
    };
    let label = label.into();
    let tool = matches!(&action, Action::ObjectTool(_));
    let choice = matches!(
        &action,
        Action::SetBrushOperation(_) | Action::SetSkyRendering(_)
    );
    let icon_only = matches!(
        &action,
        Action::ObjectTool(_)
            | Action::ToggleObject(_)
            | Action::RemoveAtmosphere
            | Action::Snap
            | Action::EditInModeler
            | Action::LinkSource
    );
    let chevron = match &action {
        Action::Menu(_) => Some(ds::Icon::Chevron),
        _ => None,
    };
    let mut piece = parent.spawn((
        Button,
        action,
        ds::piece(kind),
        AccessibleLabel(label.clone()),
    ));
    piece.insert(ds::Ui::new(kind).on(active));
    if tool {
        piece.insert(Tooltip::new(label.clone()));
    }
    if icon_only {
        piece.insert(Node {
            width: px(32),
            height: px(32),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(ds::RADIUS)),
            ..default()
        });
    }
    if choice {
        piece.insert(Node {
            height: px(ds::ROW_H),
            padding: UiRect::horizontal(px(10)),
            align_items: AlignItems::Center,
            border_radius: BorderRadius::all(px(ds::RADIUS)),
            ..default()
        });
    }
    piece.observe(activate).with_children(|row| {
        if let Some(icon) = icon {
            row.spawn((PendingIcon(icon), ds::Ink::Icon));
        }
        if !icon_only {
            text(row, label, 13., ds::FG);
        }
        if let Some(chevron) = chevron {
            row.spawn((PendingIcon(chevron), ds::Ink::Icon));
        }
    });
}

pub(super) fn title_menu(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    view: &View,
    label: &str,
    menu: DesktopMenu,
) {
    let open = view.menu == Some(menu);
    parent.spawn(column()).with_children(|anchor| {
        let kind = if menu == DesktopMenu::Mode {
            ds::Kind::Button
        } else if menu == DesktopMenu::Snap {
            ds::Kind::IconButton
        } else {
            ds::Kind::ViewportChip
        };
        let mut trigger = anchor.spawn((
            Button,
            ds::piece(kind),
            AccessibleLabel(label.to_owned()),
            Action::Menu(menu),
        ));
        trigger.insert(ds::Ui::new(kind).on(open));
        if menu == DesktopMenu::Snap {
            trigger.insert(Node {
                width: px(24),
                height: px(32),
                align_items: AlignItems::Center,
                justify_content: JustifyContent::Center,
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            });
        }
        trigger.observe(activate).with_children(|row| {
            match menu {
                DesktopMenu::Snap => {}
                DesktopMenu::Shading => {
                    row.spawn((PendingIcon(shading_icon(view.shading)), ds::Ink::Icon));
                }
                _ => text(row, label, 13., theme.fg),
            }
            row.spawn((PendingIcon(ds::Icon::Chevron), ds::Ink::Icon));
        });
        if !open {
            return;
        }
        let shortcut = |mac, other| {
            if cfg!(target_os = "macos") {
                mac
            } else {
                other
            }
        };
        let item = |label: &str, action| MenuEntry::new(label, action);
        let choices = match menu {
            DesktopMenu::File => [
                MenuEntry {
                    shortcut: shortcut("⌘O", "Ctrl+O"),
                    ..item("Open…", Action::Open)
                },
                MenuEntry {
                    shortcut: shortcut("⌘S", "Ctrl+S"),
                    ..item("Save", Action::Save)
                },
                MenuEntry {
                    shortcut: shortcut("⇧⌘E", "Ctrl+Shift+E"),
                    ..item("Export BSN…", Action::Export)
                },
                item("Load entity definitions…", Action::LoadDefinitions),
                item("New map…", Action::New),
            ]
            .into_iter()
            .chain(
                plugins::menu(view, "file")
                    .into_iter()
                    .map(|(label, action)| item(&label, action)),
            )
            .collect(),
            DesktopMenu::View => vec![
                MenuEntry {
                    selected: view.show_grid,
                    ..item("Show grid", Action::Grid)
                },
                MenuEntry {
                    selected: view.camera_mode == CameraMode::Perspective,
                    ..item("Perspective", Action::CameraMode(CameraMode::Perspective))
                },
                MenuEntry {
                    selected: view.camera_mode == CameraMode::Orthographic,
                    ..item("Orthographic", Action::CameraMode(CameraMode::Orthographic))
                },
                item("Reset camera", Action::ResetCamera),
            ]
            .into_iter()
            .chain(
                plugins::menu(view, "view")
                    .into_iter()
                    .map(|(label, action)| item(&label, action)),
            )
            .collect(),
            DesktopMenu::Settings => vec![
                MenuEntry {
                    selected: view.show_presence,
                    ..item("Show agent presence", Action::Presence)
                },
                item(
                    "Project settings…",
                    Action::Settings(settings::Do::Open(settings::Page::Project)),
                ),
                item(
                    "Plugins…",
                    Action::Settings(settings::Do::Open(settings::Page::Plugins)),
                ),
                item("Invite…", Action::Invite(false)),
                item("Invite agent…", Action::Invite(true)),
            ],
            DesktopMenu::Mode => std::iter::once(MenuEntry {
                selected: view.plugin_mode.is_none(),
                ..item("Object", Action::PluginMode(None))
            })
            .chain(
                plugins::modes(view)
                    .into_iter()
                    .map(|(name, plugin, mode)| {
                        let chosen =
                            view.plugin_mode.as_ref() == Some(&(plugin.clone(), mode.clone()));
                        MenuEntry {
                            selected: chosen,
                            ..item(&name, Action::PluginMode(Some((plugin, mode))))
                        }
                    }),
            )
            .collect(),
            DesktopMenu::Snap => vec![MenuEntry {
                selected: view.snap,
                icon: Some(ds::Icon::Grid),
                ..item("Grid · 0.5 m", Action::EnableGridSnap)
            }],
            DesktopMenu::Shading => [
                ("Shaded", Shading::Shaded),
                ("Lit", Shading::Lit),
                ("Fullbright", Shading::Fullbright),
                ("Wireframe", Shading::Wireframe),
            ]
            .into_iter()
            .map(|(label, shading)| MenuEntry {
                selected: view.shading == shading,
                icon: Some(shading_icon(shading)),
                ..item(label, Action::SetShading(shading))
            })
            .collect(),
            // Built by `dropdown` in the tool strip.
            DesktopMenu::BrushShape
            | DesktopMenu::EntityType
            | DesktopMenu::LightType
            | DesktopMenu::Atmosphere
            | DesktopMenu::SkyRendering
            | DesktopMenu::Face
            | DesktopMenu::Material => return,
        };
        let width = if menu == DesktopMenu::File {
            214.
        } else {
            156.
        };
        menu_popup(anchor, theme, choices, px(ds::ROW_H + 5.), px(0), width);
    });
}

pub(super) fn menu_popup(
    anchor: &mut ChildSpawnerCommands,
    theme: &Theme,
    choices: Vec<MenuEntry>,
    top: Val,
    left: Val,
    min_width: f32,
) -> Entity {
    anchor
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                top,
                left,
                min_width: px(min_width),
                padding: UiRect::all(px(4)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                ..column()
            },
            BackgroundColor(ds::RAISE),
            BorderColor::all(ds::FIELD),
            ds::overlay_shadow(),
            GlobalZIndex(10),
        ))
        .with_children(|popup| {
            for entry in choices {
                let mut piece = popup.spawn((
                    Button,
                    ds::piece(ds::Kind::Row),
                    entry.action,
                    AccessibleLabel(entry.label.clone()),
                ));
                if entry.disabled {
                    let mut ui = ds::Ui::new(ds::Kind::Row);
                    ui.disabled = true;
                    piece.insert(ui);
                } else {
                    piece.observe(activate);
                }
                piece.with_children(|row| {
                    if let Some(icon) = entry.icon {
                        row.spawn((PendingIcon(icon), ds::Ink::Icon));
                    }
                    let ink = if entry.disabled { theme.dim } else { theme.fg };
                    text(row, entry.label, 12., ink);
                    row.spawn(Node {
                        flex_grow: 1.,
                        ..default()
                    });
                    if entry.selected {
                        row.spawn((PendingIcon(ds::Icon::Check), ds::Ink::Icon));
                    }
                    if !entry.shortcut.is_empty() {
                        shortcut_text(row, entry.shortcut, 11., theme.dim);
                    }
                });
            }
        })
        .id()
}

pub(super) struct MenuEntry {
    pub(super) label: String,
    pub(super) action: Action,
    pub(super) shortcut: &'static str,
    pub(super) icon: Option<ds::Icon>,
    pub(super) selected: bool,
    pub(super) disabled: bool,
}

impl MenuEntry {
    pub(super) fn new(label: &str, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            shortcut: "",
            icon: None,
            selected: false,
            disabled: false,
        }
    }
}

pub(super) fn shading_icon(shading: Shading) -> ds::Icon {
    match shading {
        Shading::Shaded => ds::Icon::Cube,
        Shading::Lit => ds::Icon::Light,
        Shading::Fullbright => ds::Icon::Contrast,
        Shading::Wireframe => ds::Icon::Edge,
    }
}
