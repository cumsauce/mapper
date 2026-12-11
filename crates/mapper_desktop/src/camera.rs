//! The viewport camera, following and presence.

use super::*;

pub(super) fn camera(
    time: Res<Time>,
    keys: Res<ButtonInput<KeyCode>>,
    mouse: Res<ButtonInput<MouseButton>>,
    motion: Res<AccumulatedMouseMotion>,
    scroll: Res<AccumulatedMouseScroll>,
    window: Query<&Window, With<PrimaryWindow>>,
    focus: Res<InputFocus>,
    editors: Query<(), With<EditableText>>,
    mut view: ResMut<View>,
    mut cameras: Query<(&mut Transform, &mut Projection), With<Camera3d>>,
    hovered: Option<Res<bevy::picking::hover::HoverMap>>,
    prefs: Res<prefs::Prefs>,
    nodes: Query<(), With<ComputedNode>>,
) {
    // The wheel over a panel, flyout or menu scrolls that, not the view.
    let over_ui = hovered
        .iter()
        .flat_map(|map| map.values())
        .flat_map(|hits| hits.keys())
        .any(|hit| nodes.contains(*hit));
    if focus.get().is_some_and(|entity| editors.contains(entity)) {
        return;
    }
    let Ok((mut camera, mut projection)) = cameras.single_mut() else {
        return;
    };
    if view.reset_camera {
        *camera = courtyard_camera();
        *projection = view.camera_mode.projection();
        view.reset_camera = false;
    } else if !view.camera_mode.matches(&projection) {
        *projection = view.camera_mode.projection();
    }
    if scroll.delta.y != 0.
        && !over_ui
        && window.single().is_ok_and(|window| {
            window.cursor_position().is_some_and(|cursor| {
                cursor.x > OUTLINE + 12.
                    && cursor.x < window.width() - INSPECTOR - 12.
                    && cursor.y > HEADER + 50.
            })
        })
    {
        let rate = match scroll.unit {
            MouseScrollUnit::Line => 0.09,
            MouseScrollUnit::Pixel => 0.002,
        };
        navigate_camera(
            &mut camera,
            &mut projection,
            Vec3::Z,
            scroll.delta.y * rate,
            SCROLL_SPEED,
        );
    }
    if mouse.pressed(MouseButton::Right) && view.brush.is_none() {
        let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        camera.rotation = Quat::from_euler(
            EulerRot::YXZ,
            yaw - motion.delta.x * prefs.camera.look,
            (pitch - motion.delta.y * prefs.camera.look).clamp(-1.55, 1.55),
            0.,
        );
    }
    let amount = |positive, negative| {
        f32::from(u8::from(keys.pressed(positive))) - f32::from(u8::from(keys.pressed(negative)))
    };
    let input = Vec3::new(
        amount(KeyCode::KeyD, KeyCode::KeyA),
        amount(KeyCode::KeyE, KeyCode::KeyQ),
        amount(KeyCode::KeyW, KeyCode::KeyS),
    );
    let sprint = if keys.pressed(KeyCode::ShiftLeft) || keys.pressed(KeyCode::ShiftRight) {
        prefs.camera.sprint
    } else {
        1.
    };
    navigate_camera(
        &mut camera,
        &mut projection,
        input,
        time.delta_secs() * sprint,
        prefs.camera.speed,
    );
}

/// Meters a scroll step's worth moves the camera, whatever it flies at.
pub(super) const SCROLL_SPEED: f32 = 6.;

fn zoom_orthographic(projection: &mut OrthographicProjection, amount: f32) {
    if amount != 0. {
        projection.scale = (projection.scale * (-amount).exp()).clamp(0.18, 5.);
    }
}

pub(super) fn navigate_camera(
    camera: &mut Transform,
    projection: &mut Projection,
    input: Vec3,
    seconds: f32,
    // Meters a second.
    speed: f32,
) {
    let horizontal = *camera.right() * input.x;
    let displacement = match projection {
        Projection::Orthographic(ortho) => {
            zoom_orthographic(ortho, input.z * seconds);
            (horizontal + *camera.up() * input.y).normalize_or_zero() * ortho.scale
        }
        _ => (horizontal + Vec3::Y * input.y + *camera.forward() * input.z).normalize_or_zero(),
    };
    camera.translation += displacement * speed * seconds;
}

pub(super) fn sync_presence(
    network: Option<Res<Network>>,
    session: Res<Session>,
    time: Res<Time>,
    mut elapsed: Local<f32>,
    mut previous: Local<Option<mapper_network::Presence>>,
    mut view: ResMut<View>,
    mut cameras: Query<&mut Transform, With<Camera3d>>,
) {
    let Some(network) = network else { return };
    *elapsed += time.delta_secs();
    if *elapsed < 0.2 {
        return;
    }
    *elapsed = 0.;
    let participants = network.0.participants();
    let roster_changed = participants.len() != view.participants.len()
        || participants.iter().zip(&view.participants).any(|(a, b)| {
            a.id != b.id || a.name != b.name || a.agent != b.agent || a.suggest != b.suggest
        });
    if roster_changed {
        view.ui_generation = None;
    }
    view.participants = participants;
    if let Ok(mut camera) = cameras.single_mut() {
        if let Some(participant) = view
            .follow
            .as_ref()
            .and_then(|id| view.participants.iter().find(|p| &p.id == id))
            .filter(|_| view.drag.is_none() && view.brush.is_none())
        {
            if let Some(other) = &participant.presence.camera {
                camera.translation = Vec3::from_array(other.position);
                camera.rotation = Quat::from_euler(EulerRot::YXZ, other.yaw, other.pitch, 0.);
            } else {
                let location = participant
                    .presence
                    .preview
                    .as_ref()
                    .map(|preview| preview.transform.translation)
                    .or_else(|| {
                        let workspace = session.0.lock().ok()?;
                        participant.presence.selected.iter().find_map(|id| {
                            workspace
                                .editor
                                .project
                                .entities
                                .get(id)
                                .filter(|entity| !entity.hidden)
                                .map(|entity| entity.transform.translation)
                        })
                    });
                if let Some(location) = location {
                    focus_agent_selection(&mut camera, Vec3::from_array(location));
                }
            }
        }
        let (yaw, pitch, _) = camera.rotation.to_euler(EulerRot::YXZ);
        let presence = mapper_network::Presence {
            selected: view.selected.iter().cloned().collect(),
            camera: Some(mapper_network::CameraPresence {
                position: camera.translation.to_array(),
                yaw,
                pitch,
            }),
            preview: view.drag.as_ref().map(|drag| {
                let mut entity = drag.entity.clone();
                if drag.mode == 0 {
                    entity.transform.translation =
                        (Vec3::from_array(entity.transform.translation) + drag.offset).to_array();
                } else if drag.mode == 1 {
                    entity.transform.rotation[drag.axis] += drag.value;
                } else {
                    entity.transform.scale[drag.axis] =
                        (entity.transform.scale[drag.axis] + drag.value).max(0.1);
                }
                entity
            }),
            action: None,
        };
        if previous.as_ref() != Some(&presence) {
            network.0.publish(presence.clone());
            *previous = Some(presence);
        }
    }
}

pub(super) fn focus_agent_selection(camera: &mut Transform, target: Vec3) {
    // Keep the local viewing angle so stepping through an agent's selections
    // does not spin the user's view around the scene.
    let distance = (camera.translation - target).length().clamp(3., 12.);
    camera.translation = target - *camera.forward() * distance;
}
