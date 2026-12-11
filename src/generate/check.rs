//! Checking plugin-defined entities. A generator may declare, per kind, a JSON
//! Schema (`kind_docs.<kind>.schema`, checked by [`crate::plugin::schema`]),
//! and a `validate` script for what a schema cannot say. Its defaults fill in
//! the fields an entity leaves out when it is read, so a map stores every
//! field as the plugin means it.
use super::{Generator, MEMORY, with};
use crate::{plugin::schema, script::give};
use mlua::{Lua, VmState};
use serde_json::{Map, Value};
use std::{
    cell::RefCell,
    collections::HashMap,
    hash::{DefaultHasher, Hash, Hasher},
    time::{Duration, Instant},
};

/// Longest one validation may run.
const TIME: Duration = Duration::from_secs(1);
/// Remembered results past this many are dropped all at once.
const LIMIT: usize = 65_536;

fn hash(value: &Value, h: &mut DefaultHasher) {
    match value {
        Value::Null => 0u8.hash(h),
        Value::Bool(b) => (1u8, b).hash(h),
        Value::Number(n) => (2u8, n.as_f64().map(f64::to_bits)).hash(h),
        Value::String(s) => (3u8, s).hash(h),
        Value::Array(items) => {
            (4u8, items.len()).hash(h);
            items.iter().for_each(|v| hash(v, h));
        }
        Value::Object(map) => {
            (5u8, map.len()).hash(h);
            for (k, v) in map {
                k.hash(h);
                hash(v, h);
            }
        }
    }
}

/// A validator loaded into its own Luau state, or why it did not load.
type Loaded = Result<(Lua, mlua::Function), String>;

thread_local! {
    /// Loaded validators by the hash of their source.
    static SCRIPTS: RefCell<HashMap<u64, Loaded>> =
        RefCell::default();
    /// Results by the hash of validator, kind and data.
    static SEEN: RefCell<HashMap<u64, Option<String>>> = RefCell::default();
}

fn load(source: &str) -> Result<(Lua, mlua::Function), String> {
    let lua = Lua::new();
    let started = std::rc::Rc::new(std::cell::Cell::new(Instant::now()));
    let clock = started.clone();
    lua.set_interrupt(move |_| {
        if clock.get().elapsed() > TIME {
            Err(mlua::Error::runtime("the validator ran for too long"))
        } else {
            Ok(VmState::Continue)
        }
    });
    lua.set_app_data(started);
    let made = lua
        .set_memory_limit(MEMORY / 16)
        .and_then(|_| lua.sandbox(true))
        .and_then(|()| {
            lua.load(source)
                .set_name("validate")
                .eval::<mlua::Function>()
        });
    made.map(|f| (lua, f))
        .map_err(|e| format!("validator: {e}"))
}

/// Runs a generator's validator on one entity's data.
fn validate(
    generator: &Generator,
    source: &str,
    kind: &str,
    data: &Map<String, Value>,
    // A kind's own validator takes `(data, kind)`, a generator's `(kind, data)`.
    own: bool,
) -> Option<String> {
    let mut h = DefaultHasher::new();
    (generator.plugin.as_str(), source, kind).hash(&mut h);
    let script = h.finish();
    let mut h = DefaultHasher::new();
    (script, kind).hash(&mut h);
    data.iter().for_each(|(k, v)| {
        k.hash(&mut h);
        hash(v, &mut h);
    });
    let key = h.finish();
    if let Some(known) = SEEN.with(|seen| seen.borrow().get(&key).cloned()) {
        return known;
    }
    let found = SCRIPTS.with(|scripts| {
        let mut scripts = scripts.borrow_mut();
        let loaded = scripts.entry(script).or_insert_with(|| load(source));
        let (lua, function) = match loaded {
            Ok(both) => both,
            Err(error) => return Some(error.clone()),
        };
        if let Some(clock) = lua.app_data_ref::<std::rc::Rc<std::cell::Cell<Instant>>>() {
            clock.set(Instant::now());
        }
        let ran = give(lua, data).and_then(|table| {
            if own {
                function.call::<Option<String>>((table, kind))
            } else {
                function.call::<Option<String>>((kind, table))
            }
        });
        match ran {
            Ok(problem) => problem,
            Err(error) => Some(format!("validator: {error}")),
        }
    });
    SEEN.with(|seen| {
        let mut seen = seen.borrow_mut();
        if seen.len() >= LIMIT {
            seen.clear();
        }
        seen.insert(key, found.clone());
    });
    found
}

/// `Ok` when the data of an entity of `kind` fits what its plugin declares;
/// otherwise what is wrong. Kinds no generator builds are not checked.
pub fn check(kind: &str, data: &Map<String, Value>) -> Result<(), String> {
    with(kind, |generator| {
        if let Some(doc) = generator.docs.get(kind)
            && doc.schema.is_object()
        {
            // `check` reads objects; this borrows nothing it keeps.
            schema::check_map(&doc.schema, data)?;
        }
        if let Some(source) = generator.kind_validators.get(kind) {
            return validate(generator, source, kind, data, true).map_or(Ok(()), Err);
        }
        match &generator.validator {
            Some(source) => validate(generator, source, kind, data, false).map_or(Ok(()), Err),
            None => Ok(()),
        }
    })
    .unwrap_or(Ok(()))
}

/// Fills in the fields `data` leaves out with its kind's schema defaults.
pub fn normalize(kind: &str, data: &mut Map<String, Value>) {
    if let Some(doc) = super::kind_doc(kind) {
        schema::fill_map(&doc.schema, data);
    }
}
