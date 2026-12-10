//! Shared widgets of the window: text and tooltips.

use super::*;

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

/// The name shown beside a tool button after a short hover. A press hides
/// it until the pointer leaves the button.
#[derive(Component)]
pub(super) struct Tooltip {
    pub(super) label: String,
    hovered_for: f32,
    pressed: bool,
    pub(super) popup: Option<Entity>,
}

impl Tooltip {
    pub(super) fn new(label: String) -> Self {
        Self {
            label,
            hovered_for: 0.,
            pressed: false,
            popup: None,
        }
    }
}

pub(super) fn tooltips(
    mut commands: Commands,
    time: Res<Time>,
    mouse: Res<ButtonInput<MouseButton>>,
    mut buttons: Query<(Entity, &Hovered, &mut Tooltip)>,
) {
    let pressed = mouse.get_just_pressed().next().is_some();
    for (button, hovered, mut tooltip) in &mut buttons {
        tooltip.pressed |= hovered.0 && pressed;
        if !hovered.0 || tooltip.pressed {
            if !hovered.0 {
                tooltip.pressed = false;
            }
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
