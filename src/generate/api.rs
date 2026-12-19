//! The Luau side of a generator: what `ctx`, `draw`, `geo`, `paint` and the
//! other globals are, written against the same plain data the MCP service uses.
use super::{
    Output,
    cache::{Reads, tag},
};
use crate::{
    Entity, EntityKind, Project, Transform,
    generate::draw::Drawing,
    instance::Placement,
    procedural as paint,
    script::{give, read},
};
use mlua::{Lua, Scope, Table, UserData, UserDataMethods, Value};
use serde::Deserialize;
use std::{cell::RefCell, collections::BTreeMap, rc::Rc};

type V2 = [f32; 2];

/// A map's terrains, found the first time a height is looked up.
#[derive(Clone)]
struct Lazy<'a>(
    Rc<std::cell::OnceCell<Vec<&'a crate::Entity>>>,
    &'a crate::Project,
);

impl<'a> Lazy<'a> {
    fn get(&self) -> &[&'a crate::Entity] {
        self.0.get_or_init(|| crate::geometry::terrains(self.1))
    }
}
type V3 = [f32; 3];

/// A mesh under construction, handed to Luau. Natives may draw into `mesh`.
pub(crate) struct Draw {
    pub(crate) mesh: Drawing,
    out: Rc<RefCell<Output>>,
}

impl UserData for Draw {
    fn add_methods<M: UserDataMethods<Self>>(m: &mut M) {
        m.add_method_mut(
            "triangle",
            |_, d, (mat, p, toward): (String, [V3; 3], V3)| {
                d.mesh.triangle(&mat, p, toward);
                Ok(())
            },
        );
        m.add_method_mut("quad", |_, d, (mat, p, toward): (String, [V3; 4], V3)| {
            d.mesh.quad(&mat, p, toward);
            Ok(())
        });
        m.add_method_mut(
            "textured",
            |_, d, (mat, p, uvs, toward): (String, [V3; 4], [V2; 4], V3)| {
                d.mesh.textured(&mat, p, uvs, toward);
                Ok(())
            },
        );
        m.add_method_mut(
            "mesh",
            |_, d, (mat, points, uvs, indices, toward): (String, Vec<V3>, Vec<V2>, Vec<u32>, V3)| {
                d.mesh
                    .indexed(&mat, &points, &uvs, &indices, toward)
                    .map_err(mlua::Error::runtime)
            },
        );
        m.add_method_mut("floor", |_, d, (mat, ring, y): (String, Vec<V2>, f32)| {
            d.mesh.floor(&mat, &ring, y);
            Ok(())
        });
        m.add_method_mut(
            "wall",
            |_, d, (mat, a, b, bottom, top, toward): (String, V2, V2, f32, f32, V2)| {
                d.mesh.wall(&mat, a, b, [bottom, top], toward);
                Ok(())
            },
        );
        m.add_method_mut(
            "weather",
            |_, d, (seed, amount, grain, clean): (String, f32, f32, Option<Vec<String>>)| {
                let clean = clean.unwrap_or_default();
                let clean: Vec<&str> = clean.iter().map(String::as_str).collect();
                d.mesh.weather(&seed, amount, grain, &clean);
                Ok(())
            },
        );
        // Turns the parts into mesh patches `owner#n`, in the owner's group,
        // at a level of detail ("all", the usual, "near" or "far").
        m.add_method_mut(
            "emit",
            |_,
             d,
             (owner, name, group, detail): (
                String,
                Option<String>,
                Option<String>,
                Option<String>,
            )| {
                let detail = match detail.as_deref() {
                    None | Some("all") => crate::Detail::All,
                    Some("near") => crate::Detail::Near,
                    Some("far") => crate::Detail::Far,
                    Some(other) => {
                        return Err(fail(format!(
                            "emit: detail is all, near or far, not `{other}`"
                        )));
                    }
                };
                let mut stand = Entity::new(
                    owner.clone(),
                    name.unwrap_or_else(|| owner.clone()),
                    EntityKind::Marker {
                        category: String::new(),
                    },
                );
                stand.group = group;
                let mesh = std::mem::take(&mut d.mesh);
                d.out
                    .borrow_mut()
                    .entities
                    .extend(mesh.entities(&stand, detail));
                Ok(())
            },
        );
        // Turns the parts into the mesh patches of a piece (see
        // `Out.piece`), at a level of detail.
        m.add_method_mut("piece", |_, d, (name, detail): (String, Option<String>)| {
            let (level, tag) = match detail.as_deref() {
                None | Some("all") => (crate::Detail::All, "all"),
                Some("near") => (crate::Detail::Near, "near"),
                Some("far") => (crate::Detail::Far, "far"),
                Some(other) => {
                    return Err(fail(format!(
                        "piece: detail is all, near or far, not `{other}`"
                    )));
                }
            };
            let stand = Entity::new(
                tag.to_owned(),
                name.clone(),
                EntityKind::Marker {
                    category: String::new(),
                },
            );
            let mesh = std::mem::take(&mut d.mesh);
            let members = mesh.entities(&stand, level).collect();
            crate::instance::add_to_piece(&mut d.out.borrow_mut().pieces, &name, members);
            Ok(())
        });
    }
}

/// What a generator finds besides the shared natives (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "plugin.data",
        "(name: string) -> {[string]: any}",
        "The merged object of the plugins' JSON data file `name` (such as `keep_clear.json`), or empty. A generator's cached results are kept only while the data files stay the same.",
    ),
    crate::api::luau(
        "draw.new",
        "() -> Draw",
        "A mesh to draw into; `d:emit` turns it into entities.",
    ),
    crate::api::luau(
        "Draw:triangle",
        "(self: Draw, material: string, p: {Vec3}, toward: Vec3) -> ()",
        "A triangle facing `toward`.",
    ),
    crate::api::luau(
        "Draw:quad",
        "(self: Draw, material: string, p: {Vec3}, toward: Vec3) -> ()",
        "A quad of four corners facing `toward`.",
    ),
    crate::api::luau(
        "Draw:textured",
        "(self: Draw, material: string, p: {Vec3}, uvs: {Vec2}, toward: Vec3) -> ()",
        "A quad with its own texture coordinates.",
    ),
    crate::api::luau(
        "Draw:mesh",
        "(self: Draw, material: string, points: {Vec3}, uvs: {Vec2}, indices: {number}, toward: Vec3) -> ()",
        "Triangles in one call: a texture coordinate for each point, three one-based indices a triangle, each facing `toward`. For surfaces of thousands of triangles, where a call each is slow.",
    ),
    crate::api::luau(
        "Draw:floor",
        "(self: Draw, material: string, ring: Ring, y: number) -> ()",
        "A flat floor filling a ring at height `y`.",
    ),
    crate::api::luau(
        "Draw:wall",
        "(self: Draw, material: string, a: Vec2, b: Vec2, bottom: number, top: number, toward: Vec2) -> ()",
        "A wall from `a` to `b` between two heights, facing `toward`.",
    ),
    crate::api::luau(
        "Draw:weather",
        "(self: Draw, seed: string, amount: number, grain: number, clean: {string}?) -> ()",
        "Weather what is drawn so far, except the `clean` materials.",
    ),
    crate::api::luau(
        "Draw:piece",
        "(self: Draw, name: string, detail: (\"all\" | \"near\" | \"far\")?) -> ()",
        "Turn what is drawn into the mesh patches of the piece `name` (see `Out.piece`), at a level of detail.",
    ),
    crate::api::luau(
        "Draw:emit",
        "(self: Draw, owner: string, name: string?, group: string?, detail: (\"all\" | \"near\" | \"far\")?) -> ()",
        "Turn what is drawn into mesh patches `owner#n`, at a level of detail.",
    ),
    crate::api::luau(
        "geo.triangulate",
        "(ring: Ring) -> {{number}}",
        "Triangles filling a ring, as one-based corner indices.",
    ),
    crate::api::luau(
        "geo.seed",
        "(name: string) -> number",
        "A repeatable seed from a name.",
    ),
    crate::api::luau(
        "paint.material",
        "(sheet: {[string]: any}) -> string",
        "The name of a generated shader material for a paint sheet.",
    ),
    crate::api::luau(
        "noise",
        "(p: Vec2, size: Vec2, seed: number) -> number",
        "Smooth repeatable noise at a plan point, with features `size` meters apart.",
    ),
    crate::api::luau(
        "terrain.ground",
        "(x: number, z: number) -> number?",
        "The terrain height under a plan point, or nil.",
    ),
    crate::api::luau(
        "terrain.grid",
        "(x: number, z: number, reach: number?) -> TerrainGrid?",
        "The cells of the terrain under a plan point (the one `terrain.ground` reads): the finest drawn within `reach` m of it (default 0), or nil.",
    ),
    crate::api::luau(
        "terrain.pieces",
        "(ring: {Vec2}, holes: {{Vec2}}?) -> {{Vec2}}?",
        "Plan triangles filling a ring less its holes, cut along the triangles the terrain under its first corner over one is drawn as (at every level of detail), so a surface draped from them lies over one terrain triangle each; nil when no corner is over a terrain.",
    ),
    crate::api::luau(
        "terrain.mesh",
        "(ring: {Vec2}, holes: {{Vec2}}?) -> { points: {Vec2}, indices: {number} }?",
        "`terrain.pieces` as an indexed mesh: each plan point once (points within a millimetre are one) and three one-based indices a triangle, ready for `Draw:mesh`. Much cheaper to walk than the pieces.",
    ),
    crate::api::luau(
        "require",
        "(name: string) -> any",
        "A module from the plugin's `lib` folder, loaded once.",
    ),
    crate::api::luau(
        "Ctx.entities",
        "(kind: string?) -> {Entity}",
        "Entities of a kind (or all). For the generator's own kinds, one entity at a time when it builds per entity.",
    ),
    crate::api::luau(
        "Ctx.near",
        "(kind: string, area: {number}) -> {Entity}",
        "Every entity of a kind, the generator's own kinds too, whose points come within the plan area `{min x, min z, max x, max z}`: the neighbours of what it builds. The result can hold an entity more than meets the area, never one less. A cached build is redone when one of them changes.",
    ),
    crate::api::luau("Ctx.get", "(id: string) -> Entity?", "One entity, or nil."),
    crate::api::luau(
        "Ctx.shard",
        "() -> (number, number)",
        "Which part of its work a generator declared with `shards` does: `index, count`, index from 1. Every part runs the whole script side by side; each builds its share and the outputs are joined in shard order. `1, 1` for any other generator.",
    ),
    crate::api::luau(
        "Ctx.seed",
        "(name: string) -> number",
        "A repeatable seed from a name.",
    ),
    crate::api::luau("Ctx.out", "Out", "Where the generator puts what it makes."),
    crate::api::luau(
        "Out.entity",
        "(entity: NewEntity) -> ()",
        "Add an entity; `name`, `revision` and transform fields may be left out.",
    ),
    crate::api::luau(
        "Out.place",
        "(placement: Placement) -> ()",
        "Place a prefab group of the map (`prefab`) or a piece (`piece`).",
    ),
    crate::api::luau(
        "Out.piece",
        "(name: string, entities: {NewEntity}) -> ()",
        "Build a piece once: entities in its own frame, origin where it is placed. Place it with `out.place { piece = name }` as often as needed; export stores it once and draws each placement as a copy. Entities are added by ID: one the piece already has is ignored, so a piece built again is unchanged, and one built differently needs another name.",
    ),
    crate::api::luau(
        "Out.warn",
        "(text: string) -> ()",
        "A warning shown with the map.",
    ),
    crate::api::luau(
        "Out.stand_in",
        "(kind: string) -> ()",
        "Say that entities of `kind` are drawn as plain stand-ins.",
    ),
    crate::api::luau(
        "Out.data",
        "(name: string, value: any) -> ()",
        "A named result for exports, reports and `generated.data`, such as `lanes`.",
    ),
];

/// Shapes generators take and give.
pub(crate) const SHAPES: &[crate::api::Shape] = &[crate::api::shape(
    "Placement",
    "{ id: string, prefab: string?, piece: string?, pivot: Vec3?, transform: Transform?, hidden: boolean?, group: string? }",
    "A prefab group or a piece placed in the map; give one of `prefab` and `piece` (a piece has no pivot: its origin is placed).",
)];

/// A transform from a table that may leave out any of its fields.
fn partial(given: Option<serde_json::Map<String, serde_json::Value>>) -> Result<Transform, String> {
    let mut transform = serde_json::to_value(Transform::default()).map_err(|e| e.to_string())?;
    for (key, value) in given.into_iter().flatten() {
        transform[key] = value;
    }
    serde_json::from_value(transform).map_err(|e| format!("transform: {e}"))
}

/// An entity from a table that may leave out what has a usual value.
fn entity(mut json: serde_json::Value) -> Result<Entity, String> {
    let map = json.as_object_mut().ok_or("an entity is a table")?;
    let id = map
        .get("id")
        .and_then(|v| v.as_str())
        .ok_or("an entity needs an id")?
        .to_owned();
    map.entry("name").or_insert_with(|| id.clone().into());
    map.entry("revision").or_insert(0.into());
    let mut transform = serde_json::to_value(Transform::default()).map_err(|e| e.to_string())?;
    if let Some(given) = map.get("transform").and_then(|v| v.as_object()) {
        for (key, value) in given {
            transform[key] = value.clone();
        }
    }
    map.insert("transform".into(), transform);
    serde_json::from_value(json).map_err(|e| format!("entity `{id}`: {e}"))
}

#[derive(Deserialize)]
struct Place {
    id: String,
    #[serde(default)]
    prefab: Option<String>,
    #[serde(default)]
    piece: Option<String>,
    #[serde(default)]
    pivot: Option<V3>,
    #[serde(default)]
    transform: Option<serde_json::Map<String, serde_json::Value>>,
    #[serde(default)]
    hidden: bool,
    #[serde(default)]
    group: Option<String>,
}

fn fail(error: impl ToString) -> mlua::Error {
    mlua::Error::runtime(error.to_string())
}

/// What a run reads: the project, and with `only` the one entity of the
/// generator's own kinds it builds. Other reads are recorded in `reads`.
pub(super) struct Input<'env> {
    pub project: &'env Project,
    pub only: Rc<std::cell::Cell<Option<&'env Entity>>>,
    /// Which part of a sharded generator's work this run does.
    pub shard: Rc<std::cell::Cell<(u32, u32)>>,
    pub own: &'env [String],
    pub reads: Rc<RefCell<Reads>>,
}

/// Sets up the globals and returns `ctx`.
pub(super) fn install<'scope, 'env>(
    lua: &Lua,
    scope: &'scope Scope<'scope, 'env>,
    input: Input<'env>,
    out: &Rc<RefCell<Output>>,
    modules: &BTreeMap<String, String>,
) -> mlua::Result<Table> {
    let Input {
        project,
        only,
        shard,
        own,
        reads,
    } = input;
    let globals = lua.globals();

    let drawing = lua.create_table()?;
    let sink = out.clone();
    drawing.set(
        "new",
        lua.create_function(move |_, ()| {
            Ok(Draw {
                mesh: Drawing::default(),
                out: sink.clone(),
            })
        })?,
    )?;
    globals.set("draw", drawing)?;

    let geo = crate::geom::geo(lua)?;
    geo.set(
        "triangulate",
        lua.create_function(|_, ring: Vec<V2>| {
            // One-based, as Luau counts.
            Ok(super::draw::triangulate(&ring)
                .into_iter()
                .map(|t| t.map(|i| i + 1))
                .collect::<Vec<_>>())
        })?,
    )?;
    geo.set(
        "seed",
        lua.create_function(|_, name: String| Ok(paint::seed(&name)))?,
    )?;
    globals.set("geo", geo)?;
    crate::geom::install(lua)?;
    crate::script::json::install(lua)?;

    let material = lua.create_table()?;
    material.set(
        "material",
        lua.create_function(|lua, sheet: Value| {
            let sheet: paint::Sheet = serde_json::from_value(read(lua, sheet)?).map_err(fail)?;
            Ok(sheet.material())
        })?,
    )?;
    globals.set("paint", material)?;

    globals.set(
        "noise",
        lua.create_function(|_, (p, size, seed): (V2, V2, u32)| {
            Ok(mapper_terrain::surface::noise(p, size, seed))
        })?,
    )?;
    let terrain = lua.create_table()?;
    // The map's terrains, found once for every height looked up.
    let found: Rc<std::cell::OnceCell<Vec<&crate::Entity>>> = Rc::default();
    let terrains = Lazy(found, project);
    let (for_grid, for_pieces, for_mesh) = (terrains.clone(), terrains.clone(), terrains.clone());
    terrain.set(
        "ground",
        scope.create_function(move |_, (x, z): (f32, f32)| {
            Ok(crate::geometry::ground_among(terrains.get(), [x, z]))
        })?,
    )?;
    terrain.set(
        "grid",
        scope.create_function(move |lua, (x, z, reach): (f32, f32, Option<f32>)| {
            match crate::geometry::ground_grid(for_grid.get(), [x, z], reach.unwrap_or(0.)) {
                Some((origin, cell)) => {
                    let t = lua.create_table()?;
                    t.set("origin", origin)?;
                    t.set("cell", cell)?;
                    Ok(Some(t))
                }
                None => Ok(None),
            }
        })?,
    )?;
    terrain.set(
        "pieces",
        scope.create_function(move |_, (ring, holes): (Vec<V2>, Option<Vec<Vec<V2>>>)| {
            match crate::geometry::ground_pieces(
                for_pieces.get(),
                &ring,
                &holes.unwrap_or_default(),
            ) {
                Some(pieces) => pieces.map(Some).map_err(mlua::Error::runtime),
                None => Ok(None),
            }
        })?,
    )?;
    terrain.set(
        "mesh",
        scope.create_function(move |lua, (ring, holes): (Vec<V2>, Option<Vec<Vec<V2>>>)| {
            match crate::geometry::ground_pieces(for_mesh.get(), &ring, &holes.unwrap_or_default())
            {
                Some(pieces) => {
                    let pieces = pieces.map_err(mlua::Error::runtime)?;
                    crate::geom::terrain::indexed(lua, &pieces).map(Some)
                }
                None => Ok(None),
            }
        })?,
    )?;
    globals.set("terrain", terrain)?;

    crate::script::install_require(lua, modules)?;
    crate::plugin::assets::install(lua, crate::plugin::assets::from_active())?;

    let ctx = lua.create_table()?;
    ctx.set("shard", lua.create_function(move |_, ()| Ok(shard.get()))?)?;
    let noted = reads.clone();
    ctx.set(
        "entities",
        scope.create_function(move |lua, kind: Option<String>| {
            let kind = kind.as_deref();
            let mine = kind.is_some_and(|k| own.iter().any(|o| o == k));
            // The entities a generator builds are part of its cache key.
            if !mine {
                noted.borrow_mut().kind(kind);
            }
            let found: Vec<&Entity> = match only.get() {
                Some(one) if mine => [one]
                    .into_iter()
                    .filter(|e| kind.is_none_or(|k| tag(&e.kind) == k))
                    .collect(),
                _ => project
                    .entities
                    .values()
                    .filter(|e| kind.is_none_or(|k| tag(&e.kind) == k))
                    .collect(),
            };
            give(lua, &found)
        })?,
    )?;
    let noted = reads.clone();
    ctx.set(
        "near",
        scope.create_function(move |lua, (kind, area): (String, [f64; 4])| {
            noted.borrow_mut().near(&kind, area);
            let links = super::bounds::links_of(&kind);
            let found: Vec<&Entity> = project
                .entities
                .values()
                .filter(|e| tag(&e.kind) == kind)
                .filter(|e| {
                    super::bounds::plan_bounds(e, project, &links)
                        .is_some_and(|b| super::bounds::meet(b, area))
                })
                .collect();
            give(lua, &found)
        })?,
    )?;
    ctx.set(
        "get",
        scope.create_function(move |lua, id: String| {
            reads.borrow_mut().id(&id);
            match project.entities.get(&id) {
                Some(found) => give(lua, found),
                None => Ok(Value::Nil),
            }
        })?,
    )?;
    ctx.set(
        "seed",
        lua.create_function(|_, name: String| Ok(paint::seed(&name)))?,
    )?;

    let sink = lua.create_table()?;
    let o = out.clone();
    sink.set(
        "entity",
        lua.create_function(move |lua, value: Value| {
            let made = entity(read(lua, value)?).map_err(fail)?;
            o.borrow_mut().entities.push(made);
            Ok(())
        })?,
    )?;
    let o = out.clone();
    sink.set(
        "place",
        lua.create_function(move |lua, value: Value| {
            let p: Place = serde_json::from_value(read(lua, value)?).map_err(fail)?;
            let (prefab, piece) = match (p.prefab, p.piece) {
                (Some(prefab), None) => (prefab, false),
                (None, Some(piece)) => (piece, true),
                _ => return Err(fail("a placement names one prefab or one piece")),
            };
            o.borrow_mut().placements.push(Placement {
                id: p.id,
                prefab,
                piece,
                pivot: p.pivot,
                transform: partial(p.transform).map_err(fail)?,
                hidden: p.hidden,
                group: p.group,
            });
            Ok(())
        })?,
    )?;
    let o = out.clone();
    sink.set(
        "piece",
        lua.create_function(move |lua, (name, members): (String, Value)| {
            let members: Vec<serde_json::Value> =
                serde_json::from_value(read(lua, members)?).map_err(fail)?;
            let members = members
                .into_iter()
                .map(entity)
                .collect::<Result<Vec<_>, _>>()
                .map_err(fail)?;
            if members.is_empty() {
                return Err(fail("a piece needs at least one entity"));
            }
            crate::instance::add_to_piece(&mut o.borrow_mut().pieces, &name, members);
            Ok(())
        })?,
    )?;
    let o = out.clone();
    sink.set(
        "warn",
        lua.create_function(move |_, text: String| {
            o.borrow_mut().warnings.push(text);
            Ok(())
        })?,
    )?;
    let o = out.clone();
    sink.set(
        "stand_in",
        lua.create_function(move |_, kind: String| {
            o.borrow_mut().stand_ins.insert(kind);
            Ok(())
        })?,
    )?;
    let o = out.clone();
    sink.set(
        "data",
        lua.create_function(move |lua, (name, value): (String, Value)| {
            o.borrow_mut().data.insert(name, read(lua, value)?);
            Ok(())
        })?,
    )?;
    ctx.set("out", sink)?;
    let plugin = lua.create_table()?;
    plugin.set(
        "data",
        lua.create_function(|lua, name: String| {
            crate::script::give(lua, &crate::plugin::data_file(&name))
        })?,
    )?;
    globals.set("plugin", plugin)?;
    crate::geom::stone::install(lua)?;
    Ok(ctx)
}
