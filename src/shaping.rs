//! Terrain, mesh, UV and group operations. Each turns the current entities
//! into the ordinary edits that put the results back.
use crate::{
    Command, Entity, EntityKind, Mapping, Project,
    geometry::{evaluate, transformed},
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// Largest terrain side, in samples.
const MAX_SIDE: u32 = 513;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum Sculpt {
    Raise,
    Lower,
    /// Blend each height toward its neighbours; amount is 0 to 1.
    Smooth,
    /// Blend toward `height`; amount is 0 to 1.
    Flatten,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

fn yes() -> bool {
    true
}

/// Most copies one operation makes.
const MAX_COPIES: u32 = 500;

#[derive(Debug, Clone, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(tag = "op", rename_all = "snake_case", remote = "Self")]
pub enum ShapeOp {
    /// A new flat terrain centred on `center`.
    TerrainCreate {
        id: String,
        center: [f32; 3],
        /// Width (X) and depth (Z) in meters.
        size: [f32; 2],
        /// Meters between height samples.
        spacing: f32,
        #[serde(default)]
        material: Option<String>,
    },
    /// Brush a terrain around a world XZ point, fading out toward the radius.
    TerrainSculpt {
        id: String,
        mode: Sculpt,
        at: [f32; 2],
        radius: f32,
        amount: f32,
        /// World height that flatten blends toward.
        #[serde(default)]
        height: f32,
    },
    /// Add repeatable rolling noise, up to `amount` meters either way.
    TerrainNoise {
        id: String,
        amount: f32,
        /// Meters between hills.
        feature: f32,
        #[serde(default)]
        seed: u32,
    },
    /// Replace a brush, with its cuts applied, by an editable mesh patch. The
    /// patch keeps the brush's main material; face overrides are dropped.
    BrushToMesh {
        id: String,
    },
    /// Move vertices, along with any others at the same position.
    MeshMove {
        id: String,
        vertices: Vec<u32>,
        /// Local meters.
        by: [f32; 3],
    },
    /// Pull triangles (numbered in index order) out along their average
    /// normal and wall in the sides.
    MeshExtrude {
        id: String,
        triangles: Vec<u32>,
        distance: f32,
    },
    MeshDelete {
        id: String,
        triangles: Vec<u32>,
    },
    /// Box-project UVs in texture repeats. Vertices are renumbered.
    MeshUvProject {
        id: String,
        #[serde(default)]
        mapping: Mapping,
    },
    MeshUvSet {
        id: String,
        vertices: Vec<u32>,
        uvs: Vec<[f32; 2]>,
    },
    /// Paint a material onto a terrain around a world XZ point. Painting the
    /// terrain's own material wears the layers above away.
    TerrainPaint {
        id: String,
        /// "#RRGGBB" or "mat:name".
        material: String,
        at: [f32; 2],
        radius: f32,
        /// Coverage added at the center, 0 to 1.
        strength: f32,
    },
    /// Copy entities `count` times, each step `offset` further.
    Array {
        ids: Vec<String>,
        count: u32,
        offset: [f32; 3],
    },
    /// Reflect entities across the plane where `axis` equals `at`.
    Mirror {
        ids: Vec<String>,
        axis: Axis,
        at: f32,
        /// Keep the originals and mirror copies of them.
        #[serde(default = "yes")]
        copy: bool,
    },
    /// Copy one entity to random places inside a world XZ rectangle.
    Scatter {
        id: String,
        count: u32,
        min: [f32; 2],
        max: [f32; 2],
        #[serde(default)]
        seed: u32,
        /// A terrain to stand the copies on; they keep their height above
        /// y = 0 as height above the ground.
        #[serde(default)]
        on: Option<String>,
        /// Turn each copy randomly about Y.
        #[serde(default)]
        spin: bool,
    },
    /// Put entities in a named group, or take them out when group is absent.
    Group {
        ids: Vec<String>,
        #[serde(default)]
        group: Option<String>,
    },
    RenameGroup {
        from: String,
        to: String,
    },
    /// Run a tool from a plugin this project has enabled (see `list_plugins`).
    /// The map keeps a `plugin_run` entity named `run` (or `<tool>-N`). Give an
    /// existing `run` to update it: settings not in `args` are kept.
    Plugin {
        /// Not needed when updating a run.
        #[serde(default)]
        plugin: Option<String>,
        #[serde(default)]
        tool: Option<String>,
        #[serde(default)]
        args: serde_json::Value,
        #[serde(default)]
        seed: Option<u64>,
        #[serde(default)]
        run: Option<String>,
        /// Replace objects of this run that were changed or deleted by hand.
        #[serde(default)]
        overwrite: bool,
    },
    /// Delete what a plugin run made, and the run.
    PluginRemove {
        run: String,
        #[serde(default)]
        overwrite: bool,
    },
    /// Forget a plugin run, keeping what it made as ordinary objects.
    PluginDetach {
        run: String,
    },
    /// Run a Luau script once; what it makes are ordinary entities. In it,
    /// `map.get(id)`, `map.list(type?)`, `map.put(entity)`, `map.delete(id)`,
    /// `map.shape(op)` (any shaping op but this one and `drop`),
    /// `roads.blocks()`, `args` and a seeded `math.random`. No files or network.
    Script {
        /// The script itself, or give `path`.
        #[serde(default)]
        source: Option<String>,
        /// A script file inside the map's project folder.
        #[serde(default)]
        path: Option<String>,
        #[serde(default)]
        args: serde_json::Value,
        #[serde(default)]
        seed: u64,
    },
    /// Place a live copy of a group standing at a point.
    PrefabPlace {
        id: String,
        prefab: String,
        at: [f32; 3],
        /// Turn about Y in radians.
        #[serde(default)]
        yaw: f32,
    },
    /// Stand entities on the surface under their origin, resting their lowest
    /// point on it. Cuts follow their brush.
    Drop {
        ids: Vec<String>,
        /// What to stand on. Omit for any terrain, brush or mesh patch.
        #[serde(default)]
        on: Option<Vec<String>>,
        /// Meters above the surface; negative sinks in.
        #[serde(default)]
        offset: f32,
    },
    /// An op a plugin declares (the built-in `city` plugin's `road`,
    /// `city_fill` and the rest), by name with its arguments. Reading falls
    /// back to it for any `op` the core does not know.
    #[serde(skip)]
    #[schemars(skip)]
    Custom {
        op: String,
        args: serde_json::Map<String, serde_json::Value>,
    },
}

impl<'de> Deserialize<'de> for ShapeOp {
    fn deserialize<D: serde::Deserializer<'de>>(de: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let mut value = serde_json::Value::deserialize(de)?;
        match ShapeOp::deserialize(value.clone()) {
            Ok(op) => Ok(op),
            Err(error) => {
                let name = value.get("op").and_then(|t| t.as_str()).map(str::to_owned);
                match (name, value.as_object_mut()) {
                    (Some(op), Some(args)) if error.to_string().starts_with("unknown variant") => {
                        args.remove("op");
                        Ok(ShapeOp::Custom {
                            op,
                            args: std::mem::take(args),
                        })
                    }
                    _ => Err(D::Error::custom(error)),
                }
            }
        }
    }
}

impl Serialize for ShapeOp {
    fn serialize<S: serde::Serializer>(&self, ser: S) -> Result<S::Ok, S::Error> {
        match self {
            ShapeOp::Custom { op, args } => {
                let mut map = serde_json::Map::new();
                map.insert("op".into(), op.clone().into());
                map.extend(args.iter().map(|(k, v)| (k.clone(), v.clone())));
                serde_json::Value::Object(map).serialize(ser)
            }
            other => ShapeOp::serialize(other, ser),
        }
    }
}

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

/// Runs the operations in order and returns the edits for what changed.
pub fn apply(project: &Project, ops: &[ShapeOp]) -> Result<Vec<Command>, String> {
    apply_in(project, None, ops)
}

/// [`apply`] for a saved map, whose linked models under `root` can be measured.
pub fn apply_in(
    project: &Project,
    root: Option<&std::path::Path>,
    ops: &[ShapeOp],
) -> Result<Vec<Command>, String> {
    let before = ROOT.with(|r| r.replace(root.map(std::path::Path::to_owned)));
    let result = crate::plugin::with_data(root, || apply_ops(project, root, ops));
    ROOT.with(|r| *r.borrow_mut() = before);
    result
}

thread_local! {
    /// The project folder of the map being shaped, where plugin ops are found.
    static ROOT: std::cell::RefCell<Option<std::path::PathBuf>> = Default::default();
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

fn apply_ops(
    project: &Project,
    root: Option<&std::path::Path>,
    ops: &[ShapeOp],
) -> Result<Vec<Command>, String> {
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
            } => script_source(root, source.as_deref(), path.as_deref()).and_then(|source| {
                let none = Default::default();
                crate::script::run(&mut work, &source, args, *seed, &none, None, &mut touched)
            }),
            ShapeOp::Plugin {
                plugin,
                tool,
                args,
                seed,
                run,
                overwrite,
            } => plugin_run(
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
            ),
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
    Ok(touched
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
        .collect())
}

/// One op asked for by a script.
pub(crate) fn nested(
    project: &mut Project,
    op: &ShapeOp,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    match op {
        ShapeOp::Drop { .. }
        | ShapeOp::Script { .. }
        | ShapeOp::Plugin { .. }
        | ShapeOp::PluginRemove { .. }
        | ShapeOp::PluginDetach { .. } => {
            Err("scripts cannot run `drop`, `script` or `plugin`".into())
        }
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

fn entity<'a>(project: &'a mut Project, id: &str) -> Result<&'a mut Entity, String> {
    project
        .entities
        .get_mut(id)
        .ok_or_else(|| format!("no entity `{id}`"))
}

struct Ground<'a> {
    width: u32,
    depth: u32,
    spacing: f32,
    heights: &'a mut Vec<f32>,
    transform: crate::Transform,
}

fn ground<'a>(project: &'a mut Project, id: &str) -> Result<Ground<'a>, String> {
    let entity = entity(project, id)?;
    let transform = entity.transform.clone();
    match &mut entity.kind {
        EntityKind::Terrain {
            width,
            depth,
            spacing,
            heights,
            ..
        } if heights.len() == (*width as usize) * (*depth as usize) => Ok(Ground {
            width: *width,
            depth: *depth,
            spacing: *spacing,
            heights,
            transform,
        }),
        _ => Err(format!("`{id}` is not a complete terrain")),
    }
}

struct Patch<'a> {
    vertices: &'a mut Vec<[f32; 3]>,
    indices: &'a mut Vec<u32>,
    uvs: &'a mut Vec<[f32; 2]>,
}

fn patch<'a>(project: &'a mut Project, id: &str) -> Result<Patch<'a>, String> {
    match &mut entity(project, id)?.kind {
        EntityKind::MeshPatch {
            vertices,
            indices,
            uvs,
            ..
        } => Ok(Patch {
            vertices,
            indices,
            uvs,
        }),
        _ => Err(format!(
            "`{id}` is not a mesh_patch; use brush_to_mesh on a brush first"
        )),
    }
}

/// Vertices at one position share a key.
fn key(p: [f32; 3]) -> [i64; 3] {
    p.map(|v| (f64::from(v) * 1e4).round() as i64)
}

fn check(indices: &[u32], count: usize, what: &str) -> Result<(), String> {
    match indices.iter().find(|&&i| i as usize >= count) {
        Some(i) => Err(format!("no {what} {i}; there are {count}")),
        None => Ok(()),
    }
}

/// Smooth value noise in -1..1.
fn noise(x: f32, z: f32, seed: u32) -> f32 {
    let at = |x: i32, z: i32| {
        let mut h = (x as u32).wrapping_mul(0x9e37_79b1)
            ^ (z as u32).wrapping_mul(0x85eb_ca77)
            ^ seed.wrapping_mul(0xc2b2_ae3d);
        h = (h ^ (h >> 15)).wrapping_mul(0x2c1b_3c6d);
        h = (h ^ (h >> 12)).wrapping_mul(0x297a_2d39);
        ((h ^ (h >> 15)) as f32 / u32::MAX as f32) * 2. - 1.
    };
    let (ix, iz) = (x.floor() as i32, z.floor() as i32);
    let fade = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (fade(x - x.floor()), fade(z - z.floor()));
    let near = at(ix, iz) + (at(ix + 1, iz) - at(ix, iz)) * u;
    let far = at(ix, iz + 1) + (at(ix + 1, iz + 1) - at(ix, iz + 1)) * u;
    near + (far - near) * v
}

/// Copies the entities, and any cuts that belong only to them, applying
/// `place` to each copy.
fn duplicate(
    project: &mut Project,
    ids: &[String],
    touched: &mut BTreeSet<String>,
    place: impl Fn(&mut Entity),
) -> Result<(), String> {
    let mut all: BTreeSet<String> = ids.iter().cloned().collect();
    if let Some(missing) = all.iter().find(|id| !project.entities.contains_key(*id)) {
        return Err(format!("no entity `{missing}`"));
    }
    let cuts: Vec<String> = project
        .entities
        .values()
        .filter(|e| {
            matches!(&e.kind, EntityKind::Brush { targets, .. }
                if !targets.is_empty() && targets.iter().all(|t| all.contains(t)))
        })
        .map(|e| e.id.clone())
        .collect();
    all.extend(cuts);
    let mut names = BTreeMap::new();
    for id in &all {
        let mut n = 2;
        while project.entities.contains_key(&format!("{id}-{n}")) {
            n += 1;
        }
        names.insert(id.clone(), format!("{id}-{n}"));
    }
    for (old, new) in &names {
        let mut copy = project.entities[old].clone();
        copy.id = new.clone();
        copy.revision = 0;
        if let EntityKind::Brush { targets, .. } = &mut copy.kind {
            for target in targets {
                if let Some(renamed) = names.get(target) {
                    *target = renamed.clone();
                }
            }
        }
        place(&mut copy);
        project.entities.insert(new.clone(), copy);
        touched.insert(new.clone());
    }
    Ok(())
}

fn drop_onto(
    project: &mut Project,
    root: Option<&std::path::Path>,
    ids: &[String],
    on: Option<&[String]>,
    offset: f32,
    touched: &mut BTreeSet<String>,
) -> Result<(), String> {
    use crate::diagnostics::surfaces::{Geometry, GeometryScope};
    let cut_of = |project: &Project, id: &str| -> Vec<String> {
        project
            .entities
            .values()
            .filter(|e| {
                matches!(&e.kind, EntityKind::Brush { operation: crate::BrushOperation::Subtract, targets, .. }
                    if targets.len() == 1 && targets[0] == id)
            })
            .map(|e| e.id.clone())
            .collect()
    };
    let mut moving: BTreeSet<String> = ids.iter().cloned().collect();
    for id in ids {
        moving.extend(cut_of(project, id));
    }
    // What is being dropped is not ground for itself.
    let mut ground = project.clone();
    ground.entities.retain(|id, entity| {
        !moving.contains(id)
            && match on {
                Some(on) => {
                    on.contains(id)
                        || matches!(&entity.kind, EntityKind::Brush { targets, .. }
                    if targets.iter().any(|t| on.contains(t)))
                }
                None => !matches!(entity.kind, EntityKind::LinkedProp { .. }),
            }
    });
    let ground = Geometry::evaluate(&ground, root, GeometryScope::Visual, None)?;
    let triangles: Vec<_> = ground.triangles().collect();
    let mut moves = Vec::new();
    for id in ids {
        let entity = project
            .entities
            .get(id)
            .ok_or_else(|| format!("no entity `{id}`"))?;
        let [x, y, z] = entity.transform.translation;
        let height = height_at(triangles.iter().copied(), x, z)
            .ok_or_else(|| format!("nothing to stand on under `{id}` at ({x:.1}, {z:.1})"))?;
        // Lights and markers have no surface, so their origin is the bottom.
        let shape = Geometry::evaluate(
            project,
            root,
            GeometryScope::All,
            Some(std::slice::from_ref(id)),
        )?;
        if let Some(missing) = shape.unavailable.first() {
            return Err(format!("cannot measure `{id}`: {}", missing.reason));
        }
        let bottom = shape.bounds().map_or(y, |bounds| bounds.min[1]);
        moves.push((id.clone(), height + offset - bottom));
    }
    for (id, rise) in moves {
        for id in std::iter::once(id.clone()).chain(cut_of(project, &id)) {
            entity(project, &id)?.transform.translation[1] += rise;
            touched.insert(id);
        }
    }
    Ok(())
}

/// The highest surface point above (x, z).
pub(crate) fn height_at(
    triangles: impl Iterator<Item = [[f32; 3]; 3]>,
    x: f32,
    z: f32,
) -> Option<f32> {
    triangles
        .filter_map(|t| {
            let [a, b, c] = [t[0], t[1], t[2]];
            let det = (b[2] - c[2]) * (a[0] - c[0]) + (c[0] - b[0]) * (a[2] - c[2]);
            if det.abs() < 1e-9 {
                return None;
            }
            let u = ((b[2] - c[2]) * (x - c[0]) + (c[0] - b[0]) * (z - c[2])) / det;
            let v = ((c[2] - a[2]) * (x - c[0]) + (a[0] - c[0]) * (z - c[2])) / det;
            let w = 1. - u - v;
            (u >= -1e-5 && v >= -1e-5 && w >= -1e-5).then(|| u * a[1] + v * b[1] + w * c[1])
        })
        .max_by(f32::total_cmp)
}

fn run(project: &mut Project, op: &ShapeOp, touched: &mut BTreeSet<String>) -> Result<(), String> {
    match op {
        ShapeOp::Drop { .. }
        | ShapeOp::Script { .. }
        | ShapeOp::Plugin { .. }
        | ShapeOp::PluginRemove { .. }
        | ShapeOp::PluginDetach { .. } => {
            unreachable!("handled by apply_in")
        }
        ShapeOp::Custom { op, args } => custom(project, op, args, touched)?,
        ShapeOp::TerrainCreate {
            id,
            center,
            size,
            spacing,
            material,
        } => {
            if project.entities.contains_key(id) {
                return Err(format!("`{id}` already exists"));
            }
            if !(spacing.is_finite() && *spacing > 0.) || size.iter().any(|v| !(*v > 0.)) {
                return Err("size and spacing must be positive".into());
            }
            let [width, depth] = size.map(|v| (v / spacing).round() as u32 + 1);
            if !(2..=MAX_SIDE).contains(&width) || !(2..=MAX_SIDE).contains(&depth) {
                return Err(format!(
                    "terrain needs 2 to {MAX_SIDE} samples a side, not {width} by {depth}"
                ));
            }
            let mut made = Entity::new(
                id.clone(),
                id.clone(),
                EntityKind::Terrain {
                    width,
                    depth,
                    spacing: *spacing,
                    heights: vec![0.; (width * depth) as usize],
                    material: material.clone(),
                    layers: vec![],
                    holes: vec![],
                },
            );
            made.transform.translation = [
                center[0] - (width - 1) as f32 * spacing / 2.,
                center[1],
                center[2] - (depth - 1) as f32 * spacing / 2.,
            ];
            project.entities.insert(id.clone(), made);
            touched.insert(id.clone());
        }
        ShapeOp::TerrainSculpt {
            id,
            mode,
            at,
            radius,
            amount,
            height,
        } => {
            if !(*radius > 0. && amount.is_finite() && height.is_finite()) {
                return Err("radius must be positive and amounts finite".into());
            }
            let ground = ground(project, id)?;
            let (w, d) = (ground.width as usize, ground.depth as usize);
            let before = ground.heights.clone();
            let rise = ground.transform.scale[1];
            let mut reached = 0;
            for z in 0..d {
                for x in 0..w {
                    let i = z * w + x;
                    let world = transformed(
                        [
                            x as f32 * ground.spacing,
                            before[i],
                            z as f32 * ground.spacing,
                        ],
                        &ground.transform,
                    );
                    let away = (world[0] - at[0]).hypot(world[2] - at[1]) / radius;
                    if away >= 1. {
                        continue;
                    }
                    reached += 1;
                    let t = 1. - away;
                    let weight = t * t * (3. - 2. * t);
                    ground.heights[i] = match mode {
                        Sculpt::Raise => before[i] + amount * weight / rise,
                        Sculpt::Lower => before[i] - amount * weight / rise,
                        Sculpt::Flatten => {
                            let target = (height - ground.transform.translation[1]) / rise;
                            before[i] + (target - before[i]) * amount.clamp(0., 1.) * weight
                        }
                        Sculpt::Smooth => {
                            let around = [
                                before[z * w + x.saturating_sub(1)],
                                before[z * w + (x + 1).min(w - 1)],
                                before[z.saturating_sub(1) * w + x],
                                before[(z + 1).min(d - 1) * w + x],
                            ];
                            let mean = around.iter().sum::<f32>() / 4.;
                            before[i] + (mean - before[i]) * amount.clamp(0., 1.) * weight
                        }
                    };
                }
            }
            if reached == 0 {
                return Err(format!("no sample of `{id}` is within the radius"));
            }
            touched.insert(id.clone());
        }
        ShapeOp::TerrainNoise {
            id,
            amount,
            feature,
            seed,
        } => {
            if !(*feature > 0. && amount.is_finite()) {
                return Err("feature must be positive and amount finite".into());
            }
            let ground = ground(project, id)?;
            let w = ground.width as usize;
            for (i, h) in ground.heights.iter_mut().enumerate() {
                let x = (i % w) as f32 * ground.spacing / feature;
                let z = (i / w) as f32 * ground.spacing / feature;
                *h += amount * noise(x, z, *seed);
            }
            touched.insert(id.clone());
        }
        ShapeOp::BrushToMesh { id } => {
            let mut alone = project.clone();
            alone.entities.retain(|other, entity| {
                other == id
                    || matches!(
                        entity.kind,
                        EntityKind::Brush {
                            operation: crate::BrushOperation::Subtract,
                            ..
                        }
                    )
            });
            let target = entity(project, id)?;
            let EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                material,
                mapping,
                ..
            } = &target.kind
            else {
                return Err(format!("`{id}` is not an additive brush"));
            };
            let (material, mapping) = (material.clone(), mapping.clone());
            let natural = mapping.tile.is_none();
            if let Some(own) = alone.entities.get_mut(id) {
                own.hidden = false;
            }
            let mut vertices = Vec::new();
            let mut indices = Vec::new();
            let mut uvs = Vec::new();
            let mut known = BTreeMap::new();
            for mesh in evaluate(&alone).map_err(|e| e.to_string())?.meshes {
                for &i in &mesh.indices {
                    let (p, n) = (mesh.positions[i as usize], mesh.normals[i as usize]);
                    // Every face follows the main mapping, which is all a
                    // patch keeps.
                    let uv = crate::geometry::box_uv(n, p, &mapping);
                    let corner = (key(p), uv.map(f32::to_bits));
                    indices.push(*known.entry(corner).or_insert_with(|| {
                        vertices.push(p);
                        uvs.push(uv);
                        vertices.len() as u32 - 1
                    }));
                }
            }
            if indices.is_empty() {
                return Err(format!("nothing of `{id}` is left after its cuts"));
            }
            target.transform = crate::Transform::default();
            target.kind = EntityKind::MeshPatch {
                vertices,
                indices,
                uvs,
                material,
                uvs_in_meters: natural,
                detail: Default::default(),
            };
            touched.insert(id.clone());
        }
        ShapeOp::MeshMove { id, vertices, by } => {
            let patch = patch(project, id)?;
            check(vertices, patch.vertices.len(), "vertex")?;
            let moved: BTreeSet<_> = vertices
                .iter()
                .map(|&i| key(patch.vertices[i as usize]))
                .collect();
            for p in patch.vertices.iter_mut() {
                if moved.contains(&key(*p)) {
                    *p = std::array::from_fn(|a| p[a] + by[a]);
                }
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshExtrude {
            id,
            triangles,
            distance,
        } => {
            let patch = patch(project, id)?;
            check(triangles, patch.indices.len() / 3, "triangle")?;
            let chosen: BTreeSet<usize> = triangles.iter().map(|&t| t as usize).collect();
            if chosen.is_empty() || !distance.is_finite() || *distance == 0. {
                return Err("choose triangles and a nonzero distance".into());
            }
            let corners: Vec<[u32; 3]> = chosen
                .iter()
                .map(|&t| std::array::from_fn(|c| patch.indices[t * 3 + c]))
                .collect();
            let mut normal = [0.; 3];
            // An edge used in one direction only is on the region's rim.
            let mut edges = BTreeMap::new();
            for tri in &corners {
                let p = tri.map(|i| patch.vertices[i as usize]);
                let a: [f32; 3] = std::array::from_fn(|i| p[1][i] - p[0][i]);
                let b: [f32; 3] = std::array::from_fn(|i| p[2][i] - p[0][i]);
                normal[0] += a[1] * b[2] - a[2] * b[1];
                normal[1] += a[2] * b[0] - a[0] * b[2];
                normal[2] += a[0] * b[1] - a[1] * b[0];
                for c in 0..3 {
                    let (from, to) = (tri[c], tri[(c + 1) % 3]);
                    let ends = (key(p[c]), key(p[(c + 1) % 3]));
                    if edges.remove(&(ends.1, ends.0)).is_none() {
                        edges.insert(ends, (from, to));
                    }
                }
            }
            let length = normal.iter().map(|v| v * v).sum::<f32>().sqrt();
            if length <= 1e-8 {
                return Err("those triangles face opposite ways; extrude one side".into());
            }
            let by = normal.map(|v| v / length * distance);
            let textured = !patch.uvs.is_empty();
            let mut copies = BTreeMap::new();
            let mut lifted = |i: u32, vertices: &mut Vec<[f32; 3]>, uvs: &mut Vec<[f32; 2]>| {
                *copies.entry(i).or_insert_with(|| {
                    let p = vertices[i as usize];
                    vertices.push(std::array::from_fn(|a| p[a] + by[a]));
                    if textured {
                        uvs.push(uvs[i as usize]);
                    }
                    vertices.len() as u32 - 1
                })
            };
            for &t in &chosen {
                for c in 0..3 {
                    let i = patch.indices[t * 3 + c];
                    patch.indices[t * 3 + c] = lifted(i, patch.vertices, patch.uvs);
                }
            }
            for (from, to) in edges.into_values() {
                let a = lifted(from, patch.vertices, patch.uvs);
                let b = lifted(to, patch.vertices, patch.uvs);
                patch.indices.extend([from, to, b, from, b, a]);
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshDelete { id, triangles } => {
            let patch = patch(project, id)?;
            check(triangles, patch.indices.len() / 3, "triangle")?;
            let gone: BTreeSet<usize> = triangles.iter().map(|&t| t as usize).collect();
            let (mut vertices, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
            let mut kept = BTreeMap::new();
            for (t, tri) in patch.indices.chunks_exact(3).enumerate() {
                if gone.contains(&t) {
                    continue;
                }
                for &i in tri {
                    indices.push(*kept.entry(i).or_insert_with(|| {
                        vertices.push(patch.vertices[i as usize]);
                        if let Some(uv) = patch.uvs.get(i as usize) {
                            uvs.push(*uv);
                        }
                        vertices.len() as u32 - 1
                    }));
                }
            }
            if indices.is_empty() {
                return Err("that would delete every triangle; delete the entity instead".into());
            }
            (*patch.vertices, *patch.uvs, *patch.indices) = (vertices, uvs, indices);
            touched.insert(id.clone());
        }
        ShapeOp::MeshUvProject { id, mapping } => {
            let patch = patch(project, id)?;
            let (mut vertices, mut uvs, mut indices) = (Vec::new(), Vec::new(), Vec::new());
            let mut known = BTreeMap::new();
            for tri in patch.indices.chunks_exact(3) {
                let p = [tri[0], tri[1], tri[2]].map(|i| patch.vertices[i as usize]);
                let a: [f32; 3] = std::array::from_fn(|i| p[1][i] - p[0][i]);
                let b: [f32; 3] = std::array::from_fn(|i| p[2][i] - p[0][i]);
                let n = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
                for corner in p {
                    let uv = crate::geometry::box_uv(n, corner, mapping);
                    let seen = (key(corner), uv.map(f32::to_bits));
                    indices.push(*known.entry(seen).or_insert_with(|| {
                        vertices.push(corner);
                        uvs.push(uv);
                        vertices.len() as u32 - 1
                    }));
                }
            }
            (*patch.vertices, *patch.uvs, *patch.indices) = (vertices, uvs, indices);
            if let EntityKind::MeshPatch { uvs_in_meters, .. } = &mut entity(project, id)?.kind {
                *uvs_in_meters = mapping.tile.is_none();
            }
            touched.insert(id.clone());
        }
        ShapeOp::MeshUvSet { id, vertices, uvs } => {
            let patch = patch(project, id)?;
            check(vertices, patch.vertices.len(), "vertex")?;
            if vertices.len() != uvs.len() || uvs.iter().flatten().any(|v| !v.is_finite()) {
                return Err("give one finite uv per vertex".into());
            }
            if patch.uvs.is_empty() {
                *patch.uvs = patch.vertices.iter().map(|p| [p[0], p[2]]).collect();
            }
            for (&i, &uv) in vertices.iter().zip(uvs) {
                patch.uvs[i as usize] = uv;
            }
            touched.insert(id.clone());
        }
        ShapeOp::TerrainPaint {
            id,
            material,
            at,
            radius,
            strength,
        } => {
            if !(*radius > 0. && (0. ..=1.).contains(strength)) {
                return Err("radius must be positive and strength 0 to 1".into());
            }
            let target = entity(project, id)?;
            let transform = target.transform.clone();
            let EntityKind::Terrain {
                width,
                depth,
                spacing,
                heights,
                material: own,
                layers,
                ..
            } = &mut target.kind
            else {
                return Err(format!("`{id}` is not a terrain"));
            };
            let samples = (*width as usize) * (*depth as usize);
            let layer = if own.as_deref() == Some(material.as_str()) {
                None
            } else if let Some(at) = layers.iter().position(|l| l.material == *material) {
                Some(at)
            } else if layers.len() < crate::MAX_LAYERS {
                layers.push(crate::TerrainLayer {
                    material: material.clone(),
                    weights: vec![0; samples],
                });
                Some(layers.len() - 1)
            } else {
                return Err("a terrain holds at most 8 painted materials".into());
            };
            let mut reached = 0;
            for i in 0..samples.min(heights.len()) {
                let (x, z) = (i % *width as usize, i / *width as usize);
                let world = transformed(
                    [x as f32 * *spacing, heights[i], z as f32 * *spacing],
                    &transform,
                );
                let away = (world[0] - at[0]).hypot(world[2] - at[1]) / radius;
                if away >= 1. {
                    continue;
                }
                reached += 1;
                let t = 1. - away;
                let amount = strength * t * t * (3. - 2. * t);
                if let Some(layer) = layer {
                    let w = f32::from(layers[layer].weights[i]);
                    layers[layer].weights[i] = (w + (255. - w) * amount).round() as u8;
                }
                for above in layers.iter_mut().skip(layer.map_or(0, |l| l + 1)) {
                    above.weights[i] = (f32::from(above.weights[i]) * (1. - amount)).round() as u8;
                }
            }
            if reached == 0 {
                return Err(format!("no sample of `{id}` is within the radius"));
            }
            layers.retain(|l| l.weights.iter().any(|&w| w > 0));
            touched.insert(id.clone());
        }
        ShapeOp::Array { ids, count, offset } => {
            if *count == 0 || u64::from(*count) * ids.len() as u64 > u64::from(MAX_COPIES) {
                return Err(format!("make 1 to {MAX_COPIES} copies"));
            }
            for step in 1..=*count {
                duplicate(project, ids, touched, |entity| {
                    for a in 0..3 {
                        entity.transform.translation[a] += offset[a] * step as f32;
                    }
                })?;
            }
        }
        ShapeOp::Mirror {
            ids,
            axis,
            at,
            copy,
        } => {
            let axis = *axis as usize;
            let reflect = |entity: &mut Entity| {
                let t = &mut entity.transform;
                t.translation[axis] = 2. * at - t.translation[axis];
                for other in 0..3 {
                    if other != axis {
                        t.rotation[other] = -t.rotation[other];
                    }
                }
                t.scale[axis] = -t.scale[axis];
            };
            if *copy {
                duplicate(project, ids, touched, reflect)?;
            } else {
                for id in ids {
                    reflect(entity(project, id)?);
                    touched.insert(id.clone());
                }
            }
        }
        ShapeOp::Scatter {
            id,
            count,
            min,
            max,
            seed,
            on,
            spin,
        } => {
            if !(1..=MAX_COPIES).contains(count) || (0..2).any(|a| !(max[a] >= min[a])) {
                return Err(format!(
                    "make 1 to {MAX_COPIES} copies in a min to max rectangle"
                ));
            }
            let surface = match on {
                Some(on) => {
                    let mut alone = project.clone();
                    alone.entities.retain(|other, _| other == on);
                    let meshes = evaluate(&alone).map_err(|e| e.to_string())?.meshes;
                    if meshes.is_empty() {
                        return Err(format!("nothing visible called `{on}` to stand on"));
                    }
                    Some(meshes)
                }
                None => None,
            };
            let mut state = u64::from(*seed).wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
            let mut random = move || {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                (state >> 40) as f32 / (1u64 << 24) as f32
            };
            for _ in 0..*count {
                let x = min[0] + (max[0] - min[0]) * random();
                let z = min[1] + (max[1] - min[1]) * random();
                let turn = random() * std::f32::consts::TAU;
                let ground = match &surface {
                    Some(meshes) => Some(
                        height_at(
                            meshes
                                .iter()
                                .flat_map(|m| m.positions.chunks_exact(3))
                                .map(|t| [t[0], t[1], t[2]]),
                            x,
                            z,
                        )
                        .ok_or_else(|| format!("({x:.1}, {z:.1}) is off the terrain"))?,
                    ),
                    None => None,
                };
                duplicate(project, std::slice::from_ref(id), touched, |entity| {
                    let t = &mut entity.transform;
                    t.translation[0] = x;
                    t.translation[2] = z;
                    if let Some(ground) = ground {
                        t.translation[1] += ground;
                    }
                    if *spin {
                        t.rotation[1] += turn;
                    }
                })?;
            }
        }
        ShapeOp::Group { ids, group } => {
            for id in ids {
                entity(project, id)?.group = group.clone();
                touched.insert(id.clone());
            }
        }
        ShapeOp::PrefabPlace {
            id,
            prefab,
            at,
            yaw,
        } => {
            if project.entities.contains_key(id) {
                return Err(format!("`{id}` is already in use"));
            }
            let pivot = crate::instance::pivot(project, prefab)
                .ok_or_else(|| format!("no group `{prefab}`"))?;
            let mut copy = Entity::new(
                id.clone(),
                prefab.clone(),
                EntityKind::Instance {
                    prefab: prefab.clone(),
                    pivot: Some(pivot),
                },
            );
            copy.transform.translation = *at;
            copy.transform.rotation[1] = *yaw;
            project.entities.insert(id.clone(), copy);
            touched.insert(id.clone());
        }
        ShapeOp::RenameGroup { from, to } => {
            let mut found = false;
            for entity in project.entities.values_mut() {
                if entity.group.as_deref() == Some(from) {
                    entity.group = Some(to.clone());
                    touched.insert(entity.id.clone());
                    found = true;
                }
            }
            if !found {
                return Err(format!("no group `{from}`"));
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BrushOperation, Editor};

    fn run(editor: &mut Editor, ops: serde_json::Value) {
        let ops: Vec<ShapeOp> = serde_json::from_value(ops).unwrap();
        let commands = apply(&editor.project, &ops).unwrap();
        editor.apply(commands).unwrap();
    }

    #[test]
    fn terrain_is_created_and_sculpted() {
        let mut editor = Editor::new(Project::new("t")).unwrap();
        run(
            &mut editor,
            serde_json::json!([
                {"op": "terrain_create", "id": "hill", "center": [0, 0, 0], "size": [8, 8], "spacing": 1},
                {"op": "terrain_sculpt", "id": "hill", "mode": "raise", "at": [0, 0], "radius": 3, "amount": 2},
            ]),
        );
        let EntityKind::Terrain { heights, .. } = &editor.project.entities["hill"].kind else {
            panic!()
        };
        assert_eq!(heights[4 * 9 + 4], 2.);
        assert_eq!(heights[0], 0.);
        assert!(evaluate(&editor.project).is_ok());
    }

    #[test]
    fn a_brush_becomes_a_mesh_that_extrudes_closed() {
        let mut editor = Editor::new(Project::new("m")).unwrap();
        let brush = Entity::new(
            "b",
            "b",
            EntityKind::Brush {
                operation: BrushOperation::Add,
                size: [2.; 3],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        editor.apply(vec![Command::Put { entity: brush }]).unwrap();
        run(
            &mut editor,
            serde_json::json!([{"op": "brush_to_mesh", "id": "b"}]),
        );
        let top: Vec<usize> = {
            let mesh = &evaluate(&editor.project).unwrap().meshes[0];
            (0..mesh.indices.len() / 3)
                .filter(|t| mesh.normals[t * 3][1] > 0.9)
                .collect()
        };
        assert_eq!(top.len(), 2);
        run(
            &mut editor,
            serde_json::json!([
                {"op": "mesh_extrude", "id": "b", "triangles": top, "distance": 1},
                {"op": "mesh_uv_project", "id": "b"},
                {"op": "group", "ids": ["b"], "group": "tower"},
                {"op": "rename_group", "from": "tower", "to": "keep"},
            ]),
        );
        let scene = evaluate(&editor.project).unwrap();
        let volume: f32 = scene.meshes[0]
            .positions
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0], t[1], t[2]];
                (a[0] * (b[1] * c[2] - b[2] * c[1])
                    + a[1] * (b[2] * c[0] - b[0] * c[2])
                    + a[2] * (b[0] * c[1] - b[1] * c[0]))
                    / 6.
            })
            .sum();
        assert!((volume - 12.).abs() < 1e-3, "{volume}");
        assert_eq!(editor.project.entities["b"].group.as_deref(), Some("keep"));
    }

    #[test]
    fn drop_rests_a_brush_on_the_ground() {
        let project = Project::new("d");
        let ops =
            |value: serde_json::Value| -> Vec<ShapeOp> { serde_json::from_value(value).unwrap() };
        let mut editor = Editor::new(project).unwrap();
        let commands = apply(
            &editor.project,
            &ops(serde_json::json!([
                {"op": "terrain_create", "id": "g", "center": [0, 2, 0], "size": [8, 8], "spacing": 1}
            ])),
        )
        .unwrap();
        editor.apply(commands).unwrap();
        let mut crate_ = Entity::new(
            "c",
            "c",
            EntityKind::Brush {
                operation: crate::BrushOperation::Add,
                size: [1., 1., 1.],
                material: None,
                targets: vec![],
                mapping: Default::default(),
                faces: Default::default(),
                shape: Default::default(),
            },
        );
        crate_.transform.translation = [1., 9., 1.];
        editor.apply(vec![Command::Put { entity: crate_ }]).unwrap();
        let commands = apply(
            &editor.project,
            &ops(serde_json::json!([{"op": "drop", "ids": ["c"]}])),
        )
        .unwrap();
        editor.apply(commands).unwrap();
        let y = editor.project.entities["c"].transform.translation[1];
        assert!((y - 2.5).abs() < 1e-4, "{y}");
    }

    #[test]
    fn paint_copy_mirror_and_scatter() {
        let mut editor = Editor::new(Project::new("b")).unwrap();
        run(
            &mut editor,
            serde_json::json!([
                {"op": "terrain_create", "id": "g", "center": [0, 1, 0], "size": [8, 8], "spacing": 1, "material": "#00ff00"},
                {"op": "terrain_paint", "id": "g", "material": "#ff0000", "at": [-4, -4], "radius": 3, "strength": 1},
                {"op": "terrain_create", "id": "post", "center": [0, 0, 0], "size": [1, 1], "spacing": 1},
                {"op": "array", "ids": ["post"], "count": 2, "offset": [2, 0, 0]},
                {"op": "mirror", "ids": ["post-2"], "axis": "x", "at": 0},
                {"op": "scatter", "id": "post", "count": 3, "min": [-2, -2], "max": [2, 2], "on": "g"},
            ]),
        );
        let project = &editor.project;
        assert_eq!(project.entities.len(), 8);
        let scene = evaluate(project).unwrap();
        let ground = scene.meshes.iter().find(|m| m.entity_id == "g").unwrap();
        let root = std::env::temp_dir();
        let surface = crate::material::surface(project, ground, &root)
            .unwrap()
            .unwrap();
        // Painted red in one corner, still green in the other.
        let corner = surface.sample([0.01, 0.01]).color;
        assert!(corner[0] > 0.7 && corner[1] < 0.1, "{corner:?}");
        assert_eq!(surface.sample([7.9, 7.9]).color, [0., 1., 0.]);
        // Scattered posts stand on the ground at height 1.
        let heights: Vec<f32> = project
            .entities
            .values()
            .map(|e| e.transform.translation[1])
            .filter(|y| *y == 1.)
            .collect();
        assert_eq!(heights.len(), 4);
    }
}
