//! Selecting objects, the outline and the Inspector it keeps.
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
    let view = crate::View {
        selected: Some("a".into()),
        ..Default::default()
    };
    assert_eq!(crate::regroup(&view, &project, "a", Some("Props")).len(), 1);
    assert_eq!(crate::regroup(&view, &project, "c", None).len(), 1);
    assert!(crate::regroup(&view, &project, "c", Some("Props")).is_empty());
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
            body: Default::default(),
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
