//! The rendered scene: lights, atmosphere and rebuilding draws after edits.
use super::*;

#[test]
fn added_sun_is_daylight_under_an_atmosphere() {
    let world = mapper::World {
        atmosphere: Some(Default::default()),
        ..Default::default()
    };
    let sun = crate::new_sun(&world).unwrap();
    assert!(crate::is_daylight_sun(&sun, lux::RAW_SUNLIGHT));
    for planet in [
        mapper::Planet::Earth,
        mapper::Planet::HazyEarth,
        mapper::Planet::Mars,
        mapper::Planet::Venus,
        mapper::Planet::Titan,
    ] {
        assert!(!crate::medium(planet).terms.is_empty());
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
        crate::mars_medium()
            .terms
            .iter()
            .all(|term| !matches!(term.phase, PhaseFunction::ChromaticTexture(_)))
    );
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

/// Generated lights (a street's lamps, a prefab's copies) are many; a
/// shadow-casting point light redraws the scene six times, and a city of
/// them lost the GPU. Only the lights a person places cast shadows.
#[test]
fn only_authored_lights_cast_shadows() {
    let mut app = App::new();
    let Ok(mut workspace) = mapper::workspace::Workspace::new(None) else {
        panic!("failed to create test workspace");
    };
    let mut lamp = MapEntity::new(
        "lamp",
        "Lamp",
        EntityKind::Light {
            light_type: LightType::Point,
            color: [1., 0.8, 0.6],
            intensity: 400.,
            range: 9.,
        },
    );
    lamp.group = Some("g".into());
    let copy = MapEntity::new(
        "inst",
        "Copy",
        EntityKind::Instance {
            prefab: "g".into(),
            pivot: None,
        },
    );
    assert!(
        workspace
            .edit(
                "test".into(),
                "add".into(),
                vec![Command::Put { entity: lamp }, Command::Put { entity: copy }],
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
        .insert_resource(View {
            shading: Shading::Lit,
            ..View::default()
        })
        .add_systems(Startup, setup)
        .add_systems(Update, rebuild_scene);
    app.update();
    let world = app.world_mut();
    let mut lights = world.query_filtered::<&PointLight, With<MapDraw>>();
    let mut shadows: Vec<bool> = lights
        .iter(world)
        .map(|light| light.shadow_maps_enabled)
        .collect();
    shadows.sort();
    assert_eq!(shadows, [false, true], "the copy casts none, the lamp does");
}
