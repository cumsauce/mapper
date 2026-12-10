//! Generators: entity kinds that plugins define in Luau. [`lower`] calls
//! the generator of every kind present that one builds (the built-in `city`
//! plugin builds roads, buildings, grounds and stunts), and what it
//! returns (meshes, models, lights, prefab placements, warnings and named
//! data) stands in for those entities. A kind's declared schema and validator
//! check its entities ([`check`]) and fill in their defaults ([`normalize`]). A generator sees the whole map, so a
//! road generator can read every road and node. It is pure: the same project
//! gives the same result. See `docs/generators.md`.
//!
//! The Luau API:
//!
//! - `ctx.entities(kind)` and `ctx.get(id)` read entities (same JSON as MCP),
//!   `ctx.seed(id)` is a stable hash of a name.
//! - `draw.new()` makes a mesh builder with `triangle`, `quad`, `textured`,
//!   `floor`, `wall`, `weather` and `emit(owner, name, group)`.
//! - `geo`: `triangulate`, `area`, `inside`, `seed`, `transform`.
//! - `paint.material(sheet)` names a shader material; `noise(...)`;
//!   `terrain.ground(x, z)`.
//! - `ctx.out`: `entity(table)`, `place(table)`, `warn(text)`, `stand_in(kind)`
//!   and `data(name, value)`.
pub(crate) mod api;
mod cache;
mod check;
pub(crate) mod draw;
mod lower;

pub(crate) use cache::tag;
pub use check::{check, normalize};
pub(crate) use lower::generated;
pub use lower::{lower, lower_data};

use crate::{
    Entity, Project,
    instance::Placement,
    plugin::{KindDoc, Manifest},
};
use mlua::{Lua, VmState};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    sync::{OnceLock, RwLock},
    time::{Duration, Instant},
};

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/builtin_files.rs"));
}

const TIME: Duration = Duration::from_secs(60);
const MEMORY: usize = 1 << 30;

/// A plugin's script for some entity kinds.
#[derive(Clone, Debug)]
pub struct Generator {
    pub plugin: String,
    pub kinds: Vec<String>,
    pub entry: String,
    /// Sources `require` reaches, by path under `lib/` without `.luau`.
    pub modules: BTreeMap<String, String>,
    /// Whether each entity builds on its own (`per_entity` in the manifest):
    /// it then runs, and is cached, once per entity.
    pub per_entity: bool,
    /// What each kind is, its schema, example and solidity (`kind_docs`).
    pub docs: BTreeMap<String, KindDoc>,
    /// Source of the `validate` script: `function(kind, data)` returning
    /// what is wrong, or nil.
    pub validator: Option<String>,
    /// Files export writes from what it publishes (`exports`).
    pub exports: Vec<crate::plugin::ExportDecl>,
}

/// What a generator made.
#[derive(Default)]
pub struct Output {
    pub entities: Vec<Entity>,
    pub(crate) placements: Vec<Placement>,
    pub warnings: Vec<String>,
    pub stand_ins: BTreeSet<String>,
    /// Named results other code reads, such as `lanes` and `signals`.
    pub data: BTreeMap<String, serde_json::Value>,
}

/// What the built-in plugins hold: generators and ops.
struct Shipped {
    plugins: Vec<Builtin>,
    generators: Vec<Generator>,
    ops: Vec<crate::plugin::PluginOp>,
    reports: Vec<crate::plugin::PluginReport>,
    hooks: Vec<crate::plugin::PluginHook>,
}

/// A plugin that ships inside Mapper: its manifest and every embedded file
/// (`.luau`, `.json` and `.svg`) by path inside the plugin.
pub struct Builtin {
    pub manifest: Manifest,
    pub files: BTreeMap<String, String>,
}

/// The built-in plugins. Every project has them; they are not installed or
/// removed, and place their tools in the editor like any other plugin.
pub fn builtin_plugins() -> &'static [Builtin] {
    &builtin().plugins
}

fn builtin() -> &'static Shipped {
    static SHIPPED: OnceLock<Shipped> = OnceLock::new();
    SHIPPED.get_or_init(|| {
        let mut found = Shipped {
            plugins: Vec::new(),
            generators: Vec::new(),
            ops: Vec::new(),
            reports: Vec::new(),
            hooks: Vec::new(),
        };
        let plugins: BTreeSet<&str> = embedded::FILES
            .iter()
            .filter_map(|(name, _)| name.split_once('/').map(|(plugin, _)| plugin))
            .collect();
        for plugin in plugins {
            let file = |path: &str| {
                embedded::FILES
                    .iter()
                    .find(|(name, _)| *name == format!("{plugin}/{path}"))
                    .map(|(_, text)| *text)
            };
            let Some(manifest) = file("plugin.json") else {
                continue;
            };
            let manifest: Manifest = serde_json::from_str(manifest)
                .unwrap_or_else(|e| panic!("builtin plugin `{plugin}`: {e}"));
            let modules: BTreeMap<String, String> = embedded::FILES
                .iter()
                .filter_map(|(name, text)| {
                    let rest = name.strip_prefix(&format!("{plugin}/lib/"))?;
                    let module = rest.strip_suffix(".luau")?;
                    Some((module.to_owned(), (*text).to_owned()))
                })
                .collect();
            let entry = |script: &str| {
                file(script)
                    .unwrap_or_else(|| panic!("builtin plugin `{plugin}`: no script `{script}`"))
                    .to_owned()
            };
            let prefix = format!("{plugin}/");
            found.plugins.push(Builtin {
                manifest: manifest.clone(),
                files: embedded::FILES
                    .iter()
                    .filter_map(|(name, text)| {
                        Some((name.strip_prefix(&prefix)?.to_owned(), (*text).to_owned()))
                    })
                    .collect(),
            });
            for decl in manifest.generators {
                found.generators.push(Generator {
                    plugin: plugin.to_owned(),
                    kinds: decl.kinds,
                    entry: entry(&decl.script),
                    modules: modules.clone(),
                    per_entity: decl.per_entity,
                    docs: decl.kind_docs,
                    validator: decl.validate.as_deref().map(entry),
                    exports: decl.exports,
                });
            }
            for decl in manifest.reports {
                found.reports.push(crate::plugin::PluginReport {
                    plugin: plugin.to_owned(),
                    source: entry(&decl.script),
                    decl,
                    modules: modules.clone(),
                });
            }
            if let Some(script) = &manifest.hooks.deleted {
                found.hooks.push(crate::plugin::PluginHook {
                    plugin: plugin.to_owned(),
                    source: entry(script),
                    modules: modules.clone(),
                });
            }
            for decl in manifest.ops {
                found.ops.push(crate::plugin::PluginOp {
                    plugin: plugin.to_owned(),
                    source: entry(&decl.script),
                    decl,
                    modules: modules.clone(),
                });
            }
        }
        found
    })
}

pub(crate) fn shipped() -> &'static Vec<Generator> {
    &builtin().generators
}

/// The shaping ops of the built-in plugins, which every project has.
pub fn builtin_ops() -> &'static [crate::plugin::PluginOp] {
    &builtin().ops
}

/// The `deleted` hooks of the built-in plugins, which every project runs.
pub fn builtin_hooks() -> &'static [crate::plugin::PluginHook] {
    &builtin().hooks
}

/// The reports of the built-in plugins.
pub fn builtin_reports() -> &'static [crate::plugin::PluginReport] {
    &builtin().reports
}

static INSTALLED: RwLock<Vec<(Generator, u64)>> = RwLock::new(Vec::new());

/// Sets the generators of installed plugins the open project enables.
pub fn install(generators: Vec<Generator>) {
    *INSTALLED.write().unwrap() = generators
        .into_iter()
        .map(|g| {
            let hash = cache::script(&g);
            (g, hash)
        })
        .collect();
}

/// Whether some generator builds this kind.
pub fn handles(kind: &str) -> bool {
    with(kind, |_| ()).is_some()
}

/// Runs `look` on the generator that builds `kind`: a built-in one first.
fn with<T>(kind: &str, look: impl FnOnce(&Generator) -> T) -> Option<T> {
    let builds = |g: &Generator| g.kinds.iter().any(|k| k == kind);
    if let Some(found) = shipped().iter().find(|g| builds(g)) {
        return Some(look(found));
    }
    let installed = INSTALLED.read().unwrap();
    installed
        .iter()
        .map(|(g, _)| g)
        .find(|g| builds(g))
        .map(look)
}

/// What the generator building `kind` says about it.
pub fn kind_doc(kind: &str) -> Option<KindDoc> {
    with(kind, |g| g.docs.get(kind).cloned()).flatten()
}

/// Whether entities of `kind` are solid in a game without colliders of their
/// own (`solid` in the kind's declaration).
pub fn solid(kind: &str) -> bool {
    kind_doc(kind).is_some_and(|doc| doc.solid)
}

/// The distant level of detail `kind` declares (`far`), if any.
pub fn far(kind: &str) -> Option<crate::plugin::Far> {
    kind_doc(kind).and_then(|doc| doc.far)
}

/// The files generators ask export to write: shipped ones, then installed.
pub fn exports() -> Vec<crate::plugin::ExportDecl> {
    let installed = INSTALLED.read().unwrap();
    shipped()
        .iter()
        .chain(installed.iter().map(|(g, _)| g))
        .flat_map(|g| g.exports.iter().cloned())
        .collect()
}

/// The kinds the built-in plugins define, with their plugin, in order.
pub fn builtin_kinds() -> Vec<(&'static str, &'static str)> {
    shipped()
        .iter()
        .flat_map(|g| g.kinds.iter().map(|k| (k.as_str(), g.plugin.as_str())))
        .collect()
}

/// Runs every generator whose kinds appear in the project. Results come from
/// the cache when the inputs a generator read are unchanged.
pub fn generate(project: &Project) -> Output {
    static SCRIPTS: OnceLock<Vec<u64>> = OnceLock::new();
    let hashes = SCRIPTS.get_or_init(|| shipped().iter().map(cache::script).collect());
    let mut total = Output::default();
    let inputs = cache::Inputs::new(project);
    for (generator, hash) in shipped().iter().zip(hashes) {
        cache::generate(&inputs, generator, *hash, &mut total);
    }
    for (generator, hash) in INSTALLED.read().unwrap().iter() {
        cache::generate(&inputs, generator, *hash, &mut total);
    }
    total
}

#[cfg(test)]
pub(crate) fn run(project: &Project, generator: &Generator) -> Result<Output, String> {
    run_each(project, generator, &[None])
        .pop()
        .expect("one run")
        .map(|(made, _)| made)
}

/// Runs a generator once per item of `each` in one Luau state, so modules
/// load once. With `Some(entity)`, `ctx.entities` of the generator's own kinds
/// yields just that entity. Each result carries what else the run read.
fn run_each<'a>(
    project: &'a Project,
    generator: &Generator,
    each: &[Option<&'a Entity>],
) -> Vec<Result<(Output, cache::Reads), String>> {
    let fail = |e: mlua::Error| format!("{e}");
    let mut results = Vec::new();
    let lua = Lua::new();
    let started = Rc::new(std::cell::Cell::new(Instant::now()));
    let clock = started.clone();
    lua.set_interrupt(move |_| {
        if clock.get().elapsed() > TIME {
            Err(mlua::Error::runtime("the generator ran for too long"))
        } else {
            Ok(VmState::Continue)
        }
    });
    let out = Rc::new(RefCell::new(Output::default()));
    let reads = Rc::new(RefCell::new(cache::Reads::default()));
    let only = Rc::new(std::cell::Cell::new(None));
    let setup = lua.set_memory_limit(MEMORY).and_then(|_| {
        lua.scope(|scope| {
            let ctx = api::install(
                &lua,
                scope,
                api::Input {
                    project,
                    only: only.clone(),
                    own: &generator.kinds,
                    reads: reads.clone(),
                },
                &out,
                &generator.modules,
            )?;
            lua.sandbox(true)?;
            let main: mlua::Function = lua.load(&generator.entry).set_name("generator").eval()?;
            for one in each {
                #[cfg(test)]
                RUNS.set(RUNS.get() + 1);
                only.set(*one);
                started.set(Instant::now());
                let ran = main.call::<()>(ctx.clone());
                let made = out.take();
                let read = reads.take();
                results.push(ran.map(|()| (made, read)).map_err(fail));
            }
            Ok(())
        })
    });
    if let Err(error) = setup {
        let error = fail(error);
        results.resize_with(each.len(), || Err(error.clone()));
    }
    drop(lua);
    results
}

#[cfg(test)]
thread_local! {
    /// Generator runs on this thread, for tests of the cache.
    pub(crate) static RUNS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
mod city_building_tests;
#[cfg(test)]
mod city_data_tests;
#[cfg(test)]
mod city_district_tests;
#[cfg(test)]
mod city_edit_tests;
#[cfg(test)]
mod city_export_tests;
#[cfg(test)]
mod city_lot_tests;
#[cfg(test)]
mod city_road_tests;
#[cfg(test)]
mod city_tests;
#[cfg(test)]
mod interior_tests;
#[cfg(test)]
mod luau_tests;
#[cfg(test)]
mod tests;
