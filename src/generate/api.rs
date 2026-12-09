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
    }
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
    prefab: String,
    #[serde(default)]
    pivot: Option<V3>,
    #[serde(default)]
    transform: Option<Transform>,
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
    terrain.set(
        "ground",
        scope.create_function(move |_, (x, z): (f32, f32)| {
            Ok(crate::geometry::ground(project, [x, z]))
        })?,
    )?;
    globals.set("terrain", terrain)?;

    let loaded = lua.create_table()?;
    let modules = modules.clone();
    globals.set(
        "require",
        lua.create_function(move |lua, name: String| {
            let known: Value = loaded.get(name.as_str())?;
            if !known.is_nil() {
                return Ok(known);
            }
            let source = modules
                .get(&name)
                .ok_or_else(|| mlua::Error::runtime(format!("no module `{name}`")))?;
            let made: Value = lua.load(source).set_name(name.as_str()).eval()?;
            loaded.set(name, made.clone())?;
            Ok(made)
        })?,
    )?;

    let ctx = lua.create_table()?;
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
            o.borrow_mut().placements.push(Placement {
                id: p.id,
                prefab: p.prefab,
                pivot: p.pivot,
                transform: p.transform.unwrap_or_default(),
                hidden: p.hidden,
                group: p.group,
            });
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
    crate::geom::stone::install(lua)?;
    Ok(ctx)
}
