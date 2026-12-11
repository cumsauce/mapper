//! Plugin UI: contributed and scripted flyouts, menus and the Luau UI API.
use super::*;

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
    let unknown = scripted("return { world = function(ctx) return ui.element end }");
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
    // `ui.<kind>` for each element kind is a field of slopkit's `ui` module.
    let lua = mlua::Lua::new();
    let kinds: Vec<String> = slopkit::element::lua::module(&lua)
        .unwrap()
        .pairs::<String, mlua::Value>()
        .map(|p| format!("ui.{}", p.unwrap().0))
        .collect();
    let declared: std::collections::BTreeSet<String> = plugin_script::LUAU
        .iter()
        .chain(plugin_view::CTX)
        .map(|i| i.name.to_owned())
        // The editor's own places get these; a plugin's never do.
        .filter(|n| !plugin_view::EDITOR_ONLY.contains(&n.as_str()))
        .chain(kinds)
        .collect();
    assert_eq!(found, declared, "{text}");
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
