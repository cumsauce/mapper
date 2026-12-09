//! The editor's dialog and list. They follow `design/mapper-ui.js` in the
//! Modeler repo: title and close on top, content, secondary actions bottom
//! left, the primary bottom right. A warning replaces the row of the control
//! that caused it.
use super::*;

/// A pending question that replaces the header or the footer.
pub struct Ask {
    pub text: String,
    pub cancel: (String, Action),
    pub confirm: (String, Action),
    /// Replace the header (for the close button) instead of the footer.
    pub header: bool,
}

pub struct Shell {
    pub title: String,
    /// Page buttons down the left; the flag is whether it is the open one.
    pub pages: Vec<(String, Action, bool)>,
    /// One shows as a button; more collapse into More.
    pub secondary: Vec<(String, Action)>,
    pub more_open: bool,
    pub more: Action,
    pub primary: (String, Action),
    pub close: Action,
    pub ask: Option<Ask>,
}

fn piece(
    parent: &mut ChildSpawnerCommands,
    kind: ds::Kind,
    label: &str,
    action: Action,
    on: bool,
    icon: Option<ds::Icon>,
    icon_only: bool,
) {
    let mut piece = parent.spawn((
        Button,
        action,
        ds::piece(kind),
        AccessibleLabel(label.into()),
    ));
    piece.insert(ds::Ui::new(kind).on(on));
    if icon_only {
        piece.insert(Node {
            width: px(27),
            height: px(27),
            justify_content: JustifyContent::Center,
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
    });
}

/// A button for a secondary action.
pub fn secondary(parent: &mut ChildSpawnerCommands, label: &str, action: Action) {
    piece(parent, ds::Kind::Button, label, action, false, None, false);
}

fn warning(parent: &mut ChildSpawnerCommands, ask: Ask, header: bool) {
    parent
        .spawn((
            Node {
                padding: UiRect::axes(px(16), px(8)),
                column_gap: px(8),
                min_height: px(44),
                align_items: AlignItems::Center,
                border: if header {
                    UiRect::bottom(px(1))
                } else {
                    UiRect::top(px(1))
                },
                ..default()
            },
            BackgroundColor(Color::srgb(0.23, 0.2, 0.15)),
            BorderColor::all(ds::WARN),
            AccessibleLabel(ask.text.clone()),
        ))
        .with_children(|bar| {
            bar.spawn(Node {
                flex_grow: 1.,
                ..default()
            })
            .with_children(|grow| text(grow, ask.text, 12., ds::FG));
            let (label, action) = ask.confirm;
            let danger = |label: &str| label.to_owned();
            secondary(bar, &ask.cancel.0, ask.cancel.1.clone());
            let mut confirm = bar.spawn(ds::piece(ds::Kind::Button));
            confirm.insert((
                Button,
                action,
                AccessibleLabel(label.clone()),
                BorderColor::all(ds::BAD),
            ));
            confirm.insert(Node {
                border: UiRect::all(px(1)),
                height: px(ds::ROW_H),
                padding: UiRect::horizontal(px(12)),
                align_items: AlignItems::Center,
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            });
            confirm
                .observe(activate)
                .with_children(|row| text(row, danger(&label), 13., ds::BAD));
        });
}

/// Spawns the dialog over the window. `body` fills the page area.
pub fn spawn(
    root: &mut ChildSpawnerCommands,
    shell: Shell,
    body: impl FnOnce(&mut ChildSpawnerCommands),
) {
    root.spawn((
        Node {
            position_type: PositionType::Absolute,
            width: percent(100),
            height: percent(100),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            ..default()
        },
        GlobalZIndex(20),
        Pickable::IGNORE,
    ))
    .with_children(|overlay| {
        // Clicking outside closes, like the X.
        overlay
            .spawn((
                Button,
                shell.close.clone(),
                Node {
                    position_type: PositionType::Absolute,
                    width: percent(100),
                    height: percent(100),
                    ..default()
                },
                BackgroundColor(Color::srgba(0., 0., 0., 0.45)),
                AccessibleLabel("Close".into()),
            ))
            .observe(activate);
        overlay
            .spawn((
                Node {
                    width: px(560),
                    height: px(440),
                    border: UiRect::all(px(1)),
                    border_radius: BorderRadius::all(px(10)),
                    ..column()
                },
                BackgroundColor(ds::PANEL),
                BorderColor::all(ds::FIELD),
                ds::overlay_shadow(),
            ))
            .with_children(|panel| {
                let (top, bottom) = match shell.ask {
                    Some(ask) if ask.header => (Some(ask), None),
                    ask => (None, ask),
                };
                if let Some(ask) = top {
                    warning(panel, ask, true);
                } else {
                    panel
                        .spawn(Node {
                            padding: UiRect::new(px(16), px(8), px(8), px(8)),
                            justify_content: JustifyContent::SpaceBetween,
                            align_items: AlignItems::Center,
                            border: UiRect::bottom(px(1)),
                            min_height: px(44),
                            ..default()
                        })
                        .insert(BorderColor::all(ds::LINE))
                        .with_children(|head| {
                            text(head, &shell.title, 13., ds::FG);
                            piece(
                                head,
                                ds::Kind::IconButton,
                                "Close",
                                shell.close.clone(),
                                false,
                                Some(ds::Icon::X),
                                true,
                            );
                        });
                }
                panel
                    .spawn(Node {
                        flex_grow: 1.,
                        min_height: px(0),
                        flex_direction: FlexDirection::Row,
                        ..default()
                    })
                    .with_children(|middle| {
                        if shell.pages.len() > 1 {
                            middle
                                .spawn((
                                    Node {
                                        width: px(120),
                                        padding: UiRect::all(px(10)),
                                        row_gap: px(2),
                                        border: UiRect::right(px(1)),
                                        ..column()
                                    },
                                    BorderColor::all(ds::LINE),
                                ))
                                .with_children(|nav| {
                                    for (label, action, on) in shell.pages {
                                        piece(nav, ds::Kind::Row, &label, action, on, None, false);
                                    }
                                });
                        }
                        middle
                            .spawn(Node {
                                flex_grow: 1.,
                                padding: UiRect::axes(px(16), px(14)),
                                row_gap: px(10),
                                overflow: Overflow::scroll_y(),
                                ..column()
                            })
                            .with_children(body);
                    });
                if let Some(ask) = bottom {
                    warning(panel, ask, false);
                } else {
                    panel
                        .spawn((
                            Node {
                                padding: UiRect::axes(px(16), px(10)),
                                column_gap: px(8),
                                align_items: AlignItems::Center,
                                border: UiRect::top(px(1)),
                                ..default()
                            },
                            BorderColor::all(ds::LINE),
                        ))
                        .with_children(|foot| {
                            match shell.secondary.len() {
                                0 => {}
                                1 => {
                                    let (label, action) = &shell.secondary[0];
                                    secondary(foot, label, action.clone());
                                }
                                _ => {
                                    foot.spawn(column()).with_children(|anchor| {
                                        piece(
                                            anchor,
                                            ds::Kind::Button,
                                            "More",
                                            shell.more.clone(),
                                            shell.more_open,
                                            Some(ds::Icon::Chevron),
                                            false,
                                        );
                                        if shell.more_open {
                                            more_menu(anchor, &shell.secondary);
                                        }
                                    });
                                }
                            }
                            foot.spawn(Node {
                                flex_grow: 1.,
                                ..default()
                            });
                            let (label, action) = shell.primary;
                            piece(foot, ds::Kind::Primary, &label, action, false, None, false);
                        });
                }
            });
    });
}

/// The More menu, opening upward from the footer.
fn more_menu(anchor: &mut ChildSpawnerCommands, items: &[(String, Action)]) {
    anchor
        .spawn((
            Node {
                position_type: PositionType::Absolute,
                bottom: px(ds::ROW_H + 6.),
                left: px(0),
                min_width: px(170),
                padding: UiRect::all(px(4)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                ..column()
            },
            BackgroundColor(ds::RAISE),
            BorderColor::all(ds::FIELD),
            ds::overlay_shadow(),
            GlobalZIndex(22),
        ))
        .with_children(|menu| {
            for (label, action) in items {
                piece(
                    menu,
                    ds::Kind::Row,
                    label,
                    action.clone(),
                    false,
                    None,
                    false,
                );
            }
        });
}

pub struct Row {
    pub label: String,
    pub meta: String,
    pub selected: bool,
    pub select: Action,
    /// A picture before the label: the file to show, or nothing for the
    /// generic glyph. `None` leaves the row without one.
    pub icon: Option<Option<super::plugin_icon::Source>>,
    /// A checkbox, and what toggling it does.
    pub check: Option<(bool, Action)>,
}

/// A scrollable list, with an add and a remove button under it when `add` is
/// given.
pub fn list(
    parent: &mut ChildSpawnerCommands,
    rows: Vec<Row>,
    empty: &str,
    add: Option<Action>,
    remove: Option<Action>,
) {
    parent
        .spawn((
            Node {
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(6)),
                overflow: Overflow::clip(),
                ..column()
            },
            BorderColor::all(ds::FIELD),
            BackgroundColor(ds::OVERLAY),
        ))
        .with_children(|list| {
            list.spawn(Node {
                max_height: px(190),
                overflow: Overflow::scroll_y(),
                ..column()
            })
            .with_children(|rows_node| {
                if rows.is_empty() {
                    rows_node
                        .spawn(Node {
                            padding: UiRect::all(px(12)),
                            ..default()
                        })
                        .with_children(|n| text(n, empty, 12., ds::DIM));
                }
                for row in rows {
                    rows_node
                        .spawn(ds::piece(ds::Kind::Row))
                        .insert((
                            Button,
                            row.select.clone(),
                            AccessibleLabel(row.label.clone()),
                        ))
                        .insert(ds::Ui::new(ds::Kind::Row).on(row.selected))
                        .observe(activate)
                        .with_children(|line| {
                            if let Some((on, action)) = row.check {
                                checkbox(line, on, action, &row.label);
                            }
                            if let Some(file) = row.icon {
                                super::plugin_icon::spawn(line, file, 20.);
                            }
                            text(line, &row.label, 12., ds::FG);
                            line.spawn(Node {
                                flex_grow: 1.,
                                ..default()
                            });
                            text(line, row.meta, 11., ds::FAINT);
                        });
                }
            });
            let Some(add) = add else {
                return;
            };
            list.spawn((
                Node {
                    column_gap: px(4),
                    padding: UiRect::all(px(4)),
                    border: UiRect::top(px(1)),
                    ..default()
                },
                BorderColor::all(ds::FIELD),
            ))
            .with_children(|tools| {
                piece(
                    tools,
                    ds::Kind::Button,
                    "Add",
                    add,
                    false,
                    Some(ds::Icon::Plus),
                    true,
                );
                // There is no minus icon, so a dash is drawn as text.
                let mut dash = tools.spawn(ds::piece(ds::Kind::Button));
                dash.insert((
                    AccessibleLabel("Remove".into()),
                    Node {
                        width: px(27),
                        height: px(27),
                        justify_content: JustifyContent::Center,
                        align_items: AlignItems::Center,
                        border_radius: BorderRadius::all(px(ds::RADIUS)),
                        ..default()
                    },
                ));
                let enabled = remove.is_some();
                dash.insert(ds::Ui {
                    disabled: !enabled,
                    ..ds::Ui::new(ds::Kind::Button)
                });
                if let Some(action) = remove {
                    dash.insert((Button, action)).observe(activate);
                }
                dash.with_children(|n| text(n, "−", 14., if enabled { ds::FG } else { ds::FAINT }));
            });
        });
}

fn checkbox(parent: &mut ChildSpawnerCommands, on: bool, action: Action, label: &str) {
    let mut box_ = parent.spawn((
        Button,
        action,
        AccessibleLabel(format!("Use {label}")),
        Node {
            width: px(16),
            height: px(16),
            justify_content: JustifyContent::Center,
            align_items: AlignItems::Center,
            border: UiRect::all(px(1)),
            border_radius: BorderRadius::all(px(3)),
            ..default()
        },
        BackgroundColor(if on { ds::ACCENT } else { ds::FIELD }),
        BorderColor::all(if on { ds::ACCENT } else { ds::FAINT }),
    ));
    box_.observe(activate);
    if on {
        box_.with_children(|n| {
            n.spawn((PendingIcon(ds::Icon::Check), ds::Ink::Fixed));
        });
    }
}

/// A label with its control on the right.
pub fn field(parent: &mut ChildSpawnerCommands, label: &str, control: impl Bundle) {
    parent
        .spawn(Node {
            justify_content: JustifyContent::SpaceBetween,
            align_items: AlignItems::Center,
            column_gap: px(10),
            ..default()
        })
        .with_children(|row| {
            text(row, label, 12., ds::FG);
            row.spawn(control);
        });
}
