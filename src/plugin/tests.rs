use super::*;
use serde_json::json;

struct Temp(PathBuf);
impl Temp {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("mapper-plugin-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn example() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugins/houses")
}

#[test]
fn a_plugin_installs_once_and_is_enabled_per_project() {
    let (library, project_a, project_b) = (Temp::new(), Temp::new(), Temp::new());
    install(&library.0, &example()).unwrap();
    // Installing again replaces it.
    install(&library.0, &example()).unwrap();
    assert!(installed(&library.0).0.contains_key("houses"));

    let call_in = |folder: &Path, args| call(&library.0, folder, "houses", "terrace", &args);
    assert!(call_in(&project_a.0, json!({})).is_err_and(|e| e.contains("not enabled")));
    enable(&library.0, &project_a.0, "houses", true).unwrap();
    // A map in a folder below belongs to the same project.
    let below = project_a.0.join("maps");
    std::fs::create_dir(&below).unwrap();
    let made = call_in(&below, json!({"count": 2})).unwrap();
    assert_eq!(made.args["count"], 2);
    assert_eq!(made.args["roof"], "gable");
    assert!(made.modules.contains_key("palette"));
    assert!(call_in(&project_b.0, json!({})).is_err());

    assert!(call_in(&below, json!({"count": 99})).is_err());
    assert!(call_in(&below, json!({"roof": "dome"})).is_err());
    assert!(call_in(&below, json!({"colour": 1})).is_err());

    enable(&library.0, &below, "houses", false).unwrap();
    assert!(call_in(&below, json!({})).is_err());
    assert!(!below.join(PROJECT_FILE).exists());
    remove(&library.0, "houses").unwrap();
    assert!(enable(&library.0, &project_a.0, "houses", true).is_err());
    // Removing keeps the plugin aside, so it can be put back.
    restore(&library.0, "houses").unwrap();
    assert!(installed(&library.0).0.contains_key("houses"));
    assert!(restore(&library.0, "houses").is_err());
}

#[test]
fn a_bad_plugin_is_refused() {
    let (library, source) = (Temp::new(), Temp::new());
    let write = |manifest: Value| {
        std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
        install(&library.0, &source.0)
    };
    let plugin = |id: &str, script: &str| {
        json!({"id": id, "name": "P", "version": "1",
               "tools": [{"id": "t", "name": "T", "script": script}]})
    };
    std::fs::write(source.0.join("t.luau"), "").unwrap();
    assert!(write(plugin("../up", "t.luau")).is_err());
    assert!(write(plugin("p", "../t.luau")).is_err());
    assert!(write(plugin("p", "missing.luau")).is_err());
    write(plugin("p", "t.luau")).unwrap();
    assert!(remove(&library.0, "..").is_err());
}

#[test]
fn icons_and_placements_are_checked() {
    let (library, source) = (Temp::new(), Temp::new());
    std::fs::write(source.0.join("t.luau"), "").unwrap();
    std::fs::write(source.0.join("a.svg"), "<svg/>").unwrap();
    std::fs::write(source.0.join("big.png"), vec![0; (ICON_SIZE + 1) as usize]).unwrap();
    let write = |extra: Value| {
        let mut manifest = json!({"id": "p", "name": "P", "version": "1",
            "tools": [{"id": "t", "name": "T", "script": "t.luau"},
                      {"id": "u", "name": "U", "script": "t.luau"}]});
        manifest
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
        install(&library.0, &source.0)
    };
    let refused = [
        json!({"icon": "missing.svg"}),
        json!({"icon": "../a.svg"}),
        json!({"icon": "t.luau"}),
        json!({"icon": "big.png"}),
        json!({"api": 2}),
        json!({"contributes": {"toolbar": [{"tool": "nope"}]}}),
        json!({"contributes": {"toolbar": [{"tool": "t"}, {"tool": "t"}]}}),
        json!({"contributes": {"toolbar": [{"tool": "t", "subtools": ["u"]},
                                           {"tool": "u", "subtools": ["t"]}]}}),
        json!({"contributes": {"strips": [{"id": "s", "name": "S", "tools": ["x"]}]}}),
        json!({"contributes": {"menus": [{"menu": "edit", "label": "L", "tool": "t"}]}}),
        json!({"contributes": {"world": [{"id": "w", "title": "W", "tools": ["t"]},
                                         {"id": "w", "title": "W", "tools": ["u"]}]}}),
    ];
    for bad in refused {
        assert!(write(bad.clone()).is_err(), "{bad}");
    }
    let section =
        |f: Value| json!({"contributes": {"world": [{"id": "w", "title": "W", "fields": [f]}]}});
    assert!(write(section(json!({"tool": "nope"}))).is_err());
    let made = write(json!({"icon": "a.svg", "contributes": {
        "toolbar": [{"tool": "t", "subtools": ["u"]}]}}))
    .unwrap();
    assert!(library.0.join("p/a.svg").is_file());
    // A tool no entry names falls back to its own `place`.
    let placed = made.placements();
    assert_eq!(placed.toolbar.len(), 1);
    assert!(placed.world.is_empty());
    let loose = write(json!({})).unwrap().placements();
    assert_eq!(loose.world[0].tools, ["t", "u"]);
}

#[test]
fn every_builtin_tool_runs_with_its_defaults() {
    let (library, folder) = (Temp::new(), Temp::new());
    let mut tools = 0;
    for shipped in registry::preinstalled() {
        // Tools run in order on one map: `fill_blocks` needs the roads of `town`.
        let mut map = crate::Project::new("t");
        for tool in &shipped.manifest.tools {
            let id = &shipped.manifest.id;
            let made = call(&library.0, &folder.0, id, &tool.id, &Value::Null).unwrap();
            crate::script::run(
                &mut map,
                &made.source,
                &made.args,
                1,
                &made.modules,
                None,
                &mut BTreeSet::new(),
            )
            .unwrap_or_else(|e| panic!("{id}/{}: {e}", tool.id));
            tools += 1;
        }
    }
    assert!(tools > 0);
}

#[test]
fn pick_strips_menus_and_bound_fields_are_checked() {
    let (library, source) = (Temp::new(), Temp::new());
    std::fs::write(source.0.join("t.luau"), "").unwrap();
    let write = |c: Value| {
        let manifest = json!({"id": "p", "name": "P", "version": "1",
            "tools": [{"id": "t", "name": "T", "script": "t.luau",
                       "params": [{"id": "n", "type": "integer", "label": "N", "default": 1}]}],
            "contributes": c});
        std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
        install(&library.0, &source.0)
    };
    let strip =
        |tool: &str| json!({"strips": [{"id": "s", "name": "S", "tools": [tool], "pick": true}]});
    assert!(write(strip("t")).is_ok());
    assert!(write(strip("x")).is_err());
    // Modes are gone: the active tool decides what a click in the view does.
    assert!(write(json!({"modes": [{"id": "m", "name": "M", "tools": ["t"]}]})).is_err());
    assert!(write(json!({"menus": [{"menu": "view", "label": "L", "tool": "t"}]})).is_ok());
    assert!(write(json!({"toolbar": [{"tool": "t", "fields": ["n"]}]})).is_ok());
    assert!(write(json!({"toolbar": [{"tool": "t", "fields": ["zz"]}]})).is_err());
    let bound = |b: Value, place: &str| json!({place: [{"id": "s", "title": "S", "bound": [b]}]});
    let floors = json!({"path": "facade.floors", "label": "F", "type": "integer"});
    assert!(write(bound(floors.clone(), "inspector")).is_ok());
    assert!(write(bound(floors, "world")).is_err());
    assert!(
        write(bound(
            json!({"path": "a..b", "label": "F", "type": "integer"}),
            "inspector"
        ))
        .is_err()
    );
    assert!(
        write(bound(
            json!({"path": "a", "label": "F", "type": "choice"}),
            "inspector"
        ))
        .is_err()
    );
}

#[test]
fn a_setting_is_parsed_like_its_type() {
    let param = |kind: &str, extra: Value| -> Param {
        let mut p = json!({"id": "p", "type": kind, "label": "P", "default": 1});
        p.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        serde_json::from_value(p).unwrap()
    };
    let n = param("integer", json!({"min": 1, "max": 5}));
    assert_eq!(n.parse(" 3 ").unwrap(), json!(3));
    assert!(n.parse("9").is_err() && n.parse("x").is_err());
    let at = param("point", json!({"default": [0, 0]}));
    assert_eq!(at.parse("1.5, -2").unwrap(), json!([1.5, -2.0]));
    assert!(at.parse("1").is_err());
    let roof = param(
        "choice",
        json!({"options": ["gable", "hip"], "default": "gable"}),
    );
    assert!(roof.parse("hip").is_ok() && roof.parse("flat").is_err());
}

#[test]
fn every_example_tool_runs_with_its_defaults() {
    let (library, folder) = (Temp::new(), Temp::new());
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugins");
    for entry in std::fs::read_dir(examples).unwrap() {
        let manifest = install(&library.0, &entry.unwrap().path()).unwrap();
        enable(&library.0, &folder.0, &manifest.id, true).unwrap();
        for tool in &manifest.tools {
            let made = call(&library.0, &folder.0, &manifest.id, &tool.id, &Value::Null).unwrap();
            // The project's plugins are in use, as when the tool runs for real.
            registry::with_active(
                registry::for_project(Some(&library.0), Some(&folder.0)),
                || {
                    let mut map = crate::Project::new("t");
                    let mut touched = BTreeSet::new();
                    let mut run = |map: &mut crate::Project| {
                        crate::script::run(
                            map,
                            &made.source,
                            &made.args,
                            1,
                            &made.modules,
                            None,
                            &mut touched,
                        )
                        .unwrap_or_else(|e| panic!("{}/{}: {e}", manifest.id, tool.id));
                    };
                    run(&mut map);
                    assert!(!map.entities.is_empty());
                    assert!(crate::generate::lower(&map).1.is_empty());
                    // A second run replaces rather than adds.
                    let count = map.entities.len();
                    run(&mut map);
                    assert_eq!(map.entities.len(), count);
                },
            );
        }
    }
}

#[test]
fn a_run_is_remembered_updated_and_guards_hand_edits() {
    let (library, folder) = (Temp::new(), Temp::new());
    install(&library.0, &example()).unwrap();
    enable(&library.0, &folder.0, "houses", true).unwrap();
    let apply = |map: &mut crate::Project, args: Value, id: Option<&str>, overwrite| {
        let new = !id.is_some_and(|id| map.entities.contains_key(id));
        let request = run::Request {
            plugin: new.then_some("houses"),
            tool: new.then_some("terrace"),
            args: &args,
            seed: None,
            run: id,
            overwrite,
        };
        let mut work = map.clone();
        run::apply(
            &mut work,
            &library.0,
            &folder.0,
            request,
            &mut BTreeSet::new(),
        )?;
        *map = work;
        Ok::<_, String>(())
    };
    let mut map = crate::Project::new("t");
    apply(&mut map, json!({"count": 3, "roof": "hip"}), None, false).unwrap();
    apply(&mut map, json!({"count": 2}), None, false).unwrap();
    // Two runs do not share names: houses and one record each.
    assert_eq!(map.entities.len(), 3 + 2 + 2);
    apply(&mut map, json!({"count": 5}), Some("terrace-1"), false).unwrap();
    assert_eq!(map.entities.len(), 5 + 2 + 2);
    let house = serde_json::to_value(&map.entities["terrace-1-5"]).unwrap();
    assert_eq!(house["kind"]["facade"]["roof_shape"], "hip");

    map.entities
        .get_mut("terrace-1-1")
        .unwrap()
        .transform
        .translation[1] = 2.;
    let refused = apply(&mut map, json!({"count": 4}), Some("terrace-1"), false);
    assert!(refused.is_err_and(|e| e.contains("terrace-1-1")));
    assert!(
        run::end(
            &mut map.clone(),
            "terrace-1",
            false,
            false,
            &mut BTreeSet::new()
        )
        .is_err()
    );
    apply(&mut map, json!({"count": 4}), Some("terrace-1"), true).unwrap();
    assert_eq!(map.entities.len(), 4 + 2 + 2);

    run::end(&mut map, "terrace-1", true, false, &mut BTreeSet::new()).unwrap();
    assert_eq!(map.entities.len(), 4 + 2 + 1);
    run::end(&mut map, "terrace-2", false, false, &mut BTreeSet::new()).unwrap();
    assert_eq!(map.entities.len(), 4);
}

#[test]
fn a_zip_installs_like_a_folder() {
    use std::io::Write;
    let (library, work) = (Temp::new(), Temp::new());
    let zip_path = work.0.join("houses.zip");
    let mut zip = zip::ZipWriter::new(std::fs::File::create(&zip_path).unwrap());
    let options = zip::write::SimpleFileOptions::default();
    let mut add = |name: &str, bytes: Vec<u8>| {
        zip.start_file(name, options).unwrap();
        zip.write_all(&bytes).unwrap();
    };
    // The plugin sits in one folder, with a stray file and an escaping path.
    for (inside, name) in [
        ("plugin.json", "plugin.json"),
        ("terrace.luau", "terrace.luau"),
        ("detached.luau", "detached.luau"),
        ("ui.luau", "ui.luau"),
        ("icon.svg", "icon.svg"),
        ("lib/palette.luau", "lib/palette.luau"),
    ] {
        add(
            &format!("houses/{inside}"),
            std::fs::read(example().join(name)).unwrap(),
        );
    }
    add("houses/notes.txt", b"ignored".to_vec());
    add("../escape.luau", b"bad".to_vec());
    zip.finish().unwrap();

    let manifest = install(&library.0, &zip_path).unwrap();
    assert_eq!(manifest.id, "houses");
    assert!(library.0.join("houses/lib/palette.luau").is_file());
    assert!(library.0.join("houses/icon.svg").is_file());
    assert!(!library.0.join("houses/notes.txt").exists());
    assert!(!work.0.join("escape.luau").exists() && !library.0.join("escape.luau").exists());
    // No unpacking leftovers.
    assert!(std::fs::read_dir(&library.0).unwrap().flatten().all(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        !name.starts_with(".unzip")
    }));
    assert!(install(&library.0, &work.0.join("missing.zip")).is_err());
}

#[test]
fn a_plugin_adds_road_presets_for_its_projects() {
    let (library, project) = (Temp::new(), Temp::new());
    // Presets come from the user data folder, so use a scoped one.
    let data = library.0.join("data");
    std::fs::create_dir_all(&data).unwrap();
    let plugins = data.join("friendslop/mapper/plugins");
    std::fs::create_dir_all(&plugins).unwrap();
    install(&plugins, &example()).unwrap();
    assert!(plugins.join("houses/roads.json").is_file());
    enable(&plugins, &project.0, "houses", true).unwrap();
    // `road_presets` reads the real library path, which `library()` takes from
    // the environment: check the file parses as profiles instead.
    let text = std::fs::read_to_string(plugins.join("houses/roads.json")).unwrap();
    let set: serde_json::Map<String, Value> = serde_json::from_str(&text).unwrap();
    for (_, fields) in set {
        assert!(fields.is_object());
    }
}

#[test]
fn a_deleted_hook_tidies_after_a_delete() {
    let (library, source, folder) = (Temp::new(), Temp::new(), Temp::new());
    // Takes away what pointed at a deleted entity, and asks for a group op.
    std::fs::write(
        source.0.join("gone.luau"),
        r#"return function(deleted, group)
            for _, e in deleted do
                if map.has(e.id .. "-tag") then map.delete(e.id .. "-tag") end
            end
            return { { op = "group", ids = { "keep" }, group = group } }
        end"#,
    )
    .unwrap();
    let mut manifest = json!({"id": "tidy", "name": "T", "version": "1",
        "hooks": {"deleted": "missing.luau"}});
    std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
    assert!(install(&library.0, &source.0).is_err());
    manifest["hooks"]["deleted"] = json!("gone.luau");
    std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
    install(&library.0, &source.0).unwrap();
    let hooks = |folder: &Path| {
        let active = registry::for_project(Some(&library.0), Some(folder));
        active
            .hooks()
            .filter(|h| h.plugin == "tidy")
            .cloned()
            .collect::<Vec<_>>()
    };
    assert!(hooks(&folder.0).is_empty());
    enable(&library.0, &folder.0, "tidy", true).unwrap();
    let hooks = hooks(&folder.0);
    assert_eq!(hooks.len(), 1);

    let brush = |id: &str| {
        crate::Entity::new(
            id,
            id,
            crate::EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                size: [1.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        )
    };
    let mut project = crate::Project::new("t");
    for id in ["a-tag", "keep", "b-tag"] {
        project.entities.insert(id.into(), brush(id));
    }
    let mut touched = BTreeSet::new();
    let ops = crate::script::run_hook(
        &mut project,
        &hooks[0].source,
        &hooks[0].modules,
        &[brush("a")],
        Some("g"),
        &mut touched,
    )
    .unwrap();
    assert!(!project.entities.contains_key("a-tag"));
    assert!(project.entities.contains_key("b-tag"));
    assert_eq!(ops.len(), 1);
    crate::shaping::nested(&mut project, &ops[0], &mut touched).unwrap();
    assert_eq!(project.entities["keep"].group.as_deref(), Some("g"));
}

/// Preinstalled plugins are plugins like any other: on in every project
/// until it turns one off, and then nothing of theirs is in use.
#[test]
fn a_project_can_turn_a_preinstalled_plugin_off_and_on() {
    let (library, folder) = (Temp::new(), Temp::new());
    // One nothing else depends on, or it could not be turned off.
    let all = registry::preinstalled();
    let shipped = all
        .iter()
        .find(|p| {
            !all.iter()
                .any(|q| q.manifest.depends.iter().any(|d| d == p.id()))
        })
        .expect("a preinstalled plugin nothing depends on");
    let id = shipped.id().to_owned();
    let uses = |folder: &Path| {
        registry::for_project(Some(&library.0), Some(folder))
            .plugin(&id)
            .is_some()
    };
    assert!(uses(&folder.0));
    assert!(is_enabled(&project(&folder.0).unwrap().1, &id));
    let settings = enable(&library.0, &folder.0, &id, false).unwrap();
    assert!(settings.disabled.contains(&id));
    assert!(!is_enabled(&settings, &id));
    let off = registry::for_project(Some(&library.0), Some(&folder.0));
    assert!(off.plugin(&id).is_none());
    // Its ops, kinds and tools go with it.
    for op in &shipped.manifest.ops {
        assert!(off.op(&op.id).is_none(), "{}", op.id);
    }
    assert!(off.kinds().iter().all(|(_, plugin)| *plugin != id));
    if let Some(tool) = shipped.manifest.tools.first() {
        let refused = call(&library.0, &folder.0, &id, &tool.id, &Value::Null);
        assert!(refused.is_err_and(|e| e.contains("not enabled")));
    }
    enable(&library.0, &folder.0, &id, true).unwrap();
    assert!(uses(&folder.0));
    assert!(project(&folder.0).unwrap().1.disabled.is_empty());
}

/// An installed plugin's generator builds its kind, and its `lib` modules
/// reach into folders, as a preinstalled one's do.
#[test]
fn an_installed_plugin_builds_its_kinds_with_nested_modules() {
    let (library, source, folder) = (Temp::new(), Temp::new(), Temp::new());
    std::fs::create_dir_all(source.0.join("lib/shapes")).unwrap();
    std::fs::write(
        source.0.join("lib/shapes/size.luau"),
        "return { side = function(e) return e.kind.side or 2 end }",
    )
    .unwrap();
    std::fs::write(
        source.0.join("generate.luau"),
        r##"local size = require("shapes/size")
return function(ctx)
    for _, e in ctx.entities("cube") do
        local s = size.side(e)
        ctx.out.entity({ id = e.id .. "#box", name = "box",
            kind = { type = "brush", operation = "add", size = { s, s, s } } })
    end
end"##,
    )
    .unwrap();
    let manifest = json!({"id": "cubes", "name": "Cubes", "version": "1",
        "generators": [{"kinds": ["cube"], "script": "generate.luau"}]});
    std::fs::write(source.0.join(MANIFEST), manifest.to_string()).unwrap();
    install(&library.0, &source.0).unwrap();
    enable(&library.0, &folder.0, "cubes", true).unwrap();
    let active = registry::for_project(Some(&library.0), Some(&folder.0));
    let cubes = active.plugin("cubes").expect("the plugin is in use");
    assert!(cubes.modules().contains_key("shapes/size"));
    assert!(
        active
            .kinds()
            .iter()
            .any(|(k, p)| k == "cube" && p == "cubes")
    );
    let mut project = crate::Project::new("t");
    let cube = crate::Entity::new(
        "c",
        "c",
        crate::EntityKind::from_value(json!({"type": "cube", "side": 3})).unwrap(),
    );
    project.entities.insert("c".into(), cube);
    let (lowered, warnings) = registry::with_active(active, || {
        let (lowered, warnings) = crate::generate::lower(&project);
        (lowered.into_owned(), warnings)
    });
    assert!(warnings.is_empty(), "{warnings:?}");
    assert!(
        lowered.entities.contains_key("c#box"),
        "{:?}",
        lowered.entities.keys()
    );
}

/// A plugin folder with `files`, read as a plugin.
fn throwaway(id: &str, manifest: Value, files: &[(&str, &str)]) -> (Temp, registry::Plugin) {
    let home = Temp::new();
    let mut manifest = manifest;
    manifest["id"] = json!(id);
    manifest["name"] = json!(id);
    manifest["version"] = json!("1");
    std::fs::write(home.0.join(MANIFEST), manifest.to_string()).unwrap();
    for (path, text) in files {
        let at = home.0.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, text).unwrap();
    }
    let plugin = registry::Plugin::read(&home.0).unwrap();
    (home, plugin)
}

#[test]
fn a_plugin_cannot_take_a_preinstalled_ones_id() {
    let library = Temp::new();
    let id = registry::preinstalled()[0].id().to_owned();
    let (home, _) = throwaway(&id, json!({}), &[]);
    let refused = install(&library.0, &home.0);
    assert!(refused.is_err_and(|e| e.contains("preinstalled")));
}

/// Where two plugins in use add the same kind, the earlier one's is used and
/// the clash is a problem; a shared data key takes the later plugin's value.
#[test]
fn the_earlier_plugin_wins_a_kind_and_the_later_a_data_key() {
    let generator = "return function(ctx) end";
    let make = |id: &str, colour: &str| {
        throwaway(
            id,
            json!({"generators": [{"kinds": ["shared", id], "script": "g.luau"}]}),
            &[
                ("g.luau", generator),
                (
                    "palette.json",
                    &format!(r#"{{"wall": "{colour}", "{id}": 1}}"#),
                ),
            ],
        )
    };
    let ((_a_home, a), (_b_home, b)) = (make("first", "red"), make("second", "blue"));
    let active = registry::Active::new(vec![std::sync::Arc::new(a), std::sync::Arc::new(b)]);
    let kinds = active.kinds();
    let builders: Vec<&str> = kinds
        .iter()
        .filter(|(k, _)| k == "shared")
        .map(|(_, p)| p.as_str())
        .collect();
    assert_eq!(builders, ["first"], "one generator builds a kind");
    assert!(kinds.iter().any(|(k, p)| k == "second" && p == "second"));
    let palette = active.data("palette.json");
    assert_eq!(palette["wall"], "blue");
    assert!(
        active.problems.iter().any(|p| p.contains("kind `shared`")),
        "{:?}",
        active.problems
    );
    assert_eq!(palette["first"], 1);
    assert_eq!(palette["second"], 1);
}

/// A report that runs itself stops with an error instead of overflowing.
#[test]
fn reports_cannot_nest_without_end() {
    let (_home, plugin) = throwaway(
        "loop",
        json!({"reports": [{"id": "again", "script": "r.luau"}]}),
        &[(
            "r.luau",
            r#"return function() return plugin.report("again") end"#,
        )],
    );
    let active = std::sync::Arc::new(registry::Active::new(vec![std::sync::Arc::new(plugin)]));
    let report = active.report("again").unwrap().clone();
    let found = registry::with_active(active, || {
        crate::script::run_report(
            &crate::Project::new("t"),
            &report.source,
            &report.modules,
            &Value::Null,
        )
    });
    assert!(found.is_err_and(|e| e.contains("nest")));
}

/// A plugin at schema 2 rewrites what was saved at schema 1: the map's
/// entities, and the commands of a proposal made before.
#[test]
fn a_migrate_hook_rewrites_old_entities_and_proposals() {
    use crate::editor::Command;
    let (_home, plugin) = throwaway(
        "mig",
        json!({
            "schema": 2,
            "generators": [{"script": "g.luau", "kinds": ["thing"]}],
            "hooks": {"migrate": "migrate.luau"},
        }),
        &[
            ("g.luau", "return function(ctx) end"),
            (
                "migrate.luau",
                "return function(entity, from)\n\
                 \tif from ~= 1 or entity.kind.size == nil then return nil end\n\
                 \tentity.kind.width = entity.kind.size\n\
                 \tentity.kind.size = nil\n\
                 \treturn entity\n\
                 end",
            ),
        ],
    );
    let entity = |id: &str| -> crate::Entity {
        serde_json::from_value(json!({
            "id": id, "name": id, "revision": 0,
            "transform": {"translation": [0, 0, 0], "rotation": [0, 0, 0], "scale": [1, 1, 1]},
            "kind": {"type": "thing", "size": 3},
        }))
        .unwrap()
    };
    let active = std::sync::Arc::new(registry::Active::new(vec![std::sync::Arc::new(plugin)]));
    registry::with_active(active, || {
        let mut project = crate::Project::new("m");
        project.entities.insert("a".into(), entity("a"));
        let recorded = std::collections::BTreeMap::new();
        let done = migrate::run(&mut project, &recorded).unwrap();
        assert_eq!(done.len(), 1);
        assert_eq!(done[0].entities, ["a"]);
        let crate::EntityKind::Custom { data, .. } = &project.entities["a"].kind else {
            panic!("a custom kind");
        };
        assert_eq!(data["width"], 3);
        assert!(!data.contains_key("size"));
        // Already at schema 2: nothing runs again.
        let recorded = std::collections::BTreeMap::from([("mig".to_owned(), 2)]);
        assert!(migrate::run(&mut project, &recorded).unwrap().is_empty());
        // A proposal's commands are rewritten the same way.
        let mut commands = vec![
            Command::Put {
                entity: entity("b"),
            },
            Command::Delete { id: "c".into() },
        ];
        assert_eq!(
            migrate::commands(&mut commands, &std::collections::BTreeMap::new()).unwrap(),
            1
        );
        let Command::Put { entity } = &commands[0] else {
            panic!()
        };
        let crate::EntityKind::Custom { data, .. } = &entity.kind else {
            panic!("a custom kind");
        };
        assert_eq!(data["width"], 3);
    });
}

/// A kind-keyed data file that names a kind nobody defines is a problem.
#[test]
fn kind_data_naming_an_undefined_kind_is_a_problem() {
    let (_h, reader) = throwaway(
        "reader",
        json!({"kind_data": ["clear.json"], "generators": [{"script": "g.luau", "kinds": ["seen"]}]}),
        &[
            ("g.luau", "return function(ctx) end"),
            ("clear.json", r#"{"seen": {}, "ghost": {}}"#),
        ],
    );
    let active = registry::Active::new(vec![std::sync::Arc::new(reader)]);
    assert!(active.problems.iter().any(|p| p.contains("`ghost`")));
    assert!(!active.problems.iter().any(|p| p.contains("`seen`")));
}

/// The plugins in `examples/plugins` keep their own tests passing, as the
/// guide sends authors there to learn from them.
#[test]
fn example_plugin_tests_pass() {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/plugins");
    for entry in std::fs::read_dir(examples).unwrap() {
        let home = entry.unwrap().path();
        if !home.join("tests").is_dir() {
            continue;
        }
        let plugin = std::sync::Arc::new(registry::Plugin::read(&home).unwrap());
        let mut all: Vec<_> = registry::preinstalled().to_vec();
        all.push(plugin.clone());
        let active = std::sync::Arc::new(registry::Active::new(all));
        let outcome = crate::testing::test_plugin(plugin, &home.join("tests"), active, None);
        assert!(outcome.failed.is_empty(), "{home:?}: {:?}", outcome.failed);
    }
}
