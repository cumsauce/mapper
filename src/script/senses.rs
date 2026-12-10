//! What a script reads besides the entities, and the edits that are not a
//! whole entity: the same senses MCP offers (evaluated geometry, sections,
//! routes, spawns, the project's assets and materials), partial patches,
//! filtered lists and the world settings.
use super::{State, give, read};
use crate::{
    World,
    diagnostics::{
        self,
        sections::{SectionRequest, section_map},
        surfaces::{Geometry, GeometryScope, Space},
    },
    filter::Filter,
};
use mlua::{Lua, Scope, Table, UserData, UserDataMethods, Value};
use serde::Deserialize;
use serde_json::json;
use std::path::PathBuf;

/// The `map` functions this module adds (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
    crate::api::luau(
        "map.find",
        "(filter: Filter) -> {Entity}",
        "The entities matching every field given: `ids`, `kind`, `group`, `name` (part of ID or name) and plan `area`.",
    ),
    crate::api::luau(
        "map.patch",
        "(id: string, set: {[string]: any}) -> Entity",
        "Change part of an entity and return it: objects merge, arrays and values replace, nil fields are kept.",
    ),
    crate::api::luau(
        "map.unset",
        "(id: string, fields: {string}) -> Entity",
        "Clear optional fields, such as `group`, given as dotted paths; returns the entity.",
    ),
    crate::api::luau(
        "map.world",
        "() -> World",
        "The world settings: clear color and atmosphere.",
    ),
    crate::api::luau(
        "map.set_world",
        "(world: World) -> ()",
        "Replace the world settings; a changed sun path aims the Sun light when the edit lands.",
    ),
    crate::api::luau(
        "map.space",
        "(spec: SpaceSpec?) -> Space",
        "A snapshot of the map's evaluated surfaces (brushes after cuts, meshes, terrain, generated geometry, linked models and colliders) to measure many times.",
    ),
    crate::api::luau(
        "map.measure",
        "(a: string, b: string, clearance: number?, solid: boolean?) -> Measure",
        "Closest points of two entities and the gap between them; `solid` adds shared volume for closed solids.",
    ),
    crate::api::luau(
        "map.section",
        "(axis: \"x\" | \"y\" | \"z\", at: number, ids: {string}?, offset: number?) -> Section",
        "Where an axis-aligned plane cuts the map's surfaces and colliders, as segments per entity: 4096 at a time from `offset`.",
    ),
    crate::api::luau(
        "map.route",
        "(spec: Route) -> RouteCheck",
        "Whether a body can walk from one point to another over the map's collision geometry.",
    ),
    crate::api::luau(
        "map.spawns",
        "(marker: string?, standing: number?, drop: number?) -> SpawnReport",
        "Floor and headroom at visible `spawn` markers, or one marker.",
    ),
    crate::api::luau(
        "map.assets",
        "(query: string?) -> {Asset}",
        "The glTF models in the map's project folder, with their size relative to their origin.",
    ),
    crate::api::luau(
        "map.materials",
        "(query: string?) -> {Material}",
        "The tiling materials the map can use, as `material` values with their tile size.",
    ),
    crate::api::luau(
        "selection",
        "{string}",
        "The IDs selected when the tool or script was run; empty when nothing was.",
    ),
    crate::api::luau(
        "Space:bounds",
        "(self: Space) -> Bounds?",
        "The box around every surface in the snapshot, or nil if it is empty.",
    ),
    crate::api::luau(
        "Space:raycast",
        "(self: Space, origin: Vec3, direction: Vec3, max: number?) -> Hit?",
        "The first surface along a ray, within `max` meters.",
    ),
    crate::api::luau(
        "Space:closest",
        "(self: Space, point: Vec3, max: number?) -> Hit?",
        "The surface point nearest a point, within `max` meters.",
    ),
    crate::api::luau(
        "Space:ground",
        "(self: Space, x: number, z: number) -> Hit?",
        "The highest surface over a plan point.",
    ),
    crate::api::luau(
        "Space:unavailable",
        "(self: Space) -> {Unavailable}",
        "What could not be evaluated, such as a linked model of an unsaved map; queries do not see it.",
    ),
];

/// Shapes these functions take and give.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "Filter",
        "{ ids: {string}?, kind: string?, group: string?, name: string?, area: { min: Vec2, max: Vec2 }? }",
        "Which entities to list; every field given must match.",
    ),
    crate::api::shape(
        "SpaceSpec",
        "{ ids: {string}?, without: {string}?, scope: (\"visual\" | \"collision\" | \"all\")? }",
        "What a snapshot holds: only `ids`, or everything but `without`; visual surfaces (the default), colliders or both.",
    ),
    crate::api::shape(
        "Bounds",
        "{ min: Vec3, max: Vec3 }",
        "An axis-aligned box in world meters.",
    ),
    crate::api::shape(
        "Hit",
        "{ entity_id: string, position: Vec3, distance_m: number, normal: Vec3, source: string }",
        "A surface point: whose it is, where, how far from the query and which way it faces.",
    ),
    crate::api::shape(
        "Unavailable",
        "{ entity_id: string, reason: string, detail: string? }",
        "An entity a query could not evaluate, and why.",
    ),
    crate::api::shape(
        "Measure",
        "{ measurement: { distance_m: number, point_a: Vec3, point_b: Vec3, meets_clearance: boolean? }?, solid: any?, unavailable: {Unavailable} }",
        "The gap between two entities, with the closest point on each.",
    ),
    crate::api::shape(
        "Section",
        "{ sections: {{ entity_id: string, source: string, segments: {{{number}}} }}, unavailable: {Unavailable}, total_segments: number, next_offset: number? }",
        "Segments in the plane's own two coordinates (`z, y` across X, `x, z` across Y, `x, y` across Z).",
    ),
    crate::api::shape(
        "Route",
        "{ from: Vec3, to: Vec3, via: {Vec3}?, radius: number?, height: number?, step: number?, max_slope: number?, cell: number? }",
        "A walk to check and the body making it: radius 0.3, height 1.8, step 0.3 m and 45 degrees unless given.",
    ),
    crate::api::shape(
        "RouteCheck",
        "{ reachable: boolean?, computed_reachable: boolean, message: string, cell_m: number, unavailable: {Unavailable} }",
        "Whether the walk is possible; `reachable` is nil when something could not be evaluated.",
    ),
    crate::api::shape(
        "SpawnReport",
        "{ checks: {{ marker_id: string, passed: boolean?, supported: boolean, below: Hit?, obstruction: Hit?, inside_colliders: {string} }}, unsupported_colliders: {string} }",
        "Each spawn marker's floor, headroom and enclosing colliders.",
    ),
    crate::api::shape(
        "Asset",
        "{ asset: string, size: Vec3?, min: Vec3?, max: Vec3?, triangles: number, error: string? }",
        "A model as a linked_prop `asset` path; a prop resting on height h goes at y = h - min[2].",
    ),
    crate::api::shape(
        "Material",
        "{ material: string, tile_m: number, description: string, tags: {string} }",
        "A tiling material and the meters one repeat covers.",
    ),
];

fn fail(error: impl ToString) -> mlua::Error {
    mlua::Error::runtime(error.to_string())
}

fn parse<T: serde::de::DeserializeOwned>(lua: &Lua, value: Value) -> mlua::Result<T> {
    serde_json::from_value(read(lua, value)?).map_err(fail)
}

/// A snapshot of evaluated surfaces a script queries.
struct Snapshot(Space);

impl UserData for Snapshot {
    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("bounds", |lua, this, ()| {
            give(
                lua,
                &this.0.bounds().map(|b| json!({"min": b.min, "max": b.max})),
            )
        });
        methods.add_method(
            "raycast",
            |lua, this, (origin, direction, max): ([f32; 3], [f32; 3], Option<f32>)| {
                give(lua, &this.0.raycast(origin, direction, max).map_err(fail)?)
            },
        );
        methods.add_method(
            "closest",
            |lua, this, (point, max): ([f32; 3], Option<f32>)| {
                give(lua, &this.0.nearest(point, max).map_err(fail)?)
            },
        );
        methods.add_method("ground", |lua, this, (x, z): (f32, f32)| {
            give(lua, &this.0.ground(x, z))
        });
        methods.add_method("unavailable", |lua, this, ()| {
            let found: Vec<_> = this
                .0
                .unavailable
                .iter()
                .map(|(id, reason, detail)| {
                    json!({"entity_id": id, "reason": reason, "detail": detail})
                })
                .collect();
            give(lua, &found)
        });
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct SpaceSpec {
    #[serde(default)]
    ids: Option<Vec<String>>,
    #[serde(default)]
    without: Vec<String>,
    #[serde(default)]
    scope: Scoped,
}

#[derive(Deserialize, Default, Clone, Copy)]
#[serde(rename_all = "snake_case")]
enum Scoped {
    #[default]
    Visual,
    Collision,
    All,
}

impl From<Scoped> for GeometryScope {
    fn from(scope: Scoped) -> Self {
        match scope {
            Scoped::Visual => Self::Visual,
            Scoped::Collision => Self::Collision,
            Scoped::All => Self::All,
        }
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Route {
    from: [f32; 3],
    to: [f32; 3],
    #[serde(default)]
    via: Vec<[f32; 3]>,
    radius: Option<f32>,
    height: Option<f32>,
    step: Option<f32>,
    max_slope: Option<f32>,
    cell: Option<f32>,
}

pub(crate) fn install<'scope, 'env, 'p>(
    scope: &'scope Scope<'scope, 'env>,
    state: &'env State<'p>,
    root: &'env Option<PathBuf>,
    map: &Table,
) -> mlua::Result<()> {
    map.set(
        "find",
        scope.create_function(|lua, filter: Value| {
            let filter: Filter = parse(lua, filter)?;
            let state = state.borrow();
            let found: Vec<_> = state
                .0
                .entities
                .values()
                .filter(|e| filter.matches(e))
                .collect();
            give(lua, &found)
        })?,
    )?;
    map.set(
        "patch",
        scope.create_function(|lua, (id, set): (String, Value)| {
            let set = read(lua, set)?;
            let set = set
                .as_object()
                .ok_or_else(|| fail("patch takes a table of the fields to change"))?;
            let mut state = state.borrow_mut();
            let (project, touched) = &mut *state;
            let old = project
                .entities
                .get(&id)
                .ok_or_else(|| fail(format!("no entity `{id}`")))?;
            let changed = crate::patch::patch(old, set).map_err(fail)?;
            touched.insert(id.clone());
            let shown = give(lua, &changed)?;
            project.entities.insert(id, changed);
            Ok(shown)
        })?,
    )?;
    map.set(
        "unset",
        scope.create_function(|lua, (id, fields): (String, Vec<String>)| {
            // Lua cannot hold nil in a table, so clearing is its own call:
            // a merge patch with null at each path.
            let mut set = serde_json::Value::Object(Default::default());
            for field in &fields {
                let mut at = &mut set;
                let mut parts = field.split('.').peekable();
                while let Some(part) = parts.next() {
                    let object = at
                        .as_object_mut()
                        .ok_or_else(|| fail(format!("`{field}` crosses a cleared field")))?;
                    if parts.peek().is_none() {
                        object.insert(part.to_owned(), serde_json::Value::Null);
                        break;
                    }
                    at = object.entry(part.to_owned()).or_insert_with(|| json!({}));
                }
            }
            let mut state = state.borrow_mut();
            let (project, touched) = &mut *state;
            let old = project
                .entities
                .get(&id)
                .ok_or_else(|| fail(format!("no entity `{id}`")))?;
            let set = set.as_object().cloned().unwrap_or_default();
            let changed = crate::patch::patch(old, &set).map_err(fail)?;
            touched.insert(id.clone());
            let shown = give(lua, &changed)?;
            project.entities.insert(id, changed);
            Ok(shown)
        })?,
    )?;
    map.set(
        "world",
        scope.create_function(|lua, ()| give(lua, &state.borrow().0.world))?,
    )?;
    map.set(
        "set_world",
        scope.create_function(|lua, world: Value| {
            let world: World = parse(lua, world)?;
            state.borrow_mut().0.world = world;
            Ok(())
        })?,
    )?;
    map.set(
        "space",
        scope.create_function(|lua, spec: Option<Value>| {
            let spec: SpaceSpec = match spec {
                Some(spec) => parse(lua, spec)?,
                None => SpaceSpec::default(),
            };
            let state = state.borrow();
            let space = if spec.without.is_empty() {
                Geometry::evaluate(
                    state.0,
                    root.as_deref(),
                    spec.scope.into(),
                    spec.ids.as_deref(),
                )
                .map_err(fail)?
                .into_space()
            } else {
                let mut kept = state.0.clone();
                for id in &spec.without {
                    kept.entities.remove(id);
                }
                Geometry::evaluate(
                    &kept,
                    root.as_deref(),
                    spec.scope.into(),
                    spec.ids.as_deref(),
                )
                .map_err(fail)?
                .into_space()
            };
            lua.create_userdata(Snapshot(space))
        })?,
    )?;
    map.set(
        "measure",
        scope.create_function(
            |lua, (a, b, clearance, solid): (String, String, Option<f32>, Option<bool>)| {
                let state = state.borrow();
                let ids = [a, b];
                let geometry =
                    Geometry::evaluate(state.0, root.as_deref(), GeometryScope::All, Some(&ids))
                        .map_err(fail)?;
                let report = diagnostics::pairs::measure_pair(
                    geometry,
                    &ids[0],
                    &ids[1],
                    clearance,
                    solid.unwrap_or(false),
                )
                .map_err(fail)?;
                give(lua, &report)
            },
        )?,
    )?;
    map.set(
        "section",
        scope.create_function(
            |lua, (axis, at, ids, offset): (String, f32, Option<Vec<String>>, Option<usize>)| {
                let axis = match axis.as_str() {
                    "x" => scene_queries::SectionAxis::X,
                    "y" => scene_queries::SectionAxis::Y,
                    "z" => scene_queries::SectionAxis::Z,
                    other => return Err(fail(format!("no axis `{other}`; use x, y or z"))),
                };
                let state = state.borrow();
                let report = section_map(
                    state.0,
                    root.as_deref(),
                    SectionRequest {
                        axis,
                        at_m: at,
                        entity_ids: ids.as_deref(),
                        include_colliders: true,
                        offset: offset.unwrap_or(0),
                        limit: 4096,
                    },
                )
                .map_err(fail)?;
                give(lua, &report)
            },
        )?,
    )?;
    map.set(
        "route",
        scope.create_function(|lua, spec: Value| {
            let spec: Route = parse(lua, spec)?;
            let body = scene_queries::walk::Agent::default();
            let walk = scene_queries::walk::WalkSpec {
                from: spec.from,
                to: spec.to,
                via: spec.via,
                agent: Some(scene_queries::walk::Agent {
                    radius: spec.radius.unwrap_or(body.radius),
                    height: spec.height.unwrap_or(body.height),
                    step: spec.step.unwrap_or(body.step),
                    max_slope: spec.max_slope.unwrap_or(body.max_slope),
                }),
                cell: spec.cell,
                max_snap_m: Some(0.5),
            };
            let state = state.borrow();
            give(
                lua,
                &diagnostics::routes::check_route(state.0, walk).map_err(fail)?,
            )
        })?,
    )?;
    map.set(
        "spawns",
        scope.create_function(
            |lua, (marker, standing, drop): (Option<String>, Option<f32>, Option<f32>)| {
                let state = state.borrow();
                let report = diagnostics::check_spawns(
                    state.0,
                    marker.as_deref(),
                    standing.unwrap_or(1.8),
                    drop.unwrap_or(0.5),
                )
                .map_err(fail)?;
                give(lua, &report)
            },
        )?,
    )?;
    map.set(
        "assets",
        scope.create_function(|lua, query: Option<String>| {
            let root = root
                .as_deref()
                .ok_or_else(|| fail("save the map first; assets sit beside it"))?;
            let (assets, _) = diagnostics::list_assets(root, query.as_deref().unwrap_or(""));
            give(lua, &assets)
        })?,
    )?;
    map.set(
        "materials",
        scope.create_function(|lua, query: Option<String>| {
            let root = root.clone().unwrap_or_else(|| ".".into());
            let query = query.unwrap_or_default().to_lowercase();
            let found: Vec<_> = crate::material::library(&root)
                .into_iter()
                .filter(|entry| {
                    std::iter::once(&entry.name)
                        .chain(std::iter::once(&entry.description))
                        .chain(&entry.tags)
                        .any(|text| text.to_lowercase().contains(&query))
                })
                .map(|entry| {
                    json!({
                        "material": format!("{}{}", crate::material::PREFIX, entry.name),
                        "tile_m": entry.tile,
                        "description": entry.description,
                        "tags": entry.tags,
                    })
                })
                .collect();
            give(lua, &found)
        })?,
    )?;
    Ok(())
}
