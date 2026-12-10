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
        .add_systems(Update, (rebuild_ui, described::redescribe).chain());
    app.update();

    let world = app.world_mut();
    let mut roots = world.query_filtered::<Entity, With<EditorUi>>();
    let mut rows = scene_roots();
    let mut inspectors = inspector_slot();
    let (Ok(root), Ok(row), Ok(inspector)) = (roots.single(world), rows(world), inspectors(world))
    else {
        panic!("workbench entities are missing");
    };
    selection::set(&mut world.resource_mut::<View>(), vec!["marker".into()]);
    app.update();
    let world = app.world();
    assert_eq!(roots.single(world).ok(), Some(root));
    assert_eq!(rows(world).ok(), Some(row));
    assert_eq!(inspectors(world).ok(), Some(inspector));
    assert!(scene_item(world, row, "e:marker").is_some_and(|i| i.props["selected"] == true));

    // Choosing a tool redraws the tool strips in place: the window and the
    // outline stay, and the brush's options appear.
    let mut view = app.world_mut().resource_mut::<View>();
    view.tool = ObjectTool::Brush;
    view.ui_generation = None;
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(roots.single(world).ok(), Some(root));
    assert_eq!(rows(world).ok(), Some(row));
    let mut drawn = world.query::<(&slopkit::element::ElementRoot, &ChildOf)>();
    let strips: Vec<String> = drawn
        .iter(world)
        .filter(|(_, parent)| {
            world.get::<described::Slot>(parent.parent())
                == Some(&described::Slot(described::Spot::Editor(
                    described::EditorPlace::Options,
                )))
        })
        .map(|(root, _)| format!("{:?}", root.0))
        .collect();
    assert!(
        strips.iter().any(|s| s.contains("Shape")),
        "the brush's options are drawn in the row under the tools"
    );

    // An edit redraws in place: the same window, the same outline, the new
    // name.
    let root = roots.single(world).ok();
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
    // The kept sidebar asks for its trees to be described again next frame.
    app.update();
    app.update();
    let world = app.world_mut();
    assert_eq!(roots.single(world).ok(), root, "the window is kept");
    assert_eq!(rows(world).ok(), Some(row));
    assert!(scene_item(world, row, "e:marker").is_some_and(|i| i.props["label"] == "Renamed"));
}

#[test]
#[ignore = "timing probe"]
fn time_rebuilds_on_hilly_city() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    workspace
        .open(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("examples/hilly-city/hilly-city.map"),
        )
        .expect("open");
    let objects = workspace.editor.project.entities.len();
    let mut app = App::new();
    app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_systems(Update, (rebuild_ui, described::redescribe).chain());
    let t = std::time::Instant::now();
    app.update();
    let first = t.elapsed();
    let mut times = vec![];
    for tool in [ObjectTool::Brush, ObjectTool::Entity, ObjectTool::Transform] {
        let mut view = app.world_mut().resource_mut::<View>();
        view.tool = tool;
        view.ui_generation = None;
        let t = std::time::Instant::now();
        app.update();
        times.push(t.elapsed());
    }
    eprintln!("PROBE {objects} objects: first {first:?}, tool changes {times:?}");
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
                .join("../..")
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
            (rebuild_scene, rebuild_ui, described::redescribe).chain(),
        );
    app.update();
    let world = app.world_mut();
    let mut rows = scene_roots();
    let mut models = world.query_filtered::<Entity, With<LinkedDraw>>();
    let (Ok(row), Ok(model)) = (rows(world), models.single(world)) else {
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
        assert_eq!(rows(world).ok(), Some(row));
        assert_eq!(models.single(world).ok(), Some(model));
        assert_eq!(world.get::<Visibility>(model), Some(&visibility));
        let hidden = visibility == Visibility::Hidden;
        assert!(scene_item(world, row, "e:model").is_some_and(|i| i.props["faint"] == hidden));
    }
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
        {"id": "town", "name": "Town", "script": "town.luau", "icon": "town.svg", "params": [
            {"id": "spacing", "type": "number", "label": "Spacing (m)", "default": 24, "min": 4},
            {"id": "sidewalks", "type": "boolean", "label": "Sidewalks", "default": true},
            {"id": "style", "type": "choice", "label": "Style", "default": "grid",
             "options": ["grid", "organic"]}
        ]},
        {"id": "avenue", "name": "Avenue", "script": "avenue.luau", "icon": "route"}
    ]))
    .expect("tools");
    plugin_ui::Entry {
        plugin: "city".into(),
        name: "Plugin".into(),
        tab_icon: "part".into(),
        tools,
        at: Default::default(),
        ui: None,
        icons: Vec::new(),
    }
}

fn scripted(source: &str) -> plugin_ui::Entry {
    plugin_ui::Entry {
        ui: Some(plugin_ui::UiScript {
            source: source.into(),
            modules: Default::default(),
        }),
        ..town_entry()
    }
}

#[test]
fn a_flyout_is_described_with_the_kit() {
    let entry = town_entry();
    let tool = entry.tool("town").expect("town").clone();
    let item = mapper::plugin::ToolbarEntry {
        tool: "town".into(),
        fields: vec!["spacing".into(), "sidewalks".into(), "style".into()],
        subtools: vec!["avenue".into()],
    };
    let element = plugin_view::flyout(&View::default(), &entry, &tool, &item);
    assert_eq!(element.kind, "popover");
    assert_eq!(element.props["title"], "Town");
    assert_eq!(element.props["icon"], "city/town.svg");
    let kinds: Vec<_> = element.children.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, ["button", "number", "toggle", "choice", "button"]);
    assert_eq!(element.children[0].props["variant"], "menu");
    assert_eq!(element.children[0].props["action"], "run:avenue");
    assert_eq!(element.children[1].props["bind"], "town.spacing");
    assert_eq!(element.children[1].props["value"], 24.0);
    assert_eq!(element.children[1].props["min"], 4.0);
    assert_eq!(element.children[4].props["action"], "run:town");
    assert_eq!(element.children[4].props["variant"], "button");
}

#[test]
fn contributes_and_scripts_draw_the_same_way() {
    let mut entry = town_entry();
    entry.at.toolbar.push(mapper::plugin::ToolbarEntry {
        tool: "town".into(),
        fields: vec!["spacing".into()],
        subtools: Vec::new(),
    });
    let view = View {
        plugin_flyout: Some(("city".into(), "town".into())),
        ..default()
    };
    let from_data = plugin_view::described(
        &view,
        &entry,
        mapper::plugin::Place::Toolbar,
        None,
        &plugin_view::Facts::default(),
    );
    let script = scripted(
        r#"return { toolbar = function(ctx)
             local open = ctx.open == "town"
             return ui.strip{
               ui.tool{ icon = "town.svg", label = "Town", action = "open:town",
                 on = open, menu = true,
                 open and ui.popover{ title = "Town", icon = ctx.icons.town,
                   ctx.setting("town.spacing"),
                   ui.button{ label = "Run", action = "run:town" } } } }
           end }"#,
    );
    let from_script = plugin_view::described(
        &view,
        &script,
        mapper::plugin::Place::Toolbar,
        None,
        &plugin_view::Facts::default(),
    );
    let shape = |all: &[slopkit::element::Element]| -> Vec<String> {
        fn walk(e: &slopkit::element::Element, out: &mut Vec<String>) {
            let at = |k: &str| e.props.get(k).map(|v| v.to_string()).unwrap_or_default();
            out.push(format!(
                "{} {} {} {}",
                e.kind,
                at("action"),
                at("bind"),
                at("icon")
            ));
            e.children.iter().for_each(|c| walk(c, out));
        }
        let mut out = Vec::new();
        all.iter().for_each(|e| walk(e, &mut out));
        out
    };
    assert_eq!(shape(&from_script), shape(&from_data));
    assert_eq!(from_data[0].children[0].props["icon"], "city/town.svg");
}

#[test]
fn a_failing_script_shows_its_error_in_place() {
    let entry = scripted("return { world = function(ctx) error('no roads', 0) end }");
    let made = plugin_view::described(
        &View::default(),
        &entry,
        mapper::plugin::Place::World,
        None,
        &plugin_view::Facts::default(),
    );
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].kind, "note");
    assert_eq!(made[0].props["text"], "city: no roads");
    let slow = scripted("return { world = function(ctx) while true do end end }");
    let made = plugin_view::described(
        &View::default(),
        &slow,
        mapper::plugin::Place::World,
        None,
        &plugin_view::Facts::default(),
    );
    assert!(
        made[0].props["text"]
            .as_str()
            .is_some_and(|t| t.contains("too long"))
    );
    let unknown = scripted("return { world = function(ctx) return ui.setting end }");
    let made = plugin_view::described(
        &View::default(),
        &unknown,
        mapper::plugin::Place::World,
        None,
        &plugin_view::Facts::default(),
    );
    assert_eq!(made[0].kind, "note", "a function is not an element");
}

#[test]
fn a_script_names_menus_and_inspector_sections() {
    let entry = scripted(
        r#"return {
             menus = { file = function(ctx)
               return { ui.button{ label = "Add a town…", action = "run:town" } } end },
             inspector = function(entity, ctx)
               if entity.kind.type ~= "marker" then return nil end
               return ui.section{ title = "Town",
                 ui.number{ label = "Size", bind = "entity.size", value = 3, commit = "enter" } }
             end }"#,
    );
    let view = View {
        plugin_tools: vec![entry.clone()],
        ..default()
    };
    let menu = header_ui::menu_items(&view, "file");
    assert_eq!(menu.len(), 1);
    assert_eq!(menu[0].0, "Add a town…");
    let run = menu[0]
        .1
        .strip_prefix("editor:")
        .and_then(header_ui::action);
    assert!(matches!(run, Some(Action::Plugin(p, t)) if p == "city" && t == "town"));
    assert!(header_ui::menu_items(&view, "view").is_empty());
    let marker = MapEntity::new(
        "m",
        "m",
        mapper::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    let made = plugin_view::described(
        &view,
        &entry,
        mapper::plugin::Place::Inspector,
        Some(&marker),
        &plugin_view::Facts::default(),
    );
    assert_eq!(made[0].kind, "section");
    assert_eq!(made[0].children[0].props["commit"], "enter");
}

#[test]
fn element_actions_are_editor_actions() {
    use plugin_view::action_of;
    assert!(matches!(action_of("city", "run:town"), Ok(Action::Plugin(_, t)) if t == "town"));
    assert!(
        matches!(action_of("city", "open:town"), Ok(Action::PluginFlyout(_, t)) if t == "town")
    );
    assert!(matches!(action_of("city", "pick:town"), Ok(Action::PluginPick(_, t)) if t == "town"));
    // There are no modes: the active tool decides what the view does.
    assert!(action_of("city", "mode:build").is_err());
    assert!(action_of("city", "town").is_err());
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
        .add_systems(Update, ui_events::events);
    let root = app
        .world_mut()
        .spawn(plugin_view::PluginRoot("city".into()))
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
    send(&mut app, "town.spacing", serde_json::json!(30));
    let view = app.world().resource::<View>();
    assert_eq!(view.plugin_args[&key]["spacing"], serde_json::json!(30));
    assert_eq!(view.ui_generation, Some(7), "typing does not redraw");
    send(&mut app, "town.spacing", serde_json::json!(2));
    let view = app.world().resource::<View>();
    assert_eq!(view.plugin_args[&key]["spacing"], serde_json::json!(30));
    assert!(
        view.status.contains("spacing"),
        "below min: {}",
        view.status
    );
    send(&mut app, "town.sidewalks", serde_json::json!(false));
    let view = app.world().resource::<View>();
    assert_eq!(
        view.plugin_args[&key]["sidewalks"],
        serde_json::json!(false)
    );
    assert_eq!(view.ui_generation, None, "a toggle redraws");
}

#[test]
fn the_houses_example_describes_every_place() {
    let examples = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/plugins");
    let manifest = mapper::plugin::read(&examples.join("houses")).expect("houses");
    let houses = mapper::plugin::registry::Plugin::read(&examples.join("houses")).expect("houses");
    let (source, modules) = mapper::plugin::ui_script(&houses)
        .expect("readable")
        .expect("a ui script");
    let entry = plugin_ui::Entry {
        plugin: "houses".into(),
        name: "Plugin".into(),
        tab_icon: "part".into(),
        tools: manifest.tools.clone(),
        at: Default::default(),
        ui: Some(plugin_ui::UiScript { source, modules }),
        icons: Vec::new(),
    };
    let toolbar = |view: &View| {
        let made = plugin_view::described(
            view,
            &entry,
            mapper::plugin::Place::Toolbar,
            None,
            &plugin_view::Facts::default(),
        );
        assert!(made.iter().all(|e| e.kind != "note"), "{made:?}");
        made
    };
    let closed = toolbar(&View::default());
    assert_eq!(closed.len(), 2);
    assert_eq!(closed[0].children[0].props["icon"], "block");
    assert!(closed[0].children[0].children.is_empty());
    let open = toolbar(&View {
        plugin_flyout: Some(("houses".into(), "terrace".into())),
        ..default()
    });
    let flyout = &open[0].children[0].children[0];
    let kinds: Vec<_> = flyout.children.iter().map(|c| c.kind.as_str()).collect();
    assert_eq!(kinds, ["button", "number", "number", "button"]);
    assert_eq!(flyout.children[1].props["bind"], "terrace.count");
    // A picked house tool is lit beside the others, with a hint.
    let building = toolbar(&View {
        plugin_active: Some(("houses".into(), "detached".into())),
        ..default()
    });
    assert_eq!(building[1].children[1].props["action"], "pick:detached");
    assert_eq!(building[1].children[1].props["on"], true);
    assert_eq!(building[2].kind, "hint");
    let marker = MapEntity::new(
        "m",
        "m",
        mapper::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    let view = View {
        plugin_tools: vec![entry.clone()],
        ..default()
    };
    let inspector = plugin_view::described(
        &view,
        &entry,
        mapper::plugin::Place::Inspector,
        Some(&marker),
        &plugin_view::Facts::default(),
    );
    assert!(inspector.is_empty(), "only buildings: {inspector:?}");
    assert_eq!(header_ui::menu_items(&view, "file")[0].0, "Add a terrace…");
}

#[test]
fn ui_reference_is_current() {
    let widgets = slopkit::element::Widgets::builtin();
    let sandbox = plugin_script::sandbox(&widgets);
    for (path, text) in [
        (
            "types/ui.d.luau",
            mapper::api::reference::definitions(&sandbox),
        ),
        ("docs/reference/ui.md", plugin_script::reference(&widgets)),
    ] {
        if let Err(error) = mapper::api::reference::current(path, &text) {
            panic!("{error}");
        }
    }
}

#[test]
fn ui_globals_and_ctx_are_all_declared() {
    // Lists what the sandbox adds to the standard library, and the fields of
    // `ctx`, as its error.
    let lua = mlua::Lua::new();
    let standard: Vec<String> = lua
        .globals()
        .pairs::<String, mlua::Value>()
        .filter_map(|p| p.ok().map(|(k, _)| k))
        .filter(|k| k != "require")
        .map(|k| format!("{k:?}"))
        .collect();
    let source = format!(
        r#"return {{ inspector = function(entity, ctx)
  local base, found = {{}}, {{}}
  for _, n in {{ {} }} do base[n] = true end
  for k, v in _G do
    if not base[k] then
      if type(v) == "table" then
        for m in v do table.insert(found, k .. "." .. m) end
      else table.insert(found, k) end
    end
  end
  for k in ctx do table.insert(found, "UiCtx." .. k) end
  table.sort(found)
  error("<<" .. table.concat(found, ",") .. ">>", 0)
end }}"#,
        standard.join(", ")
    );
    let entry = scripted(&source);
    // Every optional field set, so each shows.
    let key = || Some(("city".to_owned(), "town".to_owned()));
    let view = View {
        plugin_flyout: key(),
        plugin_active: key(),
        ..default()
    };
    let marker = MapEntity::new(
        "m",
        "m",
        mapper::EntityKind::Marker {
            category: "spawn".into(),
        },
    );
    let made = plugin_view::described(
        &view,
        &entry,
        mapper::plugin::Place::Inspector,
        Some(&marker),
        &plugin_view::Facts {
            world: plugin_view::effective(&mapper::World::default()),
            sunlit: true,
            inspector: serde_json::json!({ "state": "none" }),
            assets: serde_json::json!({ "search": "", "files": [], "saved": false }),
        },
    );
    let text = made[0].props["text"].as_str().unwrap_or_default();
    let found: std::collections::BTreeSet<String> = text
        .split_once("<<")
        .and_then(|(_, rest)| rest.split_once(">>"))
        .map_or("", |(list, _)| list)
        .split(',')
        .map(str::to_owned)
        .collect();
    // `ui.<kind>` comes from `ui`'s metatable, so only `ui.element` is a field.
    let declared: std::collections::BTreeSet<String> = plugin_script::LUAU
        .iter()
        .chain(plugin_view::CTX)
        .map(|i| i.name.to_owned())
        // The editor's own places get these; a plugin's never do.
        .filter(|n| !plugin_view::EDITOR_ONLY.contains(&n.as_str()))
        .collect();
    assert_eq!(found, declared, "{text}");
}

fn world_view(
    world: mapper::World,
    sunlit: bool,
    flags: &[&str],
) -> Vec<slopkit::element::Element> {
    let view = View {
        ui_flags: flags
            .iter()
            .map(|f| ("editor".to_owned(), (*f).to_owned()))
            .collect(),
        ..default()
    };
    let facts = plugin_view::Facts {
        world: plugin_view::effective(&world),
        sunlit,
        inspector: serde_json::Value::Null,
        assets: serde_json::Value::Null,
    };
    plugin_view::described(
        &view,
        plugin_view::editor(),
        mapper::plugin::Place::World,
        None,
        &facts,
    )
}

fn binds(elements: &[slopkit::element::Element], out: &mut Vec<String>) {
    for e in elements {
        if e.kind == "note"
            && e.props["text"]
                .as_str()
                .is_some_and(|t| t.starts_with("editor:"))
        {
            panic!("{}", e.props["text"]);
        }
        for key in ["bind", "action"] {
            if let Some(v) = e.props.get(key).and_then(|v| v.as_str()) {
                out.push(v.to_owned());
            }
        }
        binds(&e.children, out);
    }
}

#[test]
fn the_world_tab_is_described_by_its_script() {
    let mut found = Vec::new();
    binds(
        &world_view(mapper::World::default(), false, &[]),
        &mut found,
    );
    assert!(found.contains(&"world.clear_color".to_owned()), "{found:?}");
    assert!(
        found.contains(&"world:atmosphere:mars".to_owned()),
        "{found:?}"
    );
    let world = mapper::World {
        atmosphere: Some(mapper::Atmosphere::preset(Planet::Mars)),
        ..Default::default()
    };
    let mut found = Vec::new();
    binds(&world_view(world.clone(), false, &[]), &mut found);
    assert!(
        found.contains(&"world:sun".to_owned()),
        "no sun yet: {found:?}"
    );
    assert!(found.contains(&"world.atmosphere.air.dust_color".to_owned()));
    let mut found = Vec::new();
    binds(&world_view(world.clone(), true, &[]), &mut found);
    assert!(found.contains(&"world.atmosphere.sun.orbit_deg".to_owned()));
    assert!(!found.contains(&"world.atmosphere.sun.latitude_deg".to_owned()));
    let mut found = Vec::new();
    binds(&world_view(world, true, &["locating"]), &mut found);
    assert!(
        found.contains(&"world.atmosphere.sun.latitude_deg".to_owned()),
        "open: {found:?}"
    );
    // Every bind names a world setting.
    let atmosphere = mapper::World {
        atmosphere: Some(mapper::Atmosphere::preset(Planet::Earth)),
        ..Default::default()
    };
    for bind in found.iter().filter_map(|b| b.strip_prefix("world.")) {
        let at = plugin_view::effective(&atmosphere);
        let current = bind.split('.').fold(&at, |v, k| &v[k]).clone();
        plugin_view::set_world(&atmosphere, bind, current).unwrap_or_else(|e| panic!("{e}"));
    }
}

#[test]
fn a_world_bind_fills_in_the_preset_it_changes() {
    let world = mapper::World {
        atmosphere: Some(mapper::Atmosphere::preset(Planet::Mars)),
        ..Default::default()
    };
    let set = plugin_view::set_world(
        &world,
        "atmosphere.air.dust_thickness",
        serde_json::json!(0.9),
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let air = set.atmosphere.as_ref().and_then(|a| a.air.clone());
    let preset = mapper::Air::preset(Planet::Mars);
    assert_eq!(
        air,
        Some(mapper::Air {
            dust_thickness: 0.9,
            ..preset
        })
    );
    assert_eq!(
        set.atmosphere.and_then(|a| a.sun),
        None,
        "the sun stays a preset"
    );
    for bad in ["atmosphere.air.nope", "nope", "atmosphere"] {
        assert!(
            plugin_view::set_world(&mapper::World::default(), bad, serde_json::json!(1)).is_err(),
            "{bad}"
        );
    }
    assert!(
        plugin_view::set_world(&world, "atmosphere.sky_samples", serde_json::json!("x")).is_err()
    );
}

#[test]
fn a_dragged_world_value_previews_then_is_kept_once() {
    use slopkit::element::ElementEvent;
    let Ok(workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let shared = std::sync::Arc::new(Mutex::new(workspace));
    let mut app = App::new();
    app.add_message::<ElementEvent>()
        .insert_resource(Session(shared.clone()))
        .insert_resource(View::default())
        .add_systems(Update, ui_events::events);
    let root = app
        .world_mut()
        .spawn(plugin_view::PluginRoot("editor".into()))
        .id();
    let bind = "world.clear_color".to_owned();
    app.world_mut().write_message(ElementEvent::Preview {
        root,
        bind: bind.clone(),
        value: serde_json::json!([1.0, 0.0, 0.0]),
    });
    app.update();
    let view = app.world().resource::<View>();
    assert_eq!(
        view.world_preview.as_ref().map(|w| w.clear_color),
        Some([1., 0., 0.])
    );
    let kept = || {
        shared
            .lock()
            .map(|w| w.editor.project.world.clear_color)
            .ok()
    };
    assert_ne!(kept(), Some([1., 0., 0.]), "not kept while dragged");
    app.world_mut().write_message(ElementEvent::Change {
        root,
        bind,
        value: serde_json::json!([1.0, 0.0, 0.0]),
    });
    app.update();
    assert_eq!(app.world().resource::<View>().world_preview, None);
    assert_eq!(kept(), Some([1., 0., 0.]));
}

fn inspected(view: &View, project: &mapper::Project) -> Vec<String> {
    let facts = plugin_view::Facts::of(project, None, view, true);
    let entity = view
        .selected
        .as_ref()
        .and_then(|id| project.entities.get(id));
    let made = plugin_view::described(
        view,
        plugin_view::editor(),
        mapper::plugin::Place::Inspector,
        entity,
        &facts,
    );
    let mut found = Vec::new();
    binds(&made, &mut found);
    fn texts(e: &[slopkit::element::Element], out: &mut Vec<String>) {
        for e in e {
            for key in ["text", "title"] {
                if let Some(t) = e.props.get(key).and_then(|v| v.as_str()) {
                    out.push(t.to_owned());
                }
            }
            texts(&e.children, out);
        }
    }
    texts(&made, &mut found);
    found
}

#[test]
fn the_inspector_is_described_by_its_script() {
    let mut project = mapper::Project::new("Test");
    let mut view = View::default();
    assert!(inspected(&view, &project).contains(&"Select an object".to_owned()));
    let Ok(brush) = new_object(AddKind::Brush) else {
        panic!("a brush");
    };
    let id = brush.id.clone();
    project.entities.insert(id.clone(), brush);
    view.selected = Some(id);
    let found = inspected(&view, &project);
    for bind in [
        "selected.name",
        "selected.transform.translation",
        "selected.transform.rotation",
        "selected.kind.size",
        "selected.kind.operation",
        "skin.material",
        "skin.offset",
    ] {
        assert!(found.contains(&bind.to_owned()), "{bind}: {found:?}");
    }
}

#[test]
fn a_selected_bind_edits_the_entity_once() {
    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let Ok(brush) = new_object(AddKind::Brush) else {
        panic!("a brush");
    };
    let id = brush.id.clone();
    let _ = workspace.edit(
        "You".into(),
        "Added".into(),
        vec![Command::Put { entity: brush }],
    );
    let shared = std::sync::Arc::new(Mutex::new(workspace));
    let session = Session(shared.clone());
    let mut view = View {
        selected: Some(id.clone()),
        ..default()
    };
    let done = editor_ui::change(
        &session,
        &mut view,
        "selected.transform.translation.1",
        &serde_json::json!(4.5),
    );
    assert_eq!(done, Some(Ok(())));
    let y = shared.lock().ok().and_then(|w| {
        w.editor
            .project
            .entities
            .get(&id)
            .map(|e| e.transform.translation[1])
    });
    assert_eq!(y, Some(4.5));
    let bad = editor_ui::change(&session, &mut view, "selected.nope", &serde_json::json!(1));
    assert!(matches!(bad, Some(Err(_))));
    assert_eq!(
        editor_ui::change(&session, &mut view, "town.spacing", &serde_json::json!(1)),
        None
    );
}

/// The Inspector's holder.
fn inspector_slot() -> impl FnMut(&World) -> Result<Entity, String> {
    |world: &World| {
        world
            .iter_entities()
            .find(|e| {
                e.get::<described::Slot>()
                    == Some(&described::Slot(described::Spot::Shared(
                        mapper::plugin::Place::Inspector,
                    )))
            })
            .map(|e| e.id())
            .ok_or_else(|| "no Inspector holder".into())
    }
}

/// The editor's Scene outline roots (one, while the Scene tab shows).
fn scene_roots() -> impl FnMut(&World) -> Result<Entity, String> {
    |world: &World| {
        let mut found = world
            .iter_entities()
            .filter(|e| {
                e.contains::<described::RootPlace>()
                    && e.get::<ChildOf>().is_some_and(|parent| {
                        world.get::<described::Slot>(parent.parent())
                            == Some(&described::Slot(described::Spot::Editor(
                                described::EditorPlace::Scene,
                            )))
                    })
            })
            .map(|e| e.id());
        match (found.next(), found.next()) {
            (Some(one), None) => Ok(one),
            _ => Err("not one Scene root".into()),
        }
    }
}

/// The outline item with `key` under a Scene root.
fn scene_item(world: &World, root: Entity, key: &str) -> Option<slopkit::element::Element> {
    fn find(e: &slopkit::element::Element, key: &str) -> Option<slopkit::element::Element> {
        if e.key.as_deref() == Some(key) {
            return Some(e.clone());
        }
        e.children.iter().find_map(|c| find(c, key))
    }
    find(&world.get::<slopkit::element::ElementRoot>(root)?.0, key)
}

#[test]
fn another_object_with_the_same_sections_keeps_the_inspector_roots() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    let markers = ["a", "b"].map(|id| Command::Put {
        entity: MapEntity::new(
            id,
            format!("Spawn {id}"),
            EntityKind::Marker {
                category: "spawn".into(),
            },
        ),
    });
    assert!(
        workspace
            .edit("test".into(), "add".into(), markers.into())
            .is_ok()
    );
    let mut app = App::new();
    app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_systems(Update, (rebuild_ui, described::redescribe).chain());
    app.update();
    let mut drawn = app
        .world_mut()
        .query_filtered::<(Entity, &slopkit::element::ElementRoot), With<described::RootPlace>>();
    let inspector = |app: &mut App, drawn: &mut QueryState<_, _>| -> Vec<(Entity, String)> {
        let world = app.world_mut();
        let children: Vec<Entity> = inspector_slot()(world)
            .ok()
            .and_then(|slot| world.get::<Children>(slot))
            .map(|c| c.iter().collect())
            .unwrap_or_default();
        children
            .into_iter()
            .filter_map(|e| {
                drawn.get(world, e).ok().map(
                    |(e, root): (Entity, &slopkit::element::ElementRoot)| {
                        (e, format!("{:?}", root.0))
                    },
                )
            })
            .collect()
    };
    selection::set(
        &mut app.world_mut().resource_mut::<View>(),
        vec!["a".into()],
    );
    app.update();
    let first = inspector(&mut app, &mut drawn);
    assert!(!first.is_empty(), "the Inspector draws the selection");
    selection::set(
        &mut app.world_mut().resource_mut::<View>(),
        vec!["b".into()],
    );
    app.update();
    let second = inspector(&mut app, &mut drawn);
    let entities = |v: &[(Entity, String)]| v.iter().map(|(e, _)| *e).collect::<Vec<_>>();
    assert_eq!(entities(&first), entities(&second), "the roots are kept");
    assert!(second.iter().any(|(_, tree)| tree.contains("Spawn b")));
}

#[test]
#[ignore = "timing probe"]
fn time_selecting_from_the_outline_on_hilly_city() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    workspace
        .open(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("examples/hilly-city/hilly-city.map"),
        )
        .expect("open");
    let ids: Vec<String> = workspace
        .editor
        .project
        .entities
        .values()
        .filter(|e| !matches!(e.kind, EntityKind::PluginRun { .. }))
        .map(|e| e.id.clone())
        .take(4)
        .collect();
    let mut app = App::new();
    app.insert_resource(Session(std::sync::Arc::new(Mutex::new(workspace))))
        .insert_resource(View::default())
        .insert_resource(Theme::shared())
        .add_message::<slopkit::element::ElementEvent>()
        .add_systems(
            Update,
            (ui_events::events, rebuild_ui, described::redescribe).chain(),
        );
    app.update();
    let mut roots = scene_roots();
    let mut times = vec![];
    for id in &ids {
        let root = roots(app.world()).expect("a Scene root");
        app.world_mut()
            .write_message(slopkit::element::ElementEvent::Action {
                root,
                action: format!("editor:select:{id}"),
            });
        let t = std::time::Instant::now();
        app.update();
        app.update();
        times.push(t.elapsed());
    }
    let kept = roots(app.world()).ok();
    eprintln!("PROBE select from outline: {times:?}, scene root kept: {kept:?}");
}

#[test]
fn a_script_runs_again_only_when_its_inputs_change() {
    // The script counts its own calls, so a kept result shows the old count.
    let entry = scripted(
        r#"local calls = 0
return { world = function(ctx)
  calls += 1
  return ui.note { text = tostring(calls) .. (ctx.sunlit and " sun" or "") }
end }"#,
    );
    let view = View::default();
    let text = |sunlit: bool| {
        let facts = plugin_view::Facts {
            sunlit,
            ..Default::default()
        };
        plugin_view::described(&view, &entry, mapper::plugin::Place::World, None, &facts)[0]
            .props["text"]
            .as_str()
            .map(str::to_owned)
    };
    assert_eq!(text(false).as_deref(), Some("1"));
    assert_eq!(text(false).as_deref(), Some("1"), "same inputs, kept");
    assert_eq!(text(true).as_deref(), Some("2 sun"), "new inputs, run");
    assert_eq!(text(true).as_deref(), Some("2 sun"));
}

#[test]
fn settings_open_from_a_button_and_describe() {
    let mut workspace = mapper::workspace::Workspace::new(None).expect("workspace");
    workspace
        .open(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../..")
                .join("examples/courtyard/courtyard.map"),
        )
        .expect("open");
    let session = Session(std::sync::Arc::new(Mutex::new(workspace)));
    let mut view = View::default();
    for page in ["project", "plugins"] {
        let action = editor_ui::action(&format!("settings:open:{page}")).expect("an action");
        let world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        let done = actions::perform(&action, &session, None, &mut view, &mut commands);
        assert!(done.is_ok(), "{done:?}");
        assert!(view.settings.is_some(), "the dialog opens: {}", view.status);
        let at = described::EditorPlace::Settings;
        let data = {
            let workspace = session.0.lock().expect("lock");
            described::editor_data(at, &workspace, &view, None)
        };
        let trees = described::described_editor(at, &data);
        let [dialog] = trees.as_slice() else {
            panic!("one dialog: {trees:?}");
        };
        // The Project page has no secondary buttons: an empty Luau table.
        let props = serde_json::Value::Object(dialog.props.clone().into_iter().collect());
        let read = serde_json::from_value::<slopkit::element::props::Dialog>(props);
        assert!(read.is_ok(), "{page}: {read:?}");
    }
}

#[test]
fn a_plugin_with_world_sections_gets_its_own_tab() {
    let mut entry = town_entry();
    entry.at.world = vec![mapper::plugin::Section {
        id: "city".into(),
        title: "City".into(),
        applies_to: Vec::new(),
        tools: vec!["town".into()],
        fields: Vec::new(),
        bound: Vec::new(),
    }];
    let mut view = View {
        plugin_tools: vec![entry],
        ..default()
    };
    let tabs = outline::tabs(&view);
    assert_eq!(tabs["tab"], "scene");
    assert_eq!(tabs["plugins"][0]["id"], "city");
    assert!(matches!(
        scene_ui::action("tab:plugin:city"),
        Some(Action::PluginTab(p)) if p == "city"
    ));
    // The tab buttons' actions open the tabs.
    let session = Session(std::sync::Arc::new(Mutex::new(
        mapper::workspace::Workspace::new(None).expect("workspace"),
    )));
    for (name, tab) in [("tab:world", "world"), ("tab:plugin:city", "plugin:city")] {
        let action = editor_ui::action(name).expect("an action");
        let world = World::new();
        let mut queue = bevy::ecs::world::CommandQueue::default();
        let mut commands = Commands::new(&mut queue, &world);
        let done = actions::perform(&action, &session, None, &mut view, &mut commands);
        assert!(done.is_ok(), "{done:?}");
        assert_eq!(outline::tabs(&view)["tab"], tab);
    }
}
