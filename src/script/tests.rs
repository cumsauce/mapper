//! The map functions scripts get beyond reading and writing entities.
use crate::{BrushOperation, Entity, EntityKind, Project, shaping};

fn brush(id: &str, size: [f32; 3], at: [f32; 3]) -> Entity {
    let mut entity = Entity::new(
        id,
        id,
        EntityKind::Brush {
            operation: BrushOperation::Add,
            size,
            material: None,
            targets: vec![],
            mapping: Default::default(),
            faces: Default::default(),
            shape: Default::default(),
        },
    );
    entity.transform.translation = at;
    entity
}

const SCRIPT: &str = r#"
local function near(a, b) return math.abs(a - b) < 1e-3 end
assert(#selection == 1 and selection[1] == "box", "selection")

local s = map.space()
assert(s:bounds().max[2] > 5, "bounds")
local hit = s:raycast({0, 10, 0}, {0, -1, 0})
assert(hit.entity_id == "floor" and near(hit.position[2], 1) and near(hit.normal[2], 1), "raycast")
assert(s:raycast({0, 10, 0}, {0, -1, 0}, 2) == nil, "raycast max")
assert(s:ground(2, 2).entity_id == "box", "ground")
assert(map.space({without = {"box"}}):ground(2, 2).entity_id == "floor", "without")
assert(s:closest({0, 3, 0}).entity_id == "floor", "closest")
assert(#s:unavailable() == 0, "unavailable")

map.shape({op = "drop", ids = {"box"}})
assert(near(map.get("box").transform.translation[2], 1.5), "drop")
assert(map.measure("floor", "box").measurement.distance_m < 1e-3, "measure")
assert(map.section("y", 0.5).total_segments > 0, "section")
assert(map.route({from = {-3, 1, -3}, to = {3, 1, -3}}).computed_reachable, "route")
assert(#map.spawns().checks == 0, "spawns")
assert(not pcall(map.assets), "assets need a saved map")

local e = map.patch("box", {group = "props", transform = {translation = {3, 1.5, 3}}})
assert(e.group == "props" and e.transform.scale[1] == 1, "patch")
assert(not pcall(map.patch, "box", {revision = 4}), "patch refuses")
assert(#map.find({group = "props"}) == 1, "find group")
assert(#map.find({kind = "brush", area = {min = {2.5, 2.5}, max = {4, 4}}}) == 1, "find area")
assert(#map.find({name = "FLO"}) == 1, "find name")
map.unset("box", {"group"})
assert(map.get("box").group == nil, "unset")

local w = map.world()
w.clear_color = {1, 0, 0}
map.set_world(w)
assert(map.world().clear_color[1] == 1, "world")

local t = {translation = {1, 1, 1}, rotation = {0.3, 1, -0.2}, scale = {2, 2, 2}}
local p = geo.untransform(geo.transform({1, 2, 3}, t), t)
assert(near(p[1], 1) and near(p[2], 2) and near(p[3], 3), "untransform")

map.shape({op = "terrain_create", id = "hill", center = {0, 0, 40}, size = {4, 4}, spacing = 1})
assert(near(terrain.height("hill", 0, 40), 0), "terrain.height")
assert(terrain.height("hill", 0, 0) == nil, "off the terrain")
-- Heights written at 0.5 m read back, and fold away once flat again.
map.shape({op = "terrain_heights", id = "hill", origin = {-1, 39}, spacing = 0.5, width = 3, depth = 3,
    heights = {0, 0.2, 0, 0.2, 0.6, 0.2, 0, 0.2, 0}})
local back = terrain.samples("hill", {-1, 39}, 0.5, 3, 3)
assert(#back == 9 and near(back[5], 0.6) and near(back[2], 0.2), "terrain.samples")
assert(not pcall(terrain.samples, "hill", {-9, 0}, 1, 2, 2), "samples off the terrain")
map.shape({op = "terrain_heights", id = "hill", origin = {-1, 39}, spacing = 0.5, width = 3, depth = 3,
    heights = {0, 0, 0, 0, 0, 0, 0, 0, 0}})
map.shape({op = "terrain_simplify", id = "hill"})
assert(next(map.get("hill").kind.tiles or {}) == nil, "simplify folds the flat tiles")
"#;

#[test]
fn scripts_sense_patch_find_and_set_the_world() {
    let mut project = Project::new("t");
    for entity in [
        brush("floor", [10., 1., 10.], [0., 0.5, 0.]),
        brush("box", [1., 1., 1.], [2., 5., 2.]),
    ] {
        project.entities.insert(entity.id.clone(), entity);
    }
    let ops: Vec<shaping::ShapeOp> = serde_json::from_value(serde_json::json!([
        {"op": "script", "source": SCRIPT, "selection": ["box"]}
    ]))
    .unwrap();
    let shaped = shaping::apply_in(&project, None, &ops).unwrap();
    assert_eq!(shaped.world.map(|w| w.clear_color), Some([1., 0., 0.]));
    let moved = shaped
        .commands
        .iter()
        .find_map(|c| match c {
            crate::Command::Put { entity } if entity.id == "box" => Some(entity),
            _ => None,
        })
        .expect("the box moved");
    assert_eq!(moved.transform.translation, [3., 1.5, 3.]);
    assert_eq!(moved.group, None);
    // `apply` has no way to return the world, so it refuses.
    assert!(shaping::apply(&project, &ops).is_err());
}

/// A script op is repeatable and boxed in, whatever it builds.
#[test]
fn a_script_op_is_repeatable_and_boxed_in() {
    let mut editor = crate::Editor::new(Project::new("t")).unwrap();
    let row = "for i = 1, args.count do
        map.put({id = `{args.id}-{i}`, transform = {translation = {i * 3, 0, 0}},
                 kind = {type = 'brush', operation = 'add', size = {2, 2, 2}}})
    end";
    let apply = |project: &Project, source: &str| {
        let ops = serde_json::from_value::<Vec<_>>(serde_json::json!([
            {"op": "script", "source": source, "args": {"id": "row", "count": 3}, "seed": 4}
        ]))
        .unwrap();
        shaping::apply(project, &ops)
    };
    let commands = apply(&editor.project, row).unwrap();
    assert_eq!(commands.len(), 3);
    editor.apply(commands).unwrap();
    // Running it again changes nothing, and it can take things away.
    assert!(apply(&editor.project, row).unwrap().is_empty());
    let removed = apply(&editor.project, "map.delete(map.list('brush')[1].id)").unwrap();
    assert!(matches!(removed[..], [crate::Command::Delete { .. }]));
    for escape in [
        "io.open('/etc/passwd')",
        "os.execute('true')",
        "require('x')",
        "while true do end",
        "map.shape({op = 'script', source = ''})",
    ] {
        assert!(apply(&editor.project, escape).is_err(), "{escape}");
    }
}

/// `json` reads and writes plain data in every sandbox.
#[test]
fn json_round_trips() {
    let found = crate::script::run_report(
        &Project::new("t"),
        r#"return function()
            local v = json.decode('{"a": [1, 2.5, "x"], "b": {"c": true}}')
            assert(v.a[2] == 2.5 and v.a[3] == "x" and v.b.c == true)
            assert(not pcall(json.decode, "{nope"))
            return { back = json.decode(json.encode(v)) }
        end"#,
        &Default::default(),
        &serde_json::json!({}),
    )
    .unwrap();
    assert_eq!(found["back"]["a"][1], 2.5);
}

#[test]
fn a_time_limit_stops_a_script_and_leaves_a_quick_one_alone() {
    let lua = mlua::Lua::new();
    let over = std::rc::Rc::new(std::cell::Cell::new(false));
    let asked = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let (is_over, count) = (over.clone(), asked.clone());
    crate::script::limit_time(&lua, "out of time", move || {
        count.set(count.get() + 1);
        is_over.get()
    });
    let sum: f64 = lua
        .load("local s = 0 for i = 1, 100000 do s += i end return s")
        .eval()
        .unwrap();
    assert_eq!(sum, 5000050000.);
    // The clock is looked at now and then, not at every turn of the loop.
    assert!(asked.get() > 10 && asked.get() < 10_000, "{}", asked.get());
    over.set(true);
    let error = lua.load("while true do end").exec().unwrap_err();
    assert!(error.to_string().contains("out of time"), "{error}");
    // Once over, every interrupt stops it: a caught error gets no further.
    let before = asked.get();
    let error = lua
        .load("pcall(function() while true do end end) for i = 1, 10 do end")
        .exec()
        .unwrap_err();
    assert!(error.to_string().contains("out of time"), "{error}");
    assert!(asked.get() - before < 16, "{}", asked.get() - before);
}
