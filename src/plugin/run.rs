//! What the map remembers about a plugin run, so that it can be updated,
//! removed or detached later. The record is an entity without geometry, which
//! gives it sync, undo and review like everything else. It holds settings and
//! what was made, never code, and nothing re-runs by itself.
use crate::{Entity, EntityKind, Project};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::Path,
};

/// A fingerprint of an entity as authored, so later hand edits show.
fn mark(entity: &Entity) -> String {
    let mut plain = entity.clone();
    plain.revision = 0;
    let bytes = serde_json::to_vec(&plain).unwrap_or_default();
    Sha256::digest(bytes)
        .iter()
        .take(12)
        .map(|b| format!("{b:02x}"))
        .collect()
}

struct Record {
    plugin: String,
    tool: String,
    args: serde_json::Value,
    seed: u64,
    made: BTreeMap<String, String>,
}

fn record(project: &Project, id: &str) -> Result<Record, String> {
    match project.entities.get(id).map(|e| &e.kind) {
        Some(EntityKind::PluginRun {
            plugin,
            tool,
            args,
            seed,
            made,
        }) => Ok(Record {
            plugin: plugin.clone(),
            tool: tool.clone(),
            args: args.clone(),
            seed: *seed,
            made: made.clone(),
        }),
        _ => Err(format!("no plugin run `{id}`")),
    }
}

/// Takes away what a run made, unless some of it was changed by hand.
fn clear(
    work: &mut Project,
    id: &str,
    made: &BTreeMap<String, String>,
    overwrite: bool,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let changed: Vec<&str> = made
        .iter()
        .filter(|(made, was)| work.entities.get(*made).is_none_or(|e| mark(e) != **was))
        .map(|(made, _)| made.as_str())
        .collect();
    if !changed.is_empty() && !overwrite {
        return Err(format!(
            "run `{id}`: changed or deleted by hand since: {}. Pass overwrite to replace them, \
             or detach the run to keep them.",
            changed.join(", ")
        ));
    }
    for made in made.keys() {
        work.entities.remove(made);
        touched.insert(made.clone());
    }
    Ok(())
}

/// What a `plugin` op asks for.
pub struct Request<'a> {
    pub plugin: Option<&'a str>,
    pub tool: Option<&'a str>,
    pub args: &'a serde_json::Value,
    pub seed: Option<u64>,
    /// The run to make or update.
    pub run: Option<&'a str>,
    pub overwrite: bool,
}

/// Runs a tool, replacing what the named run made before.
pub fn apply(
    work: &mut Project,
    library: &Path,
    folder: &Path,
    request: Request,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let old = match request.run {
        Some(id) if work.entities.contains_key(id) => Some(record(work, id)?),
        _ => None,
    };
    let kept = |given: Option<&str>, had: Option<&String>, what: &str| match (given, had) {
        (Some(given), Some(had)) if given != had => {
            Err(format!("this run uses {what} `{had}`, not `{given}`"))
        }
        (given, had) => given
            .map(str::to_owned)
            .or_else(|| had.cloned())
            .ok_or_else(|| format!("give `{what}`")),
    };
    let plugin = kept(request.plugin, old.as_ref().map(|o| &o.plugin), "plugin")?;
    let tool = kept(request.tool, old.as_ref().map(|o| &o.tool), "tool")?;
    // An update keeps the settings it does not mention.
    let mut args = old
        .as_ref()
        .map_or_else(Default::default, |o| o.args.clone());
    match (args.as_object_mut(), request.args) {
        (Some(args), serde_json::Value::Object(given)) => args.extend(given.clone()),
        (None, given) => args = given.clone(),
        (_, serde_json::Value::Null) => {}
        _ => return Err("`args` is an object".into()),
    }
    let call = super::call(library, folder, &plugin, &tool, &args)?;
    let seed = request
        .seed
        .or_else(|| old.as_ref().map(|o| o.seed))
        .unwrap_or(0);
    let id = request.run.map(str::to_owned).unwrap_or_else(|| {
        (1..)
            .map(|n| format!("{tool}-{n}"))
            .find(|id| !work.entities.contains_key(id))
            .unwrap_or_default()
    });
    let before = work.clone();
    if let Some(old) = &old {
        clear(work, &id, &old.made, request.overwrite, touched)?;
    }
    let existing: BTreeSet<String> = work.entities.keys().cloned().collect();
    let mut changed = BTreeSet::new();
    crate::script::run(
        work,
        &call.source,
        &call.args,
        seed,
        &call.modules,
        Some(&id),
        &mut changed,
    )?;
    let mut made = BTreeMap::new();
    for key in &changed {
        // Remade objects keep their revision, so an unchanged one is no edit.
        if let (Some(was), Some(now)) = (before.entities.get(key), work.entities.get_mut(key)) {
            now.revision = was.revision;
        }
        if key != &id && !existing.contains(key) {
            if let Some(entity) = work.entities.get(key) {
                made.insert(key.clone(), mark(entity));
            }
        }
    }
    if existing.contains(&id) && old.is_none() {
        return Err(format!("`{id}` is already something else"));
    }
    touched.extend(changed);
    touched.insert(id.clone());
    let revision = before.entities.get(&id).map_or(0, |e| e.revision);
    let mut entry = Entity::new(
        id.clone(),
        id.clone(),
        EntityKind::PluginRun {
            plugin,
            tool,
            args: call.args,
            seed,
            made,
        },
    );
    entry.revision = revision;
    work.entities.insert(id, entry);
    Ok(())
}

/// Forgets a run, deleting what it made or leaving it as ordinary objects.
pub fn end(
    work: &mut Project,
    id: &str,
    keep: bool,
    overwrite: bool,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let old = record(work, id)?;
    if !keep {
        clear(work, id, &old.made, overwrite, touched)?;
    }
    work.entities.remove(id);
    touched.insert(id.to_owned());
    Ok(())
}
