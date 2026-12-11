//! Moving the camera through the view, and dragging the window by its titlebar.
use super::*;

#[test]
fn perspective_is_default_and_forward_moves_the_camera() {
    let mut camera = courtyard_camera();
    let start = camera.translation;
    let forward = *camera.forward();
    let mut projection = View::default().camera_mode.projection();
    assert!(matches!(&projection, Projection::Perspective(_)));
    navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25, SCROLL_SPEED);
    assert!((camera.translation - start - forward * 1.5).length() < 1e-5);
    navigate_camera(&mut camera, &mut projection, Vec3::Z, -0.25, SCROLL_SPEED);
    assert!((camera.translation - start).length() < 1e-5);
}

#[test]
fn orthographic_fly_forward_zooms_and_pan_stays_in_the_view_plane() {
    let mut camera = courtyard_camera();
    let start = camera.translation;
    let mut projection = Projection::Orthographic(courtyard_orthographic_projection());
    navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25, SCROLL_SPEED);
    assert!((camera.translation - start).length() < 1e-5);
    assert!(matches!(&projection, Projection::Orthographic(ortho) if ortho.scale < 1.));
    navigate_camera(&mut camera, &mut projection, -Vec3::Z, 0.25, SCROLL_SPEED);
    assert!((camera.translation - start).length() < 1e-5);
    assert!(
        matches!(&projection, Projection::Orthographic(ortho) if (ortho.scale - 1.).abs() < 1e-5)
    );
    navigate_camera(
        &mut camera,
        &mut projection,
        Vec3::new(1., 1., 0.),
        0.25,
        SCROLL_SPEED,
    );
    let movement = camera.translation - start;
    assert!(movement.length() > 1.);
    assert!(movement.dot(*camera.forward()).abs() < 1e-5);
}

#[test]
fn orthographic_depth_includes_geometry_on_both_sides_of_camera() {
    use bevy::camera::CameraProjection;
    let projection = courtyard_orthographic_projection();
    let clip = projection.get_clip_from_view();
    for z in [-500., -1., 0., 1., 500.] {
        let p = clip * Vec4::new(0., 0., z, 1.);
        let depth = p.z / p.w;
        assert!((0.0..=1.0).contains(&depth), "z={z}, depth={depth}");
    }
}

#[test]
fn agent_follow_frames_a_target_without_changing_camera_orientation() {
    let mut camera = Transform::from_xyz(0., 0., 20.);
    let target = Vec3::new(4., 2., -3.);
    focus_agent_selection(&mut camera, target);
    assert_eq!(camera.rotation, Quat::IDENTITY);
    assert_eq!(camera.translation, target + 12. * Vec3::Z);
}

#[cfg(target_os = "macos")]
#[test]
fn titlebar_drag_only_starts_on_blank_header() {
    let mut app = App::new();
    app.init_resource::<ButtonInput<MouseButton>>()
        .add_systems(Update, drag_titlebar);
    let mut window = Window::default();
    window.set_cursor_position(Some(Vec2::new(300., 20.)));
    let window_id = app.world_mut().spawn((window, PrimaryWindow)).id();
    let region = app
        .world_mut()
        .spawn((TitlebarDragRegion, Hovered(true)))
        .id();
    app.world_mut()
        .resource_mut::<ButtonInput<MouseButton>>()
        .press(MouseButton::Left);
    app.update();
    assert!(
        app.world_mut()
            .get_mut::<Window>(window_id)
            .is_some_and(|mut w| w.internal.take_move_request())
    );
    app.world_mut().entity_mut(region).insert(Hovered(false));
    app.world_mut().spawn((Button, Hovered(true)));
    app.update();
    assert!(
        app.world_mut()
            .get_mut::<Window>(window_id)
            .is_some_and(|mut w| !w.internal.take_move_request())
    );
    app.world_mut().entity_mut(region).insert(Hovered(true));
    let Some(mut window) = app.world_mut().get_mut::<Window>(window_id) else {
        panic!("missing window")
    };
    window.set_cursor_position(Some(Vec2::new(300., HEADER + 10.)));
    app.update();
    assert!(
        app.world_mut()
            .get_mut::<Window>(window_id)
            .is_some_and(|mut w| !w.internal.take_move_request())
    );
}
