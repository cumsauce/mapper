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
mod bounds;
mod cache;
mod check;
pub(crate) mod draw;
mod lower;
mod reach;

pub(crate) use cache::tag;
pub use check::{check, normalize};
pub(crate) use lower::generated;
pub use lower::{lower, lower_data};

use crate::{Entity, Project, instance::Placement, plugin::KindDoc};
use mlua::{Lua, VmState};
use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
    time::{Duration, Instant},
};

const TIME: Duration = Duration::from_secs(60);

/// How many parts a sharded generator runs as: fixed, so its output is the
/// same on any machine, and enough to fill most machines' cores.
pub const SHARDS: u32 = 8;

/// One run of a generator: of one entity (`only`, for per-entity ones) and
/// one part of the work (`shard`: index from 1, and count).
#[derive(Clone, Copy)]
pub(crate) struct Job<'a> {
    pub only: Option<&'a Entity>,
    pub shard: (u32, u32),
}

impl Job<'_> {
    pub(crate) const WHOLE: Self = Job {
        only: None,
        shard: (1, 1),
    };
}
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
    /// Whether it runs as [`SHARDS`] parts side by side (`shards`).
    pub shards: bool,
    /// What each kind is, its schema, example and solidity (`kind_docs`).
    pub docs: BTreeMap<String, KindDoc>,
    /// Source of the `validate` script: `function(kind, data)` returning
    /// what is wrong, or nil.
    pub validator: Option<String>,
    /// Sources of the kinds' own validators (`kinds/<kind>.luau`):
    /// `function(data, kind)`, run instead of `validator` for that kind.
    pub kind_validators: BTreeMap<String, String>,
    /// Files export writes from what it publishes (`exports`).
    pub exports: Vec<crate::plugin::ExportDecl>,
}

/// What a generator made.
#[derive(Default)]
pub struct Output {
    pub entities: Vec<Entity>,
    pub(crate) placements: Vec<Placement>,
    /// Pieces placed by name, built once (`out.piece`).
    pub(crate) pieces: crate::instance::Pieces,
    pub warnings: Vec<String>,
    pub stand_ins: BTreeSet<String>,
    /// Named results other code reads, such as `lanes` and `signals`.
    pub data: BTreeMap<String, serde_json::Value>,
}

/// The hash of a generator's scripts, which keys its cached results.
pub fn script_hash(generator: &Generator) -> u64 {
    cache::script(generator)
}

/// Whether some generator builds this kind.
pub fn handles(kind: &str) -> bool {
    with(kind, |_| ()).is_some()
}

/// Runs `look` on the generator that builds `kind`, of the plugins in use.
fn with<T>(kind: &str, look: impl FnOnce(&Generator) -> T) -> Option<T> {
    let active = crate::plugin::registry::active();
    active
        .generators()
        .map(|(g, _)| g)
        .find(|g| g.kinds.iter().any(|k| k == kind))
        .map(look)
}

/// What the generator building `kind` says about it.
pub fn kind_doc(kind: &str) -> Option<KindDoc> {
    with(kind, |g| g.docs.get(kind).cloned()).flatten()
}

/// Whether entities of `kind` are solid in a game without colliders of their
/// own (`solid` in the kind's declaration).
pub fn solid(kind: &str, data: &serde_json::Map<String, serde_json::Value>) -> bool {
    kind_doc(kind).is_some_and(|doc| {
        doc.solid
            && !doc
                .solid_unless
                .iter()
                .any(|(field, values)| data.get(field).is_some_and(|value| values.contains(value)))
    })
}

/// The distant level of detail `kind` declares (`far`), if any.
pub fn far(kind: &str) -> Option<crate::plugin::Far> {
    kind_doc(kind).and_then(|doc| doc.far)
}

/// The files the generators in use ask export to write.
pub fn exports() -> Vec<crate::plugin::ExportDecl> {
    crate::plugin::registry::active()
        .generators()
        .flat_map(|(g, _)| g.exports.iter().cloned())
        .collect()
}

/// Runs every generator whose kinds appear in the project. Results come from
/// the cache when the inputs a generator read are unchanged.
pub fn generate(project: &Project) -> Output {
    let mut total = Output::default();
    let inputs = cache::Inputs::new(project);
    for (generator, hash) in crate::plugin::registry::active().generators() {
        cache::generate(&inputs, generator, *hash, &mut total);
    }
    total
}

#[cfg(test)]
pub(crate) fn run(project: &Project, generator: &Generator) -> Result<Output, String> {
    if generator.shards {
        let parts: Vec<Job> = (1..=SHARDS)
            .map(|i| Job {
                only: None,
                shard: (i, SHARDS),
            })
            .collect();
        return cache::joined(run_each(project, generator, &parts)).map(|(made, _)| made);
    }
    run_each(project, generator, &[Job::WHOLE])
        .pop()
        .expect("one run")
        .map(|(made, _)| made)
}

/// Runs a generator once per item of `each` in one Luau state, so modules
/// load once. With `Some(entity)`, `ctx.entities` of the generator's own kinds
/// yields just that entity. Each result carries what else the run read.
/// Runs `generator` once for each of `each` like [`run_each`], the jobs in
/// batches spread over every core, a Luau VM per batch: per-entity jobs read
/// the map and write only their own output, so they do not depend on each
/// other. The results come back in `each`'s order.
fn run_spread<'a>(
    project: &'a Project,
    generator: &Generator,
    each: &[Job<'a>],
) -> Vec<Result<(Output, cache::Reads), String>> {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    if each.len() < 2 || threads < 2 {
        return run_each(project, generator, each);
    }
    // Several batches a core, so one slow entity does not hold the rest up,
    // and few enough that setting up a VM stays a small part.
    let size = each.len().div_ceil(threads * 3).max(1);
    let batches: Vec<&[Job]> = each.chunks(size).collect();
    #[cfg(test)]
    let asker = std::thread::current().id();
    // The plugins in use may be this thread's own (an operation's project).
    let plugins = crate::plugin::registry::active();
    let done = crate::parallel::map(&batches, |batch| {
        #[cfg(test)]
        let before = RUNS.get();
        let results = crate::plugin::registry::with_active(plugins.clone(), || {
            run_each(project, generator, batch)
        });
        // Runs a worker made count on the thread that asked, for the
        // cache tests (a batch run on the asking thread counted itself).
        #[cfg(test)]
        let ran = if std::thread::current().id() == asker {
            0
        } else {
            RUNS.get() - before
        };
        #[cfg(not(test))]
        let ran = 0;
        (results, ran)
    });
    let mut out = Vec::with_capacity(each.len());
    for (results, ran) in done {
        #[cfg(test)]
        RUNS.set(RUNS.get() + ran);
        #[cfg(not(test))]
        let _ = ran;
        out.extend(results);
    }
    out
}

fn run_each<'a>(
    project: &'a Project,
    generator: &Generator,
    each: &[Job<'a>],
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
    let shard = Rc::new(std::cell::Cell::new((1, 1)));
    let setup = lua.set_memory_limit(MEMORY).and_then(|_| {
        lua.scope(|scope| {
            let ctx = api::install(
                &lua,
                scope,
                api::Input {
                    project,
                    only: only.clone(),
                    shard: shard.clone(),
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
                only.set(one.only);
                shard.set(one.shard);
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
mod luau_tests;
#[cfg(test)]
mod tests;
