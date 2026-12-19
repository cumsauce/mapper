//! Luau scripts that build maps from the same primitives the MCP service
//! offers. A script runs once and leaves ordinary entities behind; maps never
//! store or re-run it, so opening a shared map runs nothing. It is sandboxed:
//! no files, network or processes, with limits on time and memory. `require`
//! only reaches the sources handed in, which are a plugin's `lib` folder.
use crate::{Entity, Project, Transform, shaping::ShapeOp};
use mlua::{Lua, LuaSerdeExt, Value, VmState, serde::SerializeOptions};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    time::{Duration, Instant},
};

pub(crate) mod json;
mod senses;
pub(crate) use senses::{LUAU as SENSES, SHAPES};

const TIME: Duration = Duration::from_secs(20);
/// A plugin test runs many ops in one script, often on a loaded machine
/// running every test file at once: it gets longer than one op.
const TEST_TIME: Duration = Duration::from_secs(300);
const MEMORY: usize = 256 << 20;

/// Whole numbers become integers, which counts and indices need.
fn whole(value: &mut serde_json::Value) {
    match value {
        serde_json::Value::Number(n) => {
            if let Some(f) = n
                .as_f64()
                .filter(|f| n.is_f64() && f.fract() == 0. && f.abs() < 9e15)
            {
                *value = serde_json::Value::from(f as i64);
            }
        }
        serde_json::Value::Array(items) => items.iter_mut().for_each(whole),
        serde_json::Value::Object(map) => map.values_mut().for_each(whole),
        _ => {}
    }
}

pub(crate) fn read(lua: &Lua, value: Value) -> mlua::Result<serde_json::Value> {
    let mut json: serde_json::Value = lua.from_value(value)?;
    whole(&mut json);
    Ok(json)
}

pub(crate) fn give<T: serde::Serialize + ?Sized>(lua: &Lua, value: &T) -> mlua::Result<Value> {
    let options = SerializeOptions::new()
        .serialize_none_to_null(false)
        .serialize_unit_to_null(false);
    // Through JSON, so tables look as they do over MCP.
    let json = serde_json::to_value(value).map_err(mlua::Error::external)?;
    lua.to_value_with(&json, options)
}

/// What a script, plugin tool, op or report finds besides the shared
/// natives (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau("map.get", "(id: string) -> Entity?", "One entity, or nil."),
    crate::api::luau(
        "map.has",
        "(id: string) -> boolean",
        "Whether an entity exists, without reading it.",
    ),
    crate::api::luau(
        "map.list",
        "(kind: string?) -> {Entity}",
        "All entities, or those of one kind such as `\"road\"`.",
    ),
    crate::api::luau(
        "map.put",
        "(entity: NewEntity) -> ()",
        "Add or replace. `id` and `kind` are required; `name`, `revision` and transform fields may be left out.",
    ),
    crate::api::luau(
        "map.delete",
        "(id: string) -> boolean",
        "Remove an entity; whether it existed.",
    ),
    crate::api::luau(
        "map.shape",
        "(op: ShapeOp) -> ()",
        "Run one shaping op or plugin op, such as `drop` or `road` (not `script` or a `plugin` tool run).",
    ),
    crate::api::luau(
        "plugin.data",
        "(name: string) -> {[string]: any}",
        "The merged object of the plugins' JSON data file `name` (such as `roads.json`), or empty.",
    ),
    crate::api::luau(
        "generated.data",
        "(name: string) -> any",
        "A named result of the generators for the map as it stands, such as `lanes`.",
    ),
    crate::api::luau(
        "generated.warnings",
        "() -> {string}",
        "What the generators warn about for the map as it stands.",
    ),
    crate::api::luau(
        "generated.meshes",
        "(spec: { entity: string?, material: string?, far: boolean?, uvs: boolean? }?) -> { { entity: string, material: string?, detail: string, positions: {Vec3}, indices: {number}, uvs: {{number}}? } }",
        "The triangles the map draws as it stands, generated ones included: those of `entity` (an ID, or an owner's ID before `#`), whose material starts with `material`; `far` adds distant levels, `uvs` the texture coordinates.",
    ),
    crate::api::luau(
        "generated.coincident",
        "() -> { { entity_a: string, material_a: string?, entity_b: string, material_b: string?, area_m2: number, triangles: number, at: Vec3, facing: Vec3 } }",
        "Faces the map draws that face the same way within 2 mm of one plane and overlap, so they z-fight (what `audit_map` reports as `coincident_faces`), the pairs of meshes with the most overlap first.",
    ),
    crate::api::luau(
        "generated.entities",
        "(kind: string?) -> {Entity}",
        "The entities the generators make of the map as it stands (IDs `owner#...`), of one kind's `type` if given.",
    ),
    crate::api::luau(
        "generated.surfaces",
        "(spec: { entity: string?, material: string? }?, uv: {number}?) -> { { entity: string, material: string?, layers: { { name: string, tile: number, texels: number } }, sample: { color: Vec3, normal: Vec3, roughness: number, metallic: number } } }",
        "The procedural surfaces of the meshes `generated.meshes` would give: each layer's material and texel bytes, and the surface sampled at `uv` meters (default `{0, 0}`). Meshes with plain materials are left out.",
    ),
    crate::api::luau(
        "generated.export_error",
        "() -> string?",
        "Why the map as it stands would not export, or nil when it would. Nothing is exported; a saved map is checked in its own folder.",
    ),
    crate::api::luau(
        "plugin.report",
        "(id: string, args: {[string]: any}?) -> any",
        "What a plugin report (as `plugin_report` runs it) tells of the map as it stands.",
    ),
    crate::api::luau(
        "plugin.check",
        "(kind: {type: string, [string]: any}) -> string?",
        "Why an entity kind does not fit its plugin's schema and validator, or nil when it fits.",
    ),
    crate::api::luau(
        "require",
        "(name: string) -> any",
        "A module from the plugin's `lib` folder, loaded once.",
    ),
    crate::api::luau(
        "args",
        "{[string]: any}",
        "The op's or tool's arguments, checked.",
    ),
    crate::api::luau(
        "run",
        "string?",
        "In a plugin tool, the name of the run; otherwise nil.",
    ),
];

/// An entity from a table that may leave out what has a usual value.
fn entity(project: &Project, mut json: serde_json::Value) -> Result<Entity, String> {
    let map = json.as_object_mut().ok_or("an entity is a table")?;
    let id = map
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("an entity needs an id")?
        .to_owned();
    let old = project.entities.get(&id);
    map.entry("name").or_insert_with(|| id.clone().into());
    map.insert("revision".into(), old.map_or(0, |e| e.revision).into());
    let mut transform =
        serde_json::to_value(old.map_or_else(Transform::default, |e| e.transform.clone()))
            .map_err(|e| e.to_string())?;
    if let Some(given) = map.get("transform").and_then(|v| v.as_object()) {
        for (key, value) in given {
            transform[key] = value.clone();
        }
    }
    map.insert("transform".into(), transform);
    serde_json::from_value(json).map_err(|e| format!("entity `{id}`: {e}"))
}

/// What a script can change, shared by the `map` functions and the natives.
pub(crate) type State<'a> = RefCell<(&'a mut Project, &'a mut BTreeSet<String>)>;

/// What runs: a chunk, or a plugin op's entry, which returns `function(args)`.
enum Program<'a> {
    Chunk(&'a str),
    Op(&'a str),
    Report(&'a str),
    /// A `deleted` hook: `function(deleted, group)`, which may return ops.
    Hook {
        source: &'a str,
        deleted: &'a serde_json::Value,
        group: Option<&'a str>,
    },
}

/// Runs a script against the project, noting what it changed.
pub fn run(
    project: &mut Project,
    source: &str,
    args: &serde_json::Value,
    seed: u64,
    modules: &BTreeMap<String, String>,
    // The plugin run being made, which tools use to name what they make.
    run_id: Option<&str>,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    execute(
        project,
        Program::Chunk(source),
        args,
        seed,
        modules,
        run_id,
        touched,
        TIME,
    )
    .map(|_| ())
    .map_err(|e| format!("script: {e}"))
}

thread_local! {
    /// While a plugin test runs, when it must finish: the ops it runs share
    /// its time rather than each having [`TIME`].
    static TEST_END: std::cell::Cell<Option<Instant>> = const { std::cell::Cell::new(None) };
}

/// Runs a plugin op: `source` returns `function(args)`, which is called with
/// the op's arguments. Errors raised with `error(text, 0)` come back as `text`.
pub fn run_op(
    project: &mut Project,
    source: &str,
    modules: &BTreeMap<String, String>,
    args: &serde_json::Value,
    seed: u64,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    execute(
        project,
        Program::Op(source),
        args,
        seed,
        modules,
        None,
        touched,
        TEST_END
            .get()
            .map_or(TIME, |end| end.saturating_duration_since(Instant::now())),
    )
    .map(|_| ())
    .map_err(|e| message(&e))
}

/// The modules a script reaches and those loaded so far.
struct Requires {
    modules: BTreeMap<String, String>,
    loaded: mlua::Table,
    /// The `require` of the modules under each `@plugin/` prefix.
    by_prefix: std::cell::RefCell<BTreeMap<String, mlua::Function>>,
}

/// How many interrupts pass between looks at the clock.
const LOOK_EVERY: u32 = 256;

/// Stops whatever `lua` runs with `message` once `over` says its time is up.
/// Luau interrupts a script at every call and every turn of a loop, far too
/// often to read a clock each time (that alone was a tenth of generating a
/// town), so `over` is asked once in [`LOOK_EVERY`] interrupts, and at every
/// one after it said yes, so a script that catches the error gets no further.
pub fn limit_time(lua: &Lua, message: &'static str, over: impl Fn() -> bool + 'static) {
    let count = std::cell::Cell::new(0u32);
    let tripped = std::cell::Cell::new(false);
    lua.set_interrupt(move |_| {
        count.set(count.get().wrapping_add(1));
        if !count.get().is_multiple_of(LOOK_EVERY) && !tripped.get() {
            return Ok(VmState::Continue);
        }
        tripped.set(over());
        if tripped.get() {
            Err(mlua::Error::runtime(message))
        } else {
            Ok(VmState::Continue)
        }
    });
}

/// Sets `require` for a script reaching `modules` (see
/// [`crate::plugin::registry::Active::modules`]): a name is a module of the
/// script's own plugin (`road/axis`) or another's (`@city/road/axis`). A
/// module loaded as `@city/...` reaches its own plugin's modules by their
/// plain names, so a dependency's code runs as it does in its plugin.
pub(crate) fn install_require(lua: &Lua, modules: &BTreeMap<String, String>) -> mlua::Result<()> {
    let state = std::rc::Rc::new(Requires {
        modules: modules.clone(),
        loaded: lua.create_table()?,
        by_prefix: Default::default(),
    });
    let root = requirer(lua, &state, String::new())?;
    lua.globals().set("require", root)
}

/// The `require` of the modules under `prefix` (`@city/`, or none).
fn requirer(
    lua: &Lua,
    state: &std::rc::Rc<Requires>,
    prefix: String,
) -> mlua::Result<mlua::Function> {
    let state = state.clone();
    lua.create_function(move |lua, name: String| {
        let mut full = if name.starts_with('@') {
            name
        } else {
            format!("{prefix}{name}")
        };
        // A plugin's own module is in the map as `x` and as `@own/x`: one
        // module, so one loaded copy, whichever way it is asked for.
        if let Some((_, plain)) = full.strip_prefix('@').and_then(|r| r.split_once('/'))
            && state
                .modules
                .get(plain)
                .is_some_and(|s| Some(s) == state.modules.get(&full))
        {
            full = plain.to_owned();
        }
        let known: Value = state.loaded.get(full.as_str())?;
        if !known.is_nil() {
            return Ok(known);
        }
        let source = state.modules.get(&full).ok_or_else(|| {
            let hint = full
                .strip_prefix('@')
                .and_then(|rest| rest.split_once('/'))
                .map(|(plugin, _)| {
                    format!(" (is `{plugin}` in use, and among the plugin's `depends`?)")
                })
                .unwrap_or_default();
            mlua::Error::runtime(format!("no module `{full}`{hint}"))
        })?;
        let mut chunk = lua.load(source.as_str()).set_name(full.as_str());
        // A dependency's module gets its own `require`, for its plain names.
        if let Some((plugin, _)) = full.strip_prefix('@').and_then(|r| r.split_once('/')) {
            let own = format!("@{plugin}/");
            let existing = state.by_prefix.borrow().get(&own).cloned();
            let require = match existing {
                Some(f) => f,
                None => {
                    let made = requirer(lua, &state, own.clone())?;
                    state.by_prefix.borrow_mut().insert(own, made.clone());
                    made
                }
            };
            let env = lua.create_table()?;
            env.set("require", require)?;
            let meta = lua.create_table()?;
            meta.set("__index", lua.globals())?;
            env.set_metatable(Some(meta))?;
            chunk = chunk.set_environment(env);
        }
        let made: Value = chunk.eval()?;
        state.loaded.set(full, made.clone())?;
        Ok(made)
    })
}

/// Runs a plugin's `migrate` hook on one entity (as JSON) of a map saved
/// with schema `from`: the entity as the next schema stores it, or none to
/// keep it. Sandboxed with no map, like a validator.
pub fn run_migration(
    source: &str,
    modules: &BTreeMap<String, String>,
    entity: &serde_json::Value,
    from: u32,
) -> Result<Option<serde_json::Value>, String> {
    let lua = Lua::new();
    lua.set_memory_limit(MEMORY).map_err(|e| e.to_string())?;
    let run = || -> mlua::Result<Option<serde_json::Value>> {
        crate::geom::install(&lua)?;
        json::install(&lua)?;
        let geo = crate::geom::geo(&lua)?;
        lua.globals().set("geo", geo)?;
        install_require(&lua, modules)?;
        lua.sandbox(true)?;
        let started = Instant::now();
        limit_time(&lua, "the migration ran for too long", move || {
            started.elapsed() > TIME
        });
        let function: mlua::Function = lua.load(source).set_name("migrate").eval()?;
        let found: Value = function.call((give(&lua, entity)?, from))?;
        if found.is_nil() {
            return Ok(None);
        }
        read(&lua, found).map(Some)
    };
    run().map_err(|e| message(&e))
}

/// Runs a plugin test written as an op, with [`TEST_TIME`] to finish.
pub fn run_test(
    project: &mut Project,
    source: &str,
    modules: &BTreeMap<String, String>,
    args: &serde_json::Value,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let outer = TEST_END.replace(Some(Instant::now() + TEST_TIME));
    let result = execute(
        project,
        Program::Op(source),
        args,
        0,
        modules,
        None,
        touched,
        TEST_TIME,
    );
    TEST_END.set(outer);
    result.map(|_| ()).map_err(|e| message(&e))
}

/// Runs a plugin's `deleted` hook: `source` returns `function(deleted,
/// group)`, called with the entities a delete removed. Returns the ops it
/// asks for, to run after it.
pub fn run_hook(
    project: &mut Project,
    source: &str,
    modules: &BTreeMap<String, String>,
    deleted: &[Entity],
    group: Option<&str>,
    touched: &mut BTreeSet<String>,
) -> Result<Vec<ShapeOp>, String> {
    let deleted = serde_json::to_value(deleted).map_err(|e| e.to_string())?;
    let found = execute(
        project,
        Program::Hook {
            source,
            deleted: &deleted,
            group,
        },
        &serde_json::Value::Null,
        0,
        modules,
        None,
        touched,
        TIME,
    )
    .map_err(|e| message(&e))?;
    match found {
        serde_json::Value::Null => Ok(Vec::new()),
        // Luau cannot tell an empty list from an empty table.
        serde_json::Value::Object(map) if map.is_empty() => Ok(Vec::new()),
        ops => serde_json::from_value(ops).map_err(|e| format!("the hook's ops: {e}")),
    }
}

/// Runs a plugin report: `source` returns `function(args)`, whose table comes
/// back as JSON. The project is not changed.
pub fn run_report(
    project: &Project,
    source: &str,
    modules: &BTreeMap<String, String>,
    args: &serde_json::Value,
) -> Result<serde_json::Value, String> {
    // A report may run reports (`plugin.report`), but not without end.
    let depth = REPORTS.get();
    if depth >= MAX_REPORTS {
        return Err(format!("reports nest more than {MAX_REPORTS} deep"));
    }
    REPORTS.set(depth + 1);
    let _back = Unnest;
    let mut copy = project.clone();
    let mut touched = BTreeSet::new();
    execute(
        &mut copy,
        Program::Report(source),
        args,
        0,
        modules,
        None,
        &mut touched,
        TIME,
    )
    .map_err(|e| message(&e))
}

/// The text of an error, without the wrapping of callbacks and tracebacks.
fn message(error: &mlua::Error) -> String {
    match error {
        mlua::Error::CallbackError { cause, .. } => message(cause),
        mlua::Error::RuntimeError(text) => text
            .split("\nstack traceback")
            .next()
            .unwrap_or_default()
            .to_owned(),
        mlua::Error::WithContext { cause, .. } => message(cause),
        other => other.to_string(),
    }
}

#[allow(clippy::too_many_arguments)]
fn execute(
    project: &mut Project,
    program: Program,
    args: &serde_json::Value,
    seed: u64,
    modules: &BTreeMap<String, String>,
    run_id: Option<&str>,
    touched: &mut BTreeSet<String>,
    time: Duration,
) -> mlua::Result<serde_json::Value> {
    let lua = Lua::new();
    lua.set_memory_limit(MEMORY)?;
    let started = Instant::now();
    limit_time(&lua, "the script ran for too long", move || {
        started.elapsed() > time
    });
    let root = crate::shaping::root();
    let state: State = RefCell::new((project, touched));
    lua.scope(|scope| {
        let map = lua.create_table()?;
        map.set(
            "get",
            scope.create_function(|lua, id: String| match state.borrow().0.entities.get(&id) {
                Some(found) => give(lua, found),
                None => Ok(Value::Nil),
            })?,
        )?;
        map.set(
            "has",
            scope
                .create_function(|_, id: String| Ok(state.borrow().0.entities.contains_key(&id)))?,
        )?;
        map.set(
            "list",
            scope.create_function(|lua, kind: Option<String>| {
                let state = state.borrow();
                let found: Vec<&Entity> = state
                    .0
                    .entities
                    .values()
                    .filter(|e| {
                        kind.as_deref()
                            .is_none_or(|k| crate::generate::tag(&e.kind) == k)
                    })
                    .collect();
                give(lua, &found)
            })?,
        )?;
        map.set(
            "put",
            scope.create_function(|lua, value: Value| {
                let json = read(lua, value)?;
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                let made = entity(project, json).map_err(mlua::Error::runtime)?;
                touched.insert(made.id.clone());
                project.entities.insert(made.id.clone(), made);
                Ok(())
            })?,
        )?;
        map.set(
            "delete",
            scope.create_function(|_, id: String| {
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                let found = project.entities.remove(&id).is_some();
                touched.insert(id);
                Ok(found)
            })?,
        )?;
        map.set(
            "shape",
            scope.create_function(|lua, value: Value| {
                let op: ShapeOp =
                    serde_json::from_value(read(lua, value)?).map_err(mlua::Error::external)?;
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                crate::shaping::nested(project, &op, touched).map_err(mlua::Error::runtime)
            })?,
        )?;
        // `plugin.data(name)`: the merged JSON data files plugins carry.
        let plugin = lua.create_table()?;
        plugin.set(
            "data",
            lua.create_function(|lua, name: String| give(lua, &crate::plugin::data_file(&name)))?,
        )?;
        plugin.set(
            "report",
            scope.create_function(|lua, (id, args): (String, Option<Value>)| {
                let args = match args {
                    Some(v) => read(lua, v)?,
                    None => serde_json::json!({}),
                };
                let active = crate::plugin::registry::active();
                let report = active
                    .report(&id)
                    .ok_or_else(|| mlua::Error::runtime(format!("no report `{id}`")))?;
                let found = crate::script::run_report(
                    state.borrow().0,
                    &report.source,
                    &report.modules,
                    &args,
                )
                .map_err(mlua::Error::runtime)?;
                give(lua, &found)
            })?,
        )?;
        plugin.set(
            "check",
            lua.create_function(|lua, kind: Value| {
                let kind = read(lua, kind)?;
                Ok(match crate::EntityKind::from_value(kind) {
                    Err(e) => Some(e.to_string()),
                    Ok(crate::EntityKind::Custom { kind, data }) => {
                        crate::generate::check(&kind, &data).err()
                    }
                    Ok(_) => None,
                })
            })?,
        )?;
        lua.globals().set("plugin", plugin)?;
        // `generated.data(name)` and `generated.warnings()`: what the
        // generators make of the map as it stands.
        let generated = lua.create_table()?;
        generated.set(
            "data",
            scope.create_function(|lua, name: String| {
                give(
                    lua,
                    &crate::generate::lower_data(state.borrow().0).get(&name),
                )
            })?,
        )?;
        generated.set(
            "warnings",
            scope.create_function(|lua, ()| {
                give(lua, &crate::generate::lower(state.borrow().0).1)
            })?,
        )?;
        generated.set(
            "meshes",
            scope.create_function(|lua, spec: Option<Value>| {
                let spec: MeshSpec = match spec {
                    Some(v) => {
                        serde_json::from_value(read(lua, v)?).map_err(mlua::Error::external)?
                    }
                    None => MeshSpec::default(),
                };
                let state = state.borrow();
                let scene = crate::geometry::evaluate_levels(state.0, spec.far)
                    .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                give(lua, &spec.pick(&scene.meshes))
            })?,
        )?;
        generated.set(
            "coincident",
            scope.create_function(|lua, ()| {
                let state = state.borrow();
                let scene = crate::geometry::evaluate(state.0)
                    .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                give(
                    lua,
                    &crate::diagnostics::coincident::coincident(&scene.meshes),
                )
            })?,
        )?;
        generated.set(
            "entities",
            scope.create_function(|lua, kind: Option<String>| {
                let state = state.borrow();
                let (lowered, _) = crate::generate::lower(state.0);
                let found: Vec<&Entity> = lowered
                    .entities
                    .values()
                    .filter(|e| e.id.contains('#'))
                    .filter(|e| {
                        kind.as_deref()
                            .is_none_or(|k| crate::generate::tag(&e.kind) == k)
                    })
                    .collect();
                give(lua, &found)
            })?,
        )?;
        let surface_root = root.clone();
        let surface_state = &state;
        generated.set(
            "surfaces",
            scope.create_function(move |lua, (spec, uv): (Option<Value>, Option<[f32; 2]>)| {
                let pick: SurfaceSpec = match spec {
                    Some(v) => {
                        serde_json::from_value(read(lua, v)?).map_err(mlua::Error::external)?
                    }
                    None => SurfaceSpec::default(),
                };
                let spec = MeshSpec {
                    entity: pick.entity,
                    material: pick.material,
                    ..MeshSpec::default()
                };
                let state = surface_state.borrow();
                let scene = crate::geometry::evaluate(state.0)
                    .map_err(|e| mlua::Error::runtime(e.to_string()))?;
                let mut found = Vec::new();
                for mesh in scene.meshes.iter().filter(|m| spec.keeps(m)) {
                    let Ok(Some(crate::material::Surface::Procedural(surface))) =
                        crate::material::surface(
                            state.0,
                            mesh,
                            surface_root.as_deref().unwrap_or(std::path::Path::new(".")),
                        )
                    else {
                        continue;
                    };
                    let p = surface.sample(uv.unwrap_or([0., 0.]));
                    found.push(serde_json::json!({
                        "entity": mesh.entity_id,
                        "material": mesh.material,
                        "layers": surface.slots.iter().map(|l| serde_json::json!({
                            "name": l.name, "tile": l.tile, "texels": l.base.len(),
                        })).collect::<Vec<_>>(),
                        "sample": {
                            "color": p.color, "normal": p.normal,
                            "roughness": p.roughness, "metallic": p.metallic,
                        },
                    }));
                }
                give(lua, &found)
            })?,
        )?;
        let (export_root, export_state) = (root.clone(), &state);
        generated.set(
            "export_error",
            scope.create_function(move |_, ()| {
                let state = export_state.borrow();
                // A saved map is checked in its own folder, so its linked
                // models resolve; an unsaved one in a scratch folder.
                if let Some(root) = &export_root {
                    return Ok(crate::export::validate_project_export(
                        state.0,
                        root,
                        &root.join("map.bsn"),
                    )
                    .err());
                }
                let dir = std::env::temp_dir().join(format!(
                    "mapper-export-check-{}-{}",
                    std::process::id(),
                    EXPORT_CHECKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
                ));
                std::fs::create_dir_all(&dir).map_err(mlua::Error::external)?;
                let found =
                    crate::export::validate_project_export(state.0, &dir, &dir.join("map.bsn"))
                        .err();
                std::fs::remove_dir_all(&dir).ok();
                Ok(found)
            })?,
        )?;
        lua.globals().set("generated", generated)?;
        let geo = crate::geom::geo(&lua)?;
        lua.globals().set("geo", geo)?;
        crate::geom::install(&lua)?;
        json::install(&lua)?;
        crate::geom::terrain::install(&lua, scope, &state)?;
        senses::install(scope, &state, &root, &map)?;
        let globals = lua.globals();
        install_require(&lua, modules)?;
        crate::plugin::assets::install(&lua, crate::plugin::assets::from_active())?;
        globals.set("map", map)?;
        globals.set("run", run_id)?;
        globals.set("selection", crate::shaping::selection())?;
        let args = give(&lua, args)?;
        globals.set("args", args.clone())?;
        let math: mlua::Table = globals.get("math")?;
        math.get::<mlua::Function>("randomseed")?
            .call::<()>(seed as f64)?;
        // From here the standard library is read-only.
        lua.sandbox(true)?;
        match program {
            Program::Chunk(source) => lua
                .load(source)
                .set_name("script")
                .exec()
                .map(|()| serde_json::Value::Null),
            Program::Op(source) => lua
                .load(source)
                .set_name("op")
                .eval::<mlua::Function>()?
                .call::<()>(args)
                .map(|()| serde_json::Value::Null),
            Program::Report(source) => {
                let found: Value = lua
                    .load(source)
                    .set_name("report")
                    .eval::<mlua::Function>()?
                    .call(args)?;
                read(&lua, found)
            }
            Program::Hook {
                source,
                deleted,
                group,
            } => {
                let found: Value = lua
                    .load(source)
                    .set_name("hook")
                    .eval::<mlua::Function>()?
                    .call((give(&lua, deleted)?, group))?;
                read(&lua, found)
            }
        }
    })
}

#[cfg(test)]
mod tests;

/// Which meshes `generated.surfaces` samples.
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct SurfaceSpec {
    entity: Option<String>,
    material: Option<String>,
}

/// Which drawn meshes `generated.meshes` gives.
#[derive(serde::Deserialize, Default)]
#[serde(default, deny_unknown_fields)]
struct MeshSpec {
    entity: Option<String>,
    material: Option<String>,
    far: bool,
    uvs: bool,
}

impl MeshSpec {
    fn keeps(&self, m: &crate::geometry::EvaluatedMesh) -> bool {
        self.entity
            .as_deref()
            .is_none_or(|id| m.entity_id == id || m.entity_id.starts_with(&format!("{id}#")))
            && self
                .material
                .as_deref()
                .is_none_or(|p| m.material.as_deref().is_some_and(|mat| mat.starts_with(p)))
    }

    fn pick(&self, meshes: &[crate::geometry::EvaluatedMesh]) -> Vec<serde_json::Value> {
        meshes
            .iter()
            .filter(|m| self.keeps(m))
            .map(|m| {
                let mut v = serde_json::json!({
                    "entity": m.entity_id,
                    "material": m.material,
                    "detail": format!("{:?}", m.detail).to_lowercase(),
                    "positions": m.positions,
                    "indices": m.indices,
                });
                if self.uvs {
                    v["uvs"] = serde_json::json!(m.uvs);
                }
                v
            })
            .collect()
    }
}

/// Numbers each `generated.export_error` call's scratch folder.
static EXPORT_CHECKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// Reports running on this thread, one inside another.
const MAX_REPORTS: usize = 8;

thread_local! {
    static REPORTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Ends a report's nesting, even when it panics.
struct Unnest;

impl Drop for Unnest {
    fn drop(&mut self) {
        REPORTS.set(REPORTS.get().saturating_sub(1));
    }
}
