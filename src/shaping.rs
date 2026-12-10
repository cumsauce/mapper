//! Terrain, mesh, UV and group operations. Each turns the current entities
//! into the ordinary edits that put the results back.
use crate::{
    Command, Entity, EntityKind, Mapping, Project,
    geometry::{evaluate, transformed},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
mod op;
mod run;
mod surface;
pub use op::*;
use run::*;
pub(crate) use surface::*;

/// The names of the core ops, which plugins cannot take.
pub fn core_ops() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let schema = serde_json::to_value(schemars::schema_for!(ShapeOp)).unwrap_or_default();
        schema["oneOf"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["properties"]["op"]["const"].as_str().map(str::to_owned))
            .collect()
    })
}

pub fn is_core(name: &str) -> bool {
    core_ops().iter().any(|n| n == name)
}

/// Every op a project can run: the built-in plugins' and those of the
/// plugins the project at `root` enables. Earlier ones win.
pub fn plugin_ops(root: Option<&std::path::Path>) -> Vec<crate::plugin::PluginOp> {
    let mut ops = crate::generate::builtin_ops().to_vec();
    if let (Some(root), Ok(library)) = (root, crate::plugin::library()) {
        ops.extend(crate::plugin::enabled_ops(&library, root));
    }
    ops
}

/// The usual error for an op nobody provides.
fn unknown(op: &str, ops: &[crate::plugin::PluginOp]) -> String {
    let names: Vec<String> = core_ops()
        .iter()
        .chain(ops.iter().map(|o| &o.decl.id))
        .map(|n| format!("`{n}`"))
        .collect();
    format!(
        "unknown variant `{op}`, expected one of {}",
        names.join(", ")
    )
}

/// Checks an op without running it: a plugin op must be a built-in one and
/// its arguments must fit its schema. Core ops were checked when read.
pub fn check_op(op: &ShapeOp) -> Result<(), String> {
    let ShapeOp::Custom { op, args } = op else {
        return Ok(());
    };
    let ops = crate::generate::builtin_ops();
    let found = ops
        .iter()
        .find(|o| o.decl.id == *op)
        .ok_or_else(|| unknown(op, ops))?;
    crate::plugin::schema::check(
        &found.decl.params_schema,
        &serde_json::Value::Object(args.clone()),
        "",
    )
}

/// What shaping changed: entity edits, and the world settings if a script
/// set them. Submit both as one edit (`Workspace::change_world`).
#[derive(Debug, Default)]
pub struct Shaped {
    pub commands: Vec<Command>,
    pub world: Option<crate::World>,
}

/// Runs the operations in order and returns the edits for what changed.
/// Fails if a script changed the world settings, which only [`apply_in`]
/// returns.
pub fn apply(project: &Project, ops: &[ShapeOp]) -> Result<Vec<Command>, String> {
    let shaped = apply_in(project, None, ops)?;
    match shaped.world {
        Some(_) => Err("the ops changed the world settings; use apply_in".into()),
        None => Ok(shaped.commands),
    }
}

/// [`apply`] for a saved map, whose linked models under `root` can be measured.
pub fn apply_in(
    project: &Project,
    root: Option<&std::path::Path>,
    ops: &[ShapeOp],
) -> Result<Shaped, String> {
    let before = ROOT.with(|r| r.replace(root.map(std::path::Path::to_owned)));
    let result = crate::plugin::with_data(root, || apply_ops(project, root, ops));
    ROOT.with(|r| *r.borrow_mut() = before);
    result
}

/// The project folder of the map being shaped, if it is saved.
pub(crate) fn root() -> Option<std::path::PathBuf> {
    ROOT.with(|r| r.borrow().clone())
}

/// What the person had selected when the running tool or script was asked for.
pub(crate) fn selection() -> Vec<String> {
    SELECTION.with(|s| s.borrow().clone())
}

/// Runs `f` with `ids` as the selection.
fn selecting<T>(ids: &[String], f: impl FnOnce() -> T) -> T {
    let before = SELECTION.with(|s| s.replace(ids.to_vec()));
    let result = f();
    SELECTION.with(|s| *s.borrow_mut() = before);
    result
}

thread_local! {
    /// The project folder of the map being shaped, where plugin ops are found.
    static ROOT: std::cell::RefCell<Option<std::path::PathBuf>> = Default::default();
    /// The selection a tool or script runs with.
    static SELECTION: std::cell::RefCell<Vec<String>> = Default::default();
    /// A `deleted` hook is running, so its own deletes run no hooks.
    static HOOKING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Plugin ops running inside one another.
    static DEPTH: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Plugin ops may run ops this deep.
const MAX_DEPTH: u32 = 8;

/// Runs a plugin op: its script gets `args` and the op's `seed`.
fn custom(
    project: &mut Project,
    op: &str,
    args: &serde_json::Map<String, serde_json::Value>,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let builtin = crate::generate::builtin_ops();
    let installed;
    let found = match builtin.iter().find(|o| o.decl.id == op) {
        Some(found) => found,
        None => {
            installed = ROOT
                .with(|r| r.borrow().clone())
                .map_or_else(Vec::new, |root| {
                    crate::plugin::library()
                        .map(|library| crate::plugin::enabled_ops(&library, &root))
                        .unwrap_or_default()
                });
            installed.iter().find(|o| o.decl.id == op).ok_or_else(|| {
                let all: Vec<_> = builtin.iter().chain(&installed).cloned().collect();
                unknown(op, &all)
            })?
        }
    };
    let args = serde_json::Value::Object(args.clone());
    crate::plugin::schema::check(&found.decl.params_schema, &args, "")?;
    let seed = args.get("seed").and_then(|s| s.as_u64()).unwrap_or(0);
    let depth = DEPTH.get();
    if depth >= MAX_DEPTH {
        return Err(format!("{op}: ops nest more than {MAX_DEPTH} deep"));
    }
    DEPTH.set(depth + 1);
    let result =
        crate::script::run_op(project, &found.source, &found.modules, &args, seed, touched);
    DEPTH.set(depth);
    result
}

/// Runs every `deleted` hook, built-in and of the plugins the project
/// enables, after a delete removed `deleted`; then the ops each returns.
fn after_delete(
    project: &mut Project,
    deleted: &[Entity],
    group: Option<&str>,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    if HOOKING.get() {
        return Ok(());
    }
    let mut hooks = crate::generate::builtin_hooks().to_vec();
    if let (Some(root), Ok(library)) = (root(), crate::plugin::library()) {
        hooks.extend(crate::plugin::enabled_hooks(&library, &root));
    }
    if hooks.is_empty() {
        return Ok(());
    }
    HOOKING.set(true);
    let result = hooks.iter().try_for_each(|hook| {
        let ops = crate::script::run_hook(
            project,
            &hook.source,
            &hook.modules,
            deleted,
            group,
            touched,
        )?;
        ops.iter().try_for_each(|op| nested(project, op, touched))
    });
    HOOKING.set(false);
    result.map_err(|e| format!("after delete: {e}"))
}

fn apply_ops(
    project: &Project,
    root: Option<&std::path::Path>,
    ops: &[ShapeOp],
) -> Result<Shaped, String> {
    let mut work = project.clone();
    let mut touched = BTreeSet::new();
    for (index, op) in ops.iter().enumerate() {
        match op {
            ShapeOp::Drop { ids, on, offset } => {
                drop_onto(&mut work, root, ids, on.as_deref(), *offset, &mut touched)
            }
            ShapeOp::Script {
                source,
                path,
                args,
                seed,
                selection,
            } => script_source(root, source.as_deref(), path.as_deref()).and_then(|source| {
                let none = Default::default();
                selecting(selection, || {
                    crate::script::run(&mut work, &source, args, *seed, &none, None, &mut touched)
                })
            }),
            ShapeOp::Plugin {
                plugin,
                tool,
                args,
                seed,
                run,
                overwrite,
                selection,
            } => selecting(selection, || {
                plugin_run(
                    &mut work,
                    root,
                    crate::plugin::run::Request {
                        plugin: plugin.as_deref(),
                        tool: tool.as_deref(),
                        args,
                        seed: *seed,
                        run: run.as_deref(),
                        overwrite: *overwrite,
                    },
                    &mut touched,
                )
            }),
            ShapeOp::PluginRemove { run, overwrite } => {
                crate::plugin::run::end(&mut work, run, false, *overwrite, &mut touched)
            }
            ShapeOp::PluginDetach { run } => {
                crate::plugin::run::end(&mut work, run, true, false, &mut touched)
            }
            _ => run(&mut work, op, &mut touched),
        }
        .map_err(|e| format!("op {index}: {e}"))?;
    }
    let commands = touched
        .iter()
        .filter_map(|id| match work.entities.get(id) {
            Some(entity) => (project.entities.get(id) != Some(entity)).then(|| Command::Put {
                entity: entity.clone(),
            }),
            None => project
                .entities
                .contains_key(id)
                .then(|| Command::Delete { id: id.clone() }),
        })
        .collect();
    Ok(Shaped {
        commands,
        world: (work.world != project.world).then_some(work.world),
    })
}

/// One op asked for by a script.
pub(crate) fn nested(
    project: &mut Project,
    op: &ShapeOp,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    match op {
        ShapeOp::Drop { ids, on, offset } => drop_onto(
            project,
            root().as_deref(),
            ids,
            on.as_deref(),
            *offset,
            touched,
        ),
        ShapeOp::Script { .. }
        | ShapeOp::Plugin { .. }
        | ShapeOp::PluginRemove { .. }
        | ShapeOp::PluginDetach { .. } => Err(
            "scripts cannot run `script` or `plugin`, `plugin_remove` or `plugin_detach`: \
             call a plugin op by name, or `require` the code"
                .into(),
        ),
        _ => run(project, op, touched),
    }
}

fn plugin_run(
    work: &mut Project,
    root: Option<&std::path::Path>,
    request: crate::plugin::run::Request,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    let root = root.ok_or("save the map first, so that it belongs to a project")?;
    crate::plugin::run::apply(work, &crate::plugin::library()?, root, request, touched)
}

fn script_source(
    root: Option<&std::path::Path>,
    source: Option<&str>,
    path: Option<&str>,
) -> Result<String, String> {
    match (source, path) {
        (Some(source), None) => Ok(source.to_owned()),
        (None, Some(path)) => {
            let root = root.ok_or("save the map before running a script file")?;
            let inside = std::path::Path::new(path)
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)));
            let full = root.join(path);
            // Links must not lead out of the project either.
            let real = full.canonicalize().map_err(|e| format!("{path}: {e}"))?;
            let home = root.canonicalize().map_err(|e| e.to_string())?;
            if !inside || !real.starts_with(home) {
                return Err("script paths stay inside the project folder".into());
            }
            std::fs::read_to_string(real).map_err(|e| format!("{path}: {e}"))
        }
        _ => Err("give a script either `source` or `path`".into()),
    }
}

#[cfg(test)]
mod tests;
