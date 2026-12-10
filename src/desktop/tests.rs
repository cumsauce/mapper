use super::*;
#[test]
fn dropping_a_row_moves_the_selection_or_just_that_row() {
    let mut project = mapper::Project::new("t");
    for (id, group) in [("a", None), ("b", None), ("c", Some("Props"))] {
        let kind = mapper::EntityKind::Marker {
            category: "spawn".into(),
        };
        let mut entity = mapper::Entity::new(id, id, kind);
        entity.group = group.map(str::to_owned);
        project.entities.insert(id.into(), entity);
    }
    let view = super::View {
        selected: Some("a".into()),
        ..Default::default()
    };
    assert_eq!(super::regroup(&view, &project, "a", Some("Props")).len(), 1);
    assert_eq!(super::regroup(&view, &project, "c", None).len(), 1);
    assert!(super::regroup(&view, &project, "c", Some("Props")).is_empty());
}

#[test]
fn added_sun_is_daylight_under_an_atmosphere() {
    let world = mapper::World {
        atmosphere: Some(Default::default()),
        ..Default::default()
    };
    let sun = super::new_sun(&world).unwrap();
    assert!(super::is_daylight_sun(&sun, lux::RAW_SUNLIGHT));
    for planet in [
        mapper::Planet::Earth,
        mapper::Planet::HazyEarth,
        mapper::Planet::Mars,
        mapper::Planet::Venus,
        mapper::Planet::Titan,
    ] {
        assert!(!super::medium(planet).terms.is_empty());
    }
    assert!(matches!(
        sun.kind,
        mapper::EntityKind::Light {
            light_type: mapper::LightType::Directional,
            intensity: 130_000.,
            ..
        }
    ));
}
#[test]
fn mars_needs_no_texture() {
    use bevy::light::atmosphere::PhaseFunction;
    assert!(
        super::mars_medium()
            .terms
            .iter()
            .all(|term| !matches!(term.phase, PhaseFunction::ChromaticTexture(_)))
    );
}

#[test]
fn selecting_an_object_keeps_the_workbench_and_outline_entities() {
    let mut app = App::new();
    let Ok(workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let mut workspace = workspace;
    let object = MapEntity::new(
        "marker",
        "Spawn",
        EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    assert!(
        workspace
            .edit(
                "test".into(),
                "add".into(),
                vec![Command::Put { entity: object }]
            )
            .is_ok()
    );
    app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_systems(Update, (rebuild_ui, refresh_selection).chain());
    app.update();

    let world = app.world_mut();
    let mut roots = world.query_filtered::<Entity, With<EditorUi>>();
    let mut rows = world.query_filtered::<Entity, With<SceneRow>>();
    let mut inspectors = world.query_filtered::<Entity, With<SelectionInspector>>();
    let (Ok(root), Ok(row), Ok(inspector)) = (
        roots.single(world),
        rows.single(world),
        inspectors.single(world),
    ) else {
        panic!("workbench entities are missing");
    };
    world.resource_mut::<View>().selected = Some("marker".into());
    app.update();
    let world = app.world();
    assert_eq!(roots.single(world).ok(), Some(root));
    assert_eq!(rows.single(world).ok(), Some(row));
    assert_eq!(inspectors.single(world).ok(), Some(inspector));
    assert!(world.get::<ds::Ui>(row).is_some_and(|ui| ui.on));

    // Opening a menu rebuilds the chrome but keeps the outline's rows.
    let mut view = app.world_mut().resource_mut::<View>();
    view.menu = Some(DesktopMenu::File);
    view.ui_generation = None;
    app.update();
    let world = app.world_mut();
    assert_ne!(roots.single(world).ok(), Some(root));
    assert_eq!(rows.single(world).ok(), Some(row));
    let mut sidebars = world.query_filtered::<&ChildOf, With<Sidebar>>();
    assert!(
        sidebars.single(world).is_ok(),
        "the kept sidebar is placed again"
    );

    // An edit changes what the outline shows, so its rows are new.
    if let Ok(mut workspace) = app.world().resource::<Session>().0.lock() {
        let mut renamed = workspace.editor.project.entities["marker"].clone();
        renamed.name = "Renamed".into();
        assert!(
            workspace
                .edit(
                    "test".into(),
                    "rename".into(),
                    vec![Command::Put { entity: renamed }]
                )
                .is_ok()
        );
    }
    app.update();
    let world = app.world_mut();
    assert!(rows.single(world).is_ok_and(|now| now != row));
}

#[test]
#[ignore = "timing probe"]
fn time_rebuilds_on_hilly_city() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    workspace
        .open(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("examples/hilly-city/hilly-city.map"),
        )
        .expect("open");
    let objects = workspace.editor.project.entities.len();
    let mut app = App::new();
    app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_systems(Update, (rebuild_ui, refresh_selection).chain());
    let t = std::time::Instant::now();
    app.update();
    let first = t.elapsed();
    let mut times = vec![];
    for menu in [DesktopMenu::File, DesktopMenu::View, DesktopMenu::File] {
        let mut view = app.world_mut().resource_mut::<View>();
        view.menu = Some(menu);
        view.ui_generation = None;
        let t = std::time::Instant::now();
        app.update();
        times.push(t.elapsed());
    }
    eprintln!("PROBE {objects} objects: first {first:?}, menu rebuilds {times:?}");
    // An edit: move one object.
    let mut edits = vec![];
    for step in 0..3 {
        if let Ok(mut workspace) = app.world().resource::<Session>().0.lock() {
            let mut moved = workspace
                .editor
                .project
                .entities
                .values()
                .next()
                .cloned()
                .expect("an object");
            moved.transform.translation[0] += 1.0 + step as f32;
            let _ = workspace.edit(
                "test".into(),
                "move".into(),
                vec![Command::Put { entity: moved }],
            );
        }
        let t = std::time::Instant::now();
        app.update();
        edits.push(t.elapsed());
    }
    let project = app
        .world()
        .resource::<Session>()
        .0
        .lock()
        .expect("lock")
        .editor
        .project
        .clone();
    let mut evals = vec![];
    let mut project = project;
    for step in 0..4 {
        if step >= 2 {
            // Move one generator-made object (a road or building) a little.
            if let Some(e) = project
                .entities
                .values_mut()
                .find(|e| matches!(e.kind, EntityKind::Custom { .. }))
            {
                e.transform.translation[1] += 0.01;
            }
        }
        let t = std::time::Instant::now();
        let _ = mapper::geometry::evaluate(&project);
        evals.push(t.elapsed());
    }
    eprintln!("PROBE edit UI rebuilds {edits:?}, evaluate: cold, warm, after-edit x2 {evals:?}");
}

#[test]
#[ignore = "timing probe"]
fn time_scene_edits_on_hilly_city() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    workspace
        .open(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("examples/hilly-city/hilly-city.map"),
        )
        .expect("open");
    let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<materials::TerrainMaterial>>()
        .init_resource::<Assets<materials::LayeredMaterial>>()
        .init_resource::<Assets<Image>>()
        .insert_resource(Session(session.0.clone()))
        .insert_resource(View::default())
        .add_systems(Update, rebuild_scene);
    let t = std::time::Instant::now();
    app.update();
    let first = t.elapsed();
    let count = |app: &mut App| {
        let world = app.world_mut();
        world.query::<&BakedKey>().iter(world).count()
    };
    let draws = count(&mut app);
    let mut edits = vec![];
    for step in 0..3 {
        if let Ok(mut workspace) = session.0.lock() {
            let mut moved = workspace
                .editor
                .project
                .entities
                .values()
                .find(|e| matches!(e.kind, EntityKind::Custom { .. }))
                .cloned()
                .expect("a city object");
            moved.transform.translation[1] += 0.01 * (step + 1) as f32;
            let _ = workspace.edit(
                "test".into(),
                "move".into(),
                vec![Command::Put { entity: moved }],
            );
        }
        let t = std::time::Instant::now();
        app.update();
        edits.push(t.elapsed());
    }
    eprintln!(
        "PROBE scene: {draws} baked draws, first {first:?}, edits {edits:?}, meshes {}",
        app.world().resource::<Assets<Mesh>>().len()
    );
}

#[test]
fn an_edit_keeps_the_draws_of_meshes_it_did_not_change() {
    let brush = |id: &str, x: f32| {
        let mut entity = MapEntity::new(
            id,
            id,
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [1.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        entity.transform.translation = [x, 0.5, 0.];
        entity
    };
    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let added = workspace.edit(
        "test".into(),
        "add".into(),
        vec![
            Command::Put {
                entity: brush("a", 0.),
            },
            Command::Put {
                entity: brush("b", 5.),
            },
        ],
    );
    assert!(added.is_ok());
    let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
    let mut app = App::new();
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<materials::TerrainMaterial>>()
        .init_resource::<Assets<materials::LayeredMaterial>>()
        .init_resource::<Assets<Image>>()
        .insert_resource(Session(session.0.clone()))
        .insert_resource(View::default())
        .add_systems(Update, rebuild_scene);
    app.update();
    let draws = |app: &mut App| {
        let world = app.world_mut();
        let mut q = world.query::<(Entity, &MapDraw, &BakedKey)>();
        q.iter(world)
            .map(|(e, d, _)| (d.0.clone().unwrap_or_default(), e))
            .collect::<std::collections::BTreeMap<_, _>>()
    };
    let before = draws(&mut app);
    assert_eq!(before.len(), 2, "{before:?}");
    if let Ok(mut workspace) = session.0.lock() {
        let moved = workspace.edit(
            "test".into(),
            "move".into(),
            vec![Command::Put {
                entity: brush("b", 7.),
            }],
        );
        assert!(moved.is_ok());
    }
    app.update();
    let after = draws(&mut app);
    assert_eq!(after.len(), 2);
    assert_eq!(
        after.get("a"),
        before.get("a"),
        "the untouched brush keeps its draw"
    );
    assert_ne!(
        after.get("b"),
        before.get("b"),
        "the moved brush is drawn anew"
    );
}

#[test]
fn toggling_linked_visibility_preserves_outline_and_render_entities() {
    let mut app = App::new();
    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let object = MapEntity::new(
        "model",
        "Model",
        EntityKind::LinkedProp {
            asset: PathBuf::from("missing-model.glb"),
            source: None,
        },
    );
    assert!(
        workspace
            .edit(
                "test".into(),
                "add".into(),
                vec![Command::Put { entity: object }]
            )
            .is_ok()
    );
    let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<materials::TerrainMaterial>>()
        .init_resource::<Assets<materials::LayeredMaterial>>()
        .init_resource::<Assets<Image>>()
        .insert_resource(Session(session.0.clone()))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_systems(
            Update,
            (rebuild_scene, rebuild_ui, refresh_visibility).chain(),
        );
    app.update();
    let world = app.world_mut();
    let mut rows = world.query_filtered::<Entity, With<SceneRow>>();
    let mut models = world.query_filtered::<Entity, With<LinkedDraw>>();
    let (Ok(row), Ok(model)) = (rows.single(world), models.single(world)) else {
        panic!("missing scene row or linked model placeholder");
    };
    for visibility in [Visibility::Hidden, Visibility::Inherited] {
        let mut view = app.world_mut().resource_mut::<View>();
        assert!(
            run_action(
                &Action::ToggleObject("model".into()),
                &session,
                None,
                &mut view
            )
            .is_ok()
        );
        app.update();
        let world = app.world();
        assert_eq!(rows.single(world).ok(), Some(row));
        assert_eq!(models.single(world).ok(), Some(model));
        assert_eq!(world.get::<Visibility>(model), Some(&visibility));
    }
}

#[test]
fn inspector_number_click_focuses_the_editor_and_enter_commits() {
    use bevy::input_focus::{AcquireFocus, tab_navigation::acquire_focus_tab_index};

    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let entity = MapEntity::new(
        "marker",
        "Marker",
        EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    assert!(
        workspace
            .edit("test".into(), "place".into(), vec![Command::Put { entity }])
            .is_ok()
    );
    let session = std::sync::Arc::new(Mutex::new(workspace));
    let mut app = App::new();
    app.init_resource::<InputFocus>()
        .init_resource::<ButtonInput<KeyCode>>()
        .add_observer(acquire_focus_tab_index)
        .insert_resource(Session(session.clone()))
        .insert_resource(View {
            selected: Some("marker".into()),
            ..default()
        })
        .add_systems(Startup, |mut commands: Commands| {
            commands.spawn(Node::default()).with_children(|parent| {
                control_row(
                    parent,
                    &Theme::shared(),
                    "Position",
                    AxisProperty::Position,
                    [0.; 3],
                    0.5,
                );
            });
        })
        .add_systems(Update, commit_numeric_field);
    let window = app.world_mut().spawn(Window::default()).id();
    app.update();
    let world = app.world_mut();
    let editor = world
        .query::<(Entity, &NumericField)>()
        .iter(world)
        .find(|(_, field)| field.axis == 0)
        .map(|(entity, _)| entity);
    let Some(editor) = editor else {
        panic!("missing Position X field")
    };
    world.trigger(AcquireFocus {
        focused_entity: editor,
        window,
    });
    assert_eq!(world.resource::<InputFocus>().get(), Some(editor));
    world.entity_mut(editor).insert(EditableText::new("-2.75"));
    world
        .resource_mut::<ButtonInput<KeyCode>>()
        .press(KeyCode::NumpadEnter);
    app.update();
    let Ok(workspace) = session.lock() else {
        panic!("workspace lock")
    };
    assert!(
        (workspace.editor.project.entities["marker"]
            .transform
            .translation[0]
            + 2.75)
            .abs()
            < 1e-5
    );
    assert!(app.world().resource::<InputFocus>().get().is_none());
}

#[test]
fn perspective_is_default_and_forward_moves_the_camera() {
    let mut camera = courtyard_camera();
    let start = camera.translation;
    let forward = *camera.forward();
    let mut projection = View::default().camera_mode.projection();
    assert!(matches!(&projection, Projection::Perspective(_)));
    navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25);
    assert!((camera.translation - start - forward * 1.5).length() < 1e-5);
    navigate_camera(&mut camera, &mut projection, Vec3::Z, -0.25);
    assert!((camera.translation - start).length() < 1e-5);
}

#[test]
fn orthographic_fly_forward_zooms_and_pan_stays_in_the_view_plane() {
    let mut camera = courtyard_camera();
    let start = camera.translation;
    let mut projection = Projection::Orthographic(courtyard_orthographic_projection());
    navigate_camera(&mut camera, &mut projection, Vec3::Z, 0.25);
    assert!((camera.translation - start).length() < 1e-5);
    assert!(matches!(&projection, Projection::Orthographic(ortho) if ortho.scale < 1.));
    navigate_camera(&mut camera, &mut projection, -Vec3::Z, 0.25);
    assert!((camera.translation - start).length() < 1e-5);
    assert!(
        matches!(&projection, Projection::Orthographic(ortho) if (ortho.scale - 1.).abs() < 1e-5)
    );
    navigate_camera(&mut camera, &mut projection, Vec3::new(1., 1., 0.), 0.25);
    let movement = camera.translation - start;
    assert!(movement.length() > 1.);
    assert!(movement.dot(*camera.forward()).abs() < 1e-5);
}

#[test]
fn renderer_switches_between_studio_and_authored_lights() {
    let mut app = App::new();
    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let object = MapEntity::new(
        "lamp",
        "Lamp",
        EntityKind::Light {
            light_type: LightType::Point,
            color: [1., 0.8, 0.6],
            intensity: 400.,
            range: 9.,
        },
    );
    assert!(
        workspace
            .edit(
                "test".into(),
                "add".into(),
                vec![Command::Put { entity: object }],
            )
            .is_ok()
    );
    app.add_plugins((TaskPoolPlugin::default(), AssetPlugin::default()))
        .init_resource::<Assets<Mesh>>()
        .init_resource::<Assets<StandardMaterial>>()
        .init_resource::<Assets<materials::TerrainMaterial>>()
        .init_resource::<Assets<materials::LayeredMaterial>>()
        .init_resource::<Assets<Image>>()
        .insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .init_resource::<Assets<Image>>()
        .add_systems(Startup, setup)
        .add_systems(Update, rebuild_scene);
    app.update();
    let world = app.world_mut();
    let mut studio = world.query_filtered::<&DirectionalLight, With<StudioLight>>();
    let mut authored = world.query_filtered::<&PointLight, With<MapDraw>>();
    assert_eq!(
        studio
            .iter(world)
            .filter(|light| light.illuminance > 0.)
            .count(),
        2
    );
    assert_eq!(authored.iter(world).count(), 0);
    app.world_mut().resource_mut::<View>().shading = Shading::Lit;
    app.update();
    let world = app.world_mut();
    assert!(studio.iter(world).all(|light| light.illuminance == 0.));
    let Ok(light) = authored.single(world) else {
        panic!("missing authored point light");
    };
    assert!((light.intensity - 400.).abs() < 1e-5 && light.shadow_maps_enabled);
    assert!((world.resource::<GlobalAmbientLight>().brightness - 3.).abs() < 1e-5);
    app.world_mut().resource_mut::<View>().shading = Shading::Fullbright;
    app.update();
    let world = app.world_mut();
    assert_eq!(authored.iter(world).count(), 0);
    assert!(studio.iter(world).all(|light| light.illuminance == 0.));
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

#[test]
fn brush_basis_follows_sloped_surface() {
    let normal = Vec3::new(0.3, 0.8, -0.5).normalize();
    let Some((n, u, v)) = brush_basis(normal) else {
        panic!("valid normal");
    };
    assert!(n.dot(u).abs() < 1e-5 && n.dot(v).abs() < 1e-5 && u.dot(v).abs() < 1e-5);
    assert!((u.cross(n) - v).length() < 1e-5);
    assert!(brush_basis(Vec3::ZERO).is_none());
}
#[test]
fn numeric_brush_dimensions_keep_footprint_direction_and_require_positive_values() {
    let mut draft = BrushDraft {
        start: Vec3::ONE,
        normal: Vec3::Y,
        u: Vec3::X,
        v: Vec3::Z,
        end: Vec3::new(-1., 1., 2.),
        height: 0.,
        extrusion_anchor: None,
        numeric: "2,3".into(),
        on_solid: false,
        flip: false,
    };
    assert!(draft.lock_footprint(Vec2::ONE).is_ok());
    assert_eq!(draft.end, Vec3::new(-1., 1., 4.));
    assert_eq!(draft.extrusion_anchor, Some(Vec2::ONE));
    assert!(draft.numeric.is_empty());
    assert_eq!(brush_dimension("0.25"), Some(0.25));
    for invalid in ["1,2", "0", "NaN", "inf", "-1", ""] {
        assert!(brush_dimension(invalid).is_none());
    }
}

#[test]
fn extrusion_uses_pointer_movement_along_projected_face_normal() {
    let normal = Vec2::new(40., 30.);
    assert_eq!(extrusion_height(Vec2::ZERO, normal, true), 0.5);
    assert_eq!(extrusion_height(normal * 2., normal, false), 2.);
    assert_eq!(extrusion_height(normal * -2., normal, false), -2.);
    assert_eq!(extrusion_height(Vec2::new(0., 50.), Vec2::ZERO, true), -1.);
}

#[test]
fn brushes_extrude_both_ways_and_stay_unrotated_on_walls() {
    let draft = |height| BrushDraft {
        start: Vec3::new(2., 0., 0.),
        end: Vec3::new(2., 1., 3.),
        normal: Vec3::X,
        u: Vec3::Z,
        v: Vec3::Y,
        height,
        extrusion_anchor: None,
        numeric: String::new(),
        on_solid: false,
        flip: false,
    };
    let mut pushed = draft(-1.);
    pushed.extrusion_anchor = Some(Vec2::ZERO);
    assert!(!pushed.cuts(), "empty ground only adds");
    pushed.on_solid = true;
    assert!(pushed.cuts());
    pushed.flip = true;
    assert!(!pushed.cuts());
    for (height, x) in [(1., 2.5), (-1., 1.5)] {
        let (center, rotation, size) = draft(height).solid();
        assert_eq!(center, Vec3::new(x, 0.5, 1.5));
        assert_eq!(rotation, Quat::IDENTITY);
        assert_eq!(size, Vec3::new(1., 1., 3.));
    }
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

fn town_entry() -> plugin_ui::Entry {
    let tools: Vec<mapper::plugin::Tool> = serde_json::from_value(serde_json::json!([
        {"id": "town", "name": "Town", "script": "town.luau", "params": [
            {"id": "spacing", "type": "number", "label": "Spacing (m)", "default": 24, "min": 4},
            {"id": "sidewalks", "type": "boolean", "label": "Sidewalks", "default": true},
            {"id": "style", "type": "choice", "label": "Style", "default": "grid",
             "options": ["grid", "organic"]}
        ]},
        {"id": "avenue", "name": "Avenue", "script": "avenue.luau"}
    ]))
    .expect("tools");
    plugin_ui::Entry {
        plugin: "city".into(),
        tools,
        at: Default::default(),
    }
}

#[test]
fn a_flyout_is_described_with_the_kit() {
    let entry = town_entry();
    let tool = entry.tool("town").expect("town").clone();
    let fields = ["spacing".to_owned(), "sidewalks".into(), "style".into()];
    let element =
        plugin_ui::flyout_element(&View::default(), &entry, &tool, &["avenue".into()], &fields);
    assert_eq!(element.kind, "popover");
    assert_eq!(element.props["title"], "Town");
    let kinds: Vec<_> = element.children.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, ["button", "number", "toggle", "choice", "button"]);
    assert_eq!(element.children[0].props["variant"], "menu");
    assert_eq!(element.children[1].props["value"], 24.0);
    assert_eq!(element.children[1].props["min"], 4.0);
    assert_eq!(element.children[4].props["action"], "town");
    assert_eq!(element.children[4].props["variant"], "button");
}

#[test]
fn flyout_edits_are_kept_and_only_toggles_redraw() {
    use slopkit::element::ElementEvent;
    let Ok(workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let mut app = App::new();
    app.add_message::<ElementEvent>()
        .insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View {
            plugin_tools: vec![town_entry()],
            ui_generation: Some(7),
            ..default()
        })
        .add_systems(Update, plugins::flyout_events);
    let root = app
        .world_mut()
        .spawn(plugin_ui::FlyoutRoot(("city".into(), "town".into())))
        .id();
    let send = |app: &mut App, bind: &str, value: serde_json::Value| {
        app.world_mut().write_message(ElementEvent::Change {
            root,
            bind: bind.into(),
            value,
        });
        app.update();
    };
    let key = ("city".to_owned(), "town".to_owned());
    send(&mut app, "spacing", serde_json::json!(30));
    let view = app.world().resource::<View>();
    assert_eq!(view.plugin_args[&key]["spacing"], serde_json::json!(30.0));
    assert_eq!(view.ui_generation, Some(7), "typing does not redraw");
    send(&mut app, "sidewalks", serde_json::json!(false));
    let view = app.world().resource::<View>();
    assert_eq!(
        view.plugin_args[&key]["sidewalks"],
        serde_json::json!(false)
    );
    assert_eq!(view.ui_generation, None, "a toggle redraws");
}
