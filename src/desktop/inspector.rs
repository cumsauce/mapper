//! Inspector fields: identity, transform controls, numeric and entity fields.

use super::*;

pub(super) fn refresh_selection(
    mut commands: Commands,
    mut rows: Query<(&SceneRow, &mut ds::Ui)>,
    mut inspectors: Query<(Entity, &mut SelectionInspector)>,
    view: Res<View>,
    theme: Res<Theme>,
    session: Res<Session>,
    network: Option<Res<Network>>,
) {
    let Ok((container, mut inspector)) = inspectors.single_mut() else {
        return;
    };
    if inspector.rendered.as_ref() == Some(&view.selected) {
        return;
    }
    let Ok(workspace) = session.0.lock() else {
        return;
    };
    inspector.rendered = Some(view.selected.clone());
    for (row, mut ui) in &mut rows {
        let on = selection::chosen(&view).contains(&row.0);
        if ui.on != on {
            ui.on = on;
        }
    }
    let project = &workspace.editor.project;
    commands
        .entity(container)
        .despawn_children()
        .with_children(|content| {
            // A draft takes the inspector only while it has fields to set.
            if let Some(entity) = view
                .pending_entity
                .as_ref()
                .filter(|entity| !entity.components.is_empty())
            {
                text(content, format!("Place {}", entity.name), 14., theme.fg);
                model_row(content, &theme, entity);
                entity_fields(content, &theme, entity, project.definitions.as_ref(), true);
            } else if selection::chosen(&view).len() > 1 {
                let count = selection::chosen(&view).len();
                text(content, format!("{count} objects selected"), 14., theme.fg);
            } else if let Some(entity) = view
                .selected
                .as_ref()
                .and_then(|id| project.entities.get(id))
            {
                inspector_identity(
                    content,
                    &theme,
                    entity,
                    network.as_ref().is_none_or(|network| network.0.is_host()),
                );
                content.spawn(ds::divider(false));
                text(content, "PROPERTIES", 11., ds::DIM);
                controls(content, &theme, entity);
                cuts::section(content, project, entity);
                materials::section(content, &theme, &view, entity, workspace.root().ok());
                entity_fields(content, &theme, entity, project.definitions.as_ref(), false);
                if let Some(run) = runs::owner(project, &entity.id) {
                    runs::section(content, &theme, &view, workspace.root().ok(), run);
                }
                plugins::buttons(
                    content,
                    &theme,
                    &view,
                    mapper::plugin::Place::Inspector,
                    Some(entity),
                );
            } else {
                text(content, "Select an object", 13., theme.dim);
            }
        });
}

/// The mouse wheel over the Inspector scrolls it, as `scroll_sidebar` does
/// the outline.
pub(super) fn scroll_inspector(
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    mut panels: Query<(&mut ScrollPosition, &ComputedNode), With<InspectorPanel>>,
    mut view: ResMut<View>,
) {
    let (Ok(window), Ok((mut position, node))) = (window.single(), panels.single_mut()) else {
        return;
    };
    let over = window
        .cursor_position()
        .is_some_and(|cursor| cursor.x > window.width() - INSPECTOR - 12. && cursor.y > HEADER);
    if scroll.delta.y == 0. || !over {
        return;
    }
    let step = match scroll.unit {
        MouseScrollUnit::Line => 30.,
        MouseScrollUnit::Pixel => 1.,
    };
    let end = (node.content_size.y - node.size.y).max(0.) * node.inverse_scale_factor;
    view.inspector_scroll = (position.y - scroll.delta.y * step).clamp(0., end);
    position.y = view.inspector_scroll;
}

pub(super) fn entity_fields(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    entity: &MapEntity,
    definitions: Option<&mapper::definitions::Definitions>,
    draft: bool,
) {
    let Some(definitions) = definitions else {
        return;
    };
    for (component, value) in &entity.components {
        let Some(definition) = definitions.components.get(component) else {
            continue;
        };
        text(parent, component, 14., theme.fg);
        for (field, info) in &definition.fields {
            text(
                parent,
                format!("{} · {}", info.label, info.field_type),
                12.,
                theme.dim,
            );
            let value = value
                .get(field)
                .or(info.default.as_ref())
                .cloned()
                .unwrap_or(serde_json::Value::Null);
            if info.field_type == "bool" {
                let current = value.as_bool().unwrap_or(false);
                button(
                    parent,
                    theme,
                    if current { "On" } else { "Off" },
                    Action::ToggleField {
                        component: component.clone(),
                        field: field.clone(),
                        draft,
                        value: !current,
                    },
                    current,
                );
                continue;
            }
            let initial = match value {
                serde_json::Value::String(v) => v,
                value => value.to_string(),
            };
            parent.spawn((
                EntityField {
                    component: component.clone(),
                    field: field.clone(),
                    ty: info.field_type.clone(),
                    draft,
                },
                ds::text_field(),
                EditableText::new(initial),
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
        }
    }
}

pub(super) fn commit_entity_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&EntityField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some(focused) = focus.get() else { return };
    let Ok((field, input)) = inputs.get(focused) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let value = if matches!(field.ty.as_str(), "string" | "ref") {
        serde_json::Value::String(input.value().to_string())
    } else {
        match serde_json::from_str(&input.value().to_string()) {
            Ok(value) => value,
            Err(error) => {
                view.status = format!("Invalid value: {error}");
                view.ui_generation = None;
                return;
            }
        }
    };
    if matches!(field.ty.as_str(), "f32" | "i32" | "u32") && !value.is_number() {
        view.status = "Enter a numeric value".into();
        view.ui_generation = None;
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    let mut entity = if field.draft {
        view.pending_entity.clone()
    } else {
        view.selected
            .as_ref()
            .and_then(|id| workspace.editor.project.entities.get(id))
            .cloned()
    };
    let Some(mut entity) = entity.take() else {
        return;
    };
    let Some(fields) = entity
        .components
        .get_mut(&field.component)
        .and_then(serde_json::Value::as_object_mut)
    else {
        return;
    };
    fields.insert(field.field.clone(), value);
    if let Some(definitions) = &workspace.editor.project.definitions {
        if let Err(error) = definitions.validate_components(&entity.components) {
            view.status = error;
            view.ui_generation = None;
            return;
        }
    }
    if field.draft {
        view.pending_entity = Some(entity);
    } else if let Err(error) = workspace.edit(
        "You".into(),
        format!("Edited {}", entity.name),
        vec![Command::Put { entity }],
    ) {
        view.status = error;
    }
    focus.clear();
    view.ui_generation = None;
}

pub(super) fn inspector_identity(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    entity: &MapEntity,
    can_edit_modeler: bool,
) {
    parent
        .spawn(Node {
            align_items: AlignItems::Center,
            column_gap: px(ds::GAP),
            ..default()
        })
        .with_children(|row| {
            row.spawn((
                Node {
                    width: px(34),
                    height: px(34),
                    flex_shrink: 0.,
                    align_items: AlignItems::Center,
                    justify_content: JustifyContent::Center,
                    border_radius: BorderRadius::all(px(ds::RADIUS)),
                    ..default()
                },
                BackgroundColor(ds::ACCENT_SOFT),
            ))
            .with_children(|badge| {
                badge.spawn(PendingIcon(ds::Icon::Diamond));
            });
            row.spawn(Node {
                flex_grow: 1.,
                min_width: px(0),
                ..column()
            })
            .with_children(|label| {
                text(label, &entity.name, 14., theme.fg);
                if let EntityKind::LinkedProp { asset, .. } = &entity.kind {
                    if let Some(stem) = asset.file_stem() {
                        text(
                            label,
                            stem.to_string_lossy().replace(['-', '_'], " "),
                            11.,
                            theme.dim,
                        );
                    }
                }
            });
            if let EntityKind::LinkedProp { source, .. } = &entity.kind {
                if can_edit_modeler {
                    if source.is_some() {
                        button(row, theme, "Edit in Modeler", Action::EditInModeler, false);
                    } else {
                        button(row, theme, "Link Modeler source", Action::LinkSource, false);
                    }
                }
            }
        });
}

pub(super) fn controls(inspector: &mut ChildSpawnerCommands, theme: &Theme, entity: &MapEntity) {
    for (label, property, values, step) in [
        (
            "Position",
            AxisProperty::Position,
            entity.transform.translation,
            0.5,
        ),
        (
            "Rotation (°)",
            AxisProperty::Rotation,
            entity.transform.rotation.map(f32::to_degrees),
            15.,
        ),
        ("Scale", AxisProperty::Scale, entity.transform.scale, 0.1),
    ] {
        control_row(inspector, theme, label, property, values, step);
    }
    match &entity.kind {
        EntityKind::Brush {
            size, operation, ..
        } => {
            control_row(
                inspector,
                theme,
                "Dimensions",
                AxisProperty::Size,
                *size,
                0.5,
            );
            text(inspector, "Operation", 13., theme.dim);
            for (label, value) in [
                ("Add", BrushOperation::Add),
                ("Cut", BrushOperation::Subtract),
            ] {
                let action = Action::SetBrushOperation(value);
                button(inspector, theme, label, action, *operation == value);
            }
        }
        EntityKind::Marker { .. } | EntityKind::LinkedProp { .. } => {
            model_row(inspector, theme, entity)
        }
        EntityKind::Light {
            light_type,
            intensity,
            ..
        } => {
            let unit = if *light_type == LightType::Directional {
                "lx"
            } else {
                "lm"
            };
            text(
                inspector,
                format!("Intensity {intensity:.0} {unit}"),
                13.,
                theme.dim,
            );
            button(
                inspector,
                theme,
                "Brighter",
                Action::Adjust(AxisProperty::Light, 0, 150.),
                false,
            );
            button(
                inspector,
                theme,
                "Dimmer",
                Action::Adjust(AxisProperty::Light, 0, -150.),
                false,
            );
        }
        _ => {}
    }
}

pub(super) fn model_row(inspector: &mut ChildSpawnerCommands, theme: &Theme, entity: &MapEntity) {
    let name = match &entity.kind {
        EntityKind::LinkedProp { asset, .. } => asset.file_stem().map(|s| s.to_string_lossy()),
        EntityKind::Marker { .. } => None,
        _ => return,
    };
    text(inspector, "Model", 13., theme.dim);
    button(
        inspector,
        theme,
        name.unwrap_or("Choose…".into()),
        Action::AssignModel,
        false,
    );
}

pub(super) fn control_row(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    name: &str,
    property: AxisProperty,
    values: [f32; 3],
    _step: f32,
) {
    text(parent, name, 12., theme.dim);
    parent
        .spawn(Node {
            width: percent(100),
            column_gap: px(5),
            ..default()
        })
        .with_children(|row| {
            let colors = [
                Color::srgb(0.9, 0.55, 0.54),
                Color::srgb(0.55, 0.8, 0.61),
                Color::srgb(0.55, 0.71, 0.94),
            ];
            for (axis, value) in values.into_iter().enumerate() {
                number_field(
                    row,
                    theme,
                    (["X", "Y", "Z"][axis], colors[axis]),
                    value,
                    NumericField { property, axis },
                );
            }
        });
}

/// A numeric field: a framed, right-aligned editor after a short label
/// (empty for none). `marker` goes on the editor.
pub(super) fn number_field(
    parent: &mut ChildSpawnerCommands,
    theme: &Theme,
    (label, label_color): (&str, Color),
    value: f32,
    marker: impl Bundle,
) {
    parent
        .spawn((
            Node {
                flex_grow: 1.,
                flex_basis: px(0),
                min_width: px(0),
                height: px(27),
                align_items: AlignItems::Center,
                padding: UiRect::horizontal(px(6)),
                border: UiRect::all(px(1)),
                border_radius: BorderRadius::all(px(ds::RADIUS)),
                ..default()
            },
            ds::text_frame(),
            BorderColor::all(ds::LINE),
        ))
        .with_children(|field| {
            if !label.is_empty() {
                field.spawn((
                    Text::new(label),
                    SharedText,
                    TextFont {
                        font_size: FontSize::Px(11.),
                        ..default()
                    },
                    TextColor(label_color),
                    Pickable::IGNORE,
                ));
            }
            field.spawn((
                marker,
                ds::text_field(),
                EditableText::new(format!("{value:.2}")),
                SharedText,
                TextLayout::no_wrap().with_justify(bevy::text::Justify::Right),
                TextFont {
                    font_size: FontSize::Px(11.),
                    ..default()
                },
                TextColor(theme.fg),
                Node {
                    flex_grow: 1.,
                    flex_basis: px(0),
                    min_width: px(0),
                    padding: UiRect::left(px(3)),
                    ..default()
                },
            ));
        });
}

pub(super) fn commit_numeric_field(
    keys: Res<ButtonInput<KeyCode>>,
    mut focus: ResMut<InputFocus>,
    inputs: Query<(&NumericField, &EditableText)>,
    session: Res<Session>,
    mut view: ResMut<View>,
) {
    let Some((field, input)) = focus.get().and_then(|id| inputs.get(id).ok()) else {
        return;
    };
    if !keys.any_just_pressed([KeyCode::Enter, KeyCode::NumpadEnter]) {
        return;
    }
    let Ok(value) = input.value().to_string().trim().parse::<f32>() else {
        view.status = "Enter a number".into();
        return;
    };
    if !value.is_finite()
        || (matches!(field.property, AxisProperty::Scale | AxisProperty::Size) && value <= 0.)
    {
        view.status = "Enter a finite positive value".into();
        return;
    }
    let Ok(mut workspace) = session.0.lock() else {
        return;
    };
    if let Some(mut entity) = view
        .selected
        .as_ref()
        .and_then(|id| workspace.editor.project.entities.get(id))
        .cloned()
    {
        match field.property {
            AxisProperty::Position => entity.transform.translation[field.axis] = value,
            AxisProperty::Rotation => entity.transform.rotation[field.axis] = value.to_radians(),
            AxisProperty::Scale => entity.transform.scale[field.axis] = value,
            AxisProperty::Size => {
                if let EntityKind::Brush { size, .. } = &mut entity.kind {
                    size[field.axis] = value;
                }
            }
            _ => {}
        }
        let description = format!("Edited {}", entity.name);
        let project = &workspace.editor.project;
        let commands = match project.entities.get(&entity.id) {
            Some(before) => selection::carried(project, before, entity),
            None => vec![entity],
        }
        .into_iter()
        .map(|entity| Command::Put { entity })
        .collect();
        if let Err(error) = workspace.edit("You".into(), description, commands) {
            view.status = error;
        }
    }
    focus.clear();
    view.ui_generation = None;
}

pub(super) fn adjust(entity: &mut MapEntity, property: AxisProperty, axis: usize, delta: f32) {
    match property {
        AxisProperty::Position => entity.transform.translation[axis] += delta,
        AxisProperty::Rotation => entity.transform.rotation[axis] += delta.to_radians(),
        AxisProperty::Scale => {
            entity.transform.scale[axis] = (entity.transform.scale[axis] + delta).max(0.1)
        }
        AxisProperty::Size => {
            if let EntityKind::Brush { size, .. } = &mut entity.kind {
                size[axis] = (size[axis] + delta).max(0.5);
            }
        }
        AxisProperty::Light => {
            if let EntityKind::Light { intensity, .. } = &mut entity.kind {
                // Steps grow with the light, so sunlight is adjustable too.
                *intensity = (*intensity + delta * (*intensity / 750.).max(1.)).max(0.);
            }
        }
    }
}
