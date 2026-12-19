//! The generator cache. A generator is pure, so its output is kept, keyed by a
//! hash of its script, the terrain and the entities it builds: per entity for
//! a `per_entity` generator, all of its kinds together otherwise. Whatever else
//! it read through `ctx.entities` and `ctx.get` is recorded and checked again
//! before a cached output is reused. A repeat `lower` of an unchanged map costs
//! about a hash of its inputs.
use super::{Generator, Job, Output, SHARDS, run_spread};
use crate::{Entity, EntityKind, Project};
use std::{
    collections::{BTreeSet, HashMap, hash_map::DefaultHasher},
    hash::{Hash, Hasher},
    mem::Discriminant,
    sync::{Arc, LazyLock, Mutex},
};

/// Entries past this many are dropped all at once.
const LIMIT: usize = 4096;

impl Clone for Output {
    fn clone(&self) -> Self {
        Output {
            entities: self.entities.clone(),
            placements: self.placements.clone(),
            pieces: self.pieces.clone(),
            warnings: self.warnings.clone(),
            stand_ins: self.stand_ins.clone(),
            data: self.data.clone(),
        }
    }
}

/// The `type` an entity is stored with.
pub(crate) fn tag(kind: &EntityKind) -> &str {
    static TAGS: LazyLock<Mutex<HashMap<Discriminant<EntityKind>, &'static str>>> =
        LazyLock::new(Mutex::default);
    if let EntityKind::Custom { kind, .. } = kind {
        return kind;
    }
    let mut tags = TAGS.lock().unwrap();
    tags.entry(std::mem::discriminant(kind)).or_insert_with(|| {
        let name = serde_json::to_value(kind)
            .ok()
            .and_then(|v| v.get("type").and_then(|t| t.as_str()).map(str::to_owned))
            .unwrap_or_default();
        Box::leak(name.into_boxed_str())
    })
}

/// What a run read besides the entities it builds.
#[derive(Clone, Default)]
pub(crate) struct Reads {
    /// `ctx.entities(kind)` calls; `None` is every entity.
    kinds: BTreeSet<Option<String>>,
    /// `ctx.get(id)` calls.
    ids: BTreeSet<String>,
    /// `ctx.near(kind, area)` calls, the area as `f64` bits.
    near: BTreeSet<(String, [u64; 4])>,
}

impl Reads {
    pub(super) fn kind(&mut self, kind: Option<&str>) {
        if !self.kinds.contains(&kind.map(str::to_owned)) {
            self.kinds.insert(kind.map(str::to_owned));
        }
    }

    pub(super) fn near(&mut self, kind: &str, area: [f64; 4]) {
        self.near.insert((kind.to_owned(), area.map(f64::to_bits)));
    }

    /// What another run read, added to these.
    pub(super) fn extend(&mut self, other: Reads) {
        self.kinds.extend(other.kinds);
        self.ids.extend(other.ids);
        self.near.extend(other.near);
    }

    pub(super) fn id(&mut self, id: &str) {
        if !self.ids.contains(id) {
            self.ids.insert(id.to_owned());
        }
    }
}

struct Sink<'h>(&'h mut DefaultHasher);

impl std::io::Write for Sink<'_> {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.write(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A hash of an entity, through the JSON a generator sees.
fn entity_hash(e: &Entity) -> u64 {
    let mut h = DefaultHasher::new();
    let _ = serde_json::to_writer(Sink(&mut h), e);
    h.finish()
}

/// A generator's script and the modules it can `require`: only those its
/// literal `require`s reach, so an edit to any other module of its plugin
/// keeps its cached results; every module when it builds a name at run time.
pub(super) fn script(g: &Generator) -> u64 {
    let mut h = DefaultHasher::new();
    (&g.entry, &g.kinds, g.per_entity).hash(&mut h);
    match super::reach::reachable(&g.entry, &g.modules) {
        Some(names) => {
            h.write_u8(1);
            names.len().hash(&mut h);
            for name in &names {
                // A name not (yet) among the modules hashes as `None`.
                (name, g.modules.get(name)).hash(&mut h);
            }
        }
        None => {
            h.write_u8(0);
            g.modules.hash(&mut h);
        }
    }
    h.finish()
}

/// A kind's entities with their plan bounds and the entities they link to.
type Placed<'a> = Vec<(&'a Entity, Option<[f64; 4]>, Vec<&'a Entity>)>;

/// The project, with each entity's `type` looked up once.
pub(super) struct Inputs<'a> {
    project: &'a Project,
    tagged: Vec<(&'a str, &'a Entity)>,
    terrain: u64,
    /// Each entity's hash, worked out when first asked for: many runs read
    /// the same entities (every building reads the terrain and the roads
    /// near it), and writing one out as JSON is the cost of a check.
    hashes: std::cell::RefCell<HashMap<*const Entity, u64>>,
    /// Each kind's entities with their plan bounds and the entities they
    /// link to, worked out when first asked for.
    bounds: std::cell::RefCell<std::collections::BTreeMap<String, std::rc::Rc<Placed<'a>>>>,
}

impl<'a> Inputs<'a> {
    pub(super) fn new(project: &'a Project) -> Self {
        let tagged: Vec<_> = project
            .entities
            .values()
            .map(|e| (tag(&e.kind), e))
            .collect();
        let mut inputs = Inputs {
            project,
            tagged,
            terrain: 0,
            hashes: Default::default(),
            bounds: Default::default(),
        };
        let mut h = DefaultHasher::new();
        for (_, e) in inputs.tagged.iter().filter(|(t, _)| *t == "terrain") {
            inputs.entity(&mut h, e);
        }
        inputs.terrain = h.finish();
        inputs
    }

    /// Feeds an entity of the project (never a copy of one, which would be
    /// taken for whatever stood where it does) to `h`.
    fn entity(&self, h: &mut DefaultHasher, e: &Entity) {
        let hash = *self
            .hashes
            .borrow_mut()
            .entry(std::ptr::from_ref(e))
            .or_insert_with(|| entity_hash(e));
        h.write_u64(hash);
    }

    /// The entities of `kind` with their plan bounds and linked entities.
    fn placed(&self, kind: &str) -> std::rc::Rc<Placed<'a>> {
        if let Some(found) = self.bounds.borrow().get(kind) {
            return found.clone();
        }
        let links = super::bounds::links_of(kind);
        let found: std::rc::Rc<Placed<'a>> = std::rc::Rc::new(
            self.tagged
                .iter()
                .filter(|(t, _)| *t == kind)
                .map(|(_, e)| {
                    let linked = serde_json::to_value(e)
                        .ok()
                        .and_then(|v| v.get("kind").cloned())
                        .map(|k| super::bounds::linked(&k, self.project, &links))
                        .unwrap_or_default();
                    (
                        *e,
                        super::bounds::plan_bounds(e, self.project, &links),
                        linked,
                    )
                })
                .collect(),
        );
        self.bounds
            .borrow_mut()
            .insert(kind.to_owned(), found.clone());
        found
    }

    /// A hash of what `reads` names, as the project has it now.
    fn stamp(&self, reads: &Reads) -> u64 {
        let mut h = DefaultHasher::new();
        for kind in &reads.kinds {
            kind.hash(&mut h);
            for (_, e) in self
                .tagged
                .iter()
                .filter(|(t, _)| kind.as_deref().is_none_or(|k| k == *t))
            {
                self.entity(&mut h, e);
            }
        }
        for (kind, bits) in &reads.near {
            (kind, bits).hash(&mut h);
            let area = bits.map(f64::from_bits);
            for (e, b, linked) in self.placed(kind).iter() {
                if b.is_some_and(|b| super::bounds::meet(b, area)) {
                    self.entity(&mut h, e);
                    for other in linked {
                        self.entity(&mut h, other);
                    }
                }
            }
        }
        for id in &reads.ids {
            id.hash(&mut h);
            match self.project.entities.get(id) {
                Some(e) => self.entity(&mut h, e),
                None => h.write_u8(0),
            }
        }
        h.finish()
    }
}

struct Entry {
    reads: Reads,
    stamp: u64,
    output: Arc<Output>,
}

static CACHE: LazyLock<Mutex<HashMap<u64, Entry>>> = LazyLock::new(Mutex::default);

/// Adds what `generator` makes of the project to `total`.
pub(super) fn generate(inputs: &Inputs, generator: &Generator, script: u64, total: &mut Output) {
    let mine: Vec<&Entity> = inputs
        .tagged
        .iter()
        .filter(|(t, _)| generator.kinds.iter().any(|k| k == t))
        .map(|(_, e)| *e)
        .collect();
    if mine.is_empty() {
        return;
    }
    let key = |only: &[&Entity]| {
        let mut h = DefaultHasher::new();
        h.write_u64(script);
        h.write_u64(inputs.terrain);
        h.write_usize(only.len());
        for e in only {
            inputs.entity(&mut h, e);
        }
        h.finish()
    };
    let jobs: Vec<(u64, Job)> = if generator.per_entity {
        mine.iter()
            .map(|e| {
                let job = Job {
                    only: Some(*e),
                    shard: (1, 1),
                };
                (key(&[e]), job)
            })
            .collect()
    } else {
        vec![(key(&mine), Job::WHOLE)]
    };
    let known: Vec<Option<Arc<Output>>> = jobs.iter().map(|(k, _)| lookup(inputs, *k)).collect();
    let stale: Vec<Job> = jobs
        .iter()
        .zip(&known)
        .filter(|(_, k)| k.is_none())
        .map(|((_, job), _)| *job)
        .collect();
    let mut fresh = if stale.is_empty() {
        Vec::new()
    } else if generator.shards {
        // One job, run as parts side by side and joined back into one.
        let parts: Vec<Job> = (1..=SHARDS)
            .map(|i| Job {
                only: None,
                shard: (i, SHARDS),
            })
            .collect();
        vec![joined(run_spread(inputs.project, generator, &parts))]
    } else {
        run_spread(inputs.project, generator, &stale)
    }
    .into_iter();
    for ((key, _), known) in jobs.iter().zip(known) {
        if let Some(output) = known {
            add(total, &output);
            continue;
        }
        match fresh.next().expect("a run per stale job") {
            Ok((made, reads)) => {
                add(total, &made);
                let stamp = inputs.stamp(&reads);
                let mut cache = CACHE.lock().unwrap();
                if cache.len() >= LIMIT {
                    cache.clear();
                }
                cache.insert(
                    *key,
                    Entry {
                        reads,
                        stamp,
                        output: Arc::new(made),
                    },
                );
            }
            Err(error) => total.warnings.push(format!(
                "plugin `{}` could not build {}: {error}",
                generator.plugin,
                generator.kinds.join(", ")
            )),
        }
    }
}

/// A sharded run's parts as one output, in shard order: the first error
/// fails it all.
pub(super) fn joined(
    parts: Vec<Result<(Output, Reads), String>>,
) -> Result<(Output, Reads), String> {
    let mut total = Output::default();
    let mut read = Reads::default();
    for part in parts {
        let (made, reads) = part?;
        add(&mut total, &made);
        read.extend(reads);
    }
    Ok((total, read))
}

/// The cached output under `key`, if what it read is unchanged.
fn lookup(inputs: &Inputs, key: u64) -> Option<Arc<Output>> {
    let (reads, stamp, output) = CACHE
        .lock()
        .unwrap()
        .get(&key)
        .map(|e| (e.reads.clone(), e.stamp, e.output.clone()))?;
    (inputs.stamp(&reads) == stamp).then_some(output)
}

fn add(total: &mut Output, made: &Output) {
    total.entities.extend(made.entities.iter().cloned());
    total.placements.extend(made.placements.iter().cloned());
    for (name, piece) in &made.pieces {
        crate::instance::add_to_piece(&mut total.pieces, name, piece.clone());
    }
    total.warnings.extend(made.warnings.iter().cloned());
    total.stand_ins.extend(made.stand_ins.iter().cloned());
    for (name, value) in &made.data {
        match total.data.get_mut(name) {
            Some(was) => join(was, value),
            None => {
                total.data.insert(name.clone(), value.clone());
            }
        }
    }
}

/// Two runs' results under one name, as when every entity of a kind publishes
/// its part: lists are joined, objects merged (lists in them joined too), and
/// anything else is the later value.
fn join(was: &mut serde_json::Value, more: &serde_json::Value) {
    use serde_json::Value;
    match (was, more) {
        (Value::Array(a), Value::Array(b)) => a.extend(b.iter().cloned()),
        (Value::Object(a), Value::Object(b)) => {
            for (k, v) in b {
                match a.get_mut(k) {
                    Some(old) => join(old, v),
                    None => {
                        a.insert(k.clone(), v.clone());
                    }
                }
            }
        }
        (was, more) => *was = more.clone(),
    }
}

#[cfg(test)]
mod join_tests {
    use serde_json::json;

    #[test]
    fn parts_of_one_result_are_joined() {
        let mut a = json!({"bays": [1], "name": "x", "more": {"n": [1]}});
        super::join(
            &mut a,
            &json!({"bays": [2], "name": "y", "more": {"n": [2], "m": 3}}),
        );
        assert_eq!(
            a,
            json!({"bays": [1, 2], "name": "y", "more": {"n": [1, 2], "m": 3}})
        );
        let mut l = json!([1]);
        super::join(&mut l, &json!([2, 3]));
        assert_eq!(l, json!([1, 2, 3]));
    }
}

#[cfg(test)]
mod script_tests {
    use super::{Generator, script};
    use std::collections::BTreeMap;

    fn generator(entry: &str, modules: &[(&str, &str)]) -> Generator {
        Generator {
            plugin: "p".into(),
            kinds: vec!["k".into()],
            entry: entry.into(),
            modules: modules
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect::<BTreeMap<_, _>>(),
            per_entity: false,
            shards: false,
            docs: Default::default(),
            validator: None,
            kind_validators: Default::default(),
            exports: Vec::new(),
        }
    }

    const ENTRY: &str = "local a = require(\"a\") -- require('b')\nreturn a";

    #[test]
    fn only_reachable_modules_key_the_script() {
        let base = script(&generator(ENTRY, &[("a", "return 1"), ("b", "return 2")]));
        // `b` is only named in a comment: editing it keeps the key.
        assert_eq!(
            base,
            script(&generator(ENTRY, &[("a", "return 1"), ("b", "return 3")]))
        );
        assert_eq!(base, script(&generator(ENTRY, &[("a", "return 1")])));
        assert_ne!(
            base,
            script(&generator(ENTRY, &[("a", "return 9"), ("b", "return 2")]))
        );
        assert_ne!(
            base,
            script(&generator(
                "return 0",
                &[("a", "return 1"), ("b", "return 2")]
            ))
        );
    }

    #[test]
    fn plain_names_in_other_plugins_resolve_there() {
        let entry = "require('@city/road')";
        let road = ("@city/road", "require('vec')");
        let base = script(&generator(entry, &[road, ("@city/vec", "1"), ("vec", "1")]));
        assert_eq!(
            base,
            script(&generator(entry, &[road, ("@city/vec", "1"), ("vec", "2")]))
        );
        assert_ne!(
            base,
            script(&generator(entry, &[road, ("@city/vec", "2"), ("vec", "1")]))
        );
    }

    #[test]
    fn built_names_key_every_module() {
        let entry = "local a = require('a') local t = require('art/' .. name)";
        assert_ne!(
            script(&generator(entry, &[("a", "1"), ("art/tree", "1")])),
            script(&generator(entry, &[("a", "1"), ("art/tree", "2")]))
        );
        // Even when the built name sits in a reached module.
        let m = |tree| [("a", "require(path)"), ("art/tree", tree)];
        assert_ne!(
            script(&generator("require('a')", &m("1"))),
            script(&generator("require('a')", &m("2")))
        );
    }
}
