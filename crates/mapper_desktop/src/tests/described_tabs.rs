//! The described World tab, Inspector and Settings, and their binds.
use super::*;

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
