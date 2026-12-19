//! `terrain`: heightfield natives. `terrain.level` flattens ground under
//! corridors, `terrain.carve` cuts a channel, `terrain.route` finds a gentle
//! way over it, and `terrain.ground` reads it.
//!
//! - `terrain.ground(x, z)`: the highest terrain under the point, or nil.
//! - `terrain.route(terrain, from, to, max_grade, water, favored)`: control
//!   points of a least-cost path that avoids steep grades and turns, after
//!   Galin et al., "Procedural generation of roads" (2010). Ground near the
//!   `favored` `[x, z]` points is cheaper; `water` is a height to stay above.
//! - `terrain.level(terrain, spec)`: see [`Level`].
//! - `terrain.open(terrain, rings)`: opens the ground inside plan rings at every level of detail.
//! - `terrain.carve(terrain, points, width, depth)`: a channel along points
//!   whose heights are the surface of what flows in it.
//! - `terrain.under(terrain, surfaces, drop)`: sinks a terrain below flat
//!   surfaces, never under their holes, see [`under`].
use crate::generate::draw::*;
use crate::script::{State, give, read};
use mlua::{Lua, Scope};

mod route;
mod shape;

pub(crate) use route::route;
pub(crate) use shape::{Level, carve, grade, level, open, sunk, under};

fn fail(error: impl ToString) -> mlua::Error {
    mlua::Error::runtime(error.to_string())
}

/// Plan triangles as `{ points, indices }`: each point once, points within
/// a millimetre being one, and three one-based indices a triangle. A triangle
/// that loses a corner this way is left out.
pub(crate) fn indexed(lua: &Lua, pieces: &[[V2; 3]]) -> mlua::Result<mlua::Table> {
    let (points, indices) = weld(pieces);
    let out = lua.create_table()?;
    out.set("points", points)?;
    out.set("indices", indices)?;
    Ok(out)
}

fn weld(pieces: &[[V2; 3]]) -> (Vec<V2>, Vec<u32>) {
    let mut found = std::collections::HashMap::new();
    let mut points = Vec::new();
    let mut indices = Vec::with_capacity(pieces.len() * 3);
    for piece in pieces {
        let corners = piece.map(|p| {
            let key = [p[0], p[1]].map(|v| (f64::from(v) * 1000.).round() as i64);
            *found.entry(key).or_insert_with(|| {
                points.push(p);
                points.len() as u32
            })
        });
        if corners[0] != corners[1] && corners[1] != corners[2] && corners[2] != corners[0] {
            indices.extend(corners);
        }
    }
    (points, indices)
}

/// The `terrain` natives of scripts (see [`crate::api`]).
pub(crate) const LUAU: &[crate::api::Luau] = &[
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
        "terrain.height",
        "(terrain: string, x: number, z: number) -> number?",
        "One terrain's height under a plan point, or nil off it.",
    ),
    crate::api::luau(
        "terrain.samples",
        "(terrain: string, origin: Vec2, spacing: number, width: number, depth: number) -> {number}",
        "One terrain's drawn heights on a grid: `width` by `depth` samples from `origin`, `spacing` meters apart, row by row with X fastest (as the `terrain_heights` op takes them). Fails where the grid runs off the terrain.",
    ),
    crate::api::luau(
        "terrain.open",
        "(terrain: string, rings: {{Vec2}}) -> ()",
        "Opens a terrain inside plan rings of [x, z] corners, at every level of detail (a pit cut in a road); its heights stay.",
    ),
    crate::api::luau(
        "terrain.route",
        "(terrain: string, from: Vec2, to: Vec2, max_grade: number, water: number?, favored: {Vec2}?) -> {Vec3}",
        "A gentle way over a terrain; ground near `favored` points is cheaper.",
    ),
    crate::api::luau(
        "terrain.level",
        "(terrain: string, spec: Level) -> ()",
        "Level a terrain under capsules, tunnelling under deep corridors.",
    ),
    crate::api::luau(
        "terrain.carve",
        "(terrain: string, points: {Vec3}, width: number, depth: number) -> ()",
        "Cut a channel along points whose heights are the surface.",
    ),
    crate::api::luau(
        "terrain.under",
        "(terrain: string, surfaces: {{Vec3} | { outline: {Vec3}, holes: {{Vec3}}? }}, drop: number?) -> number",
        "Sink a terrain under surfaces (rings, or outlines with holes left alone) so none shows through; how many samples moved.",
    ),
    crate::api::luau(
        "terrain.grade",
        "(terrain: string, surfaces: {{Vec3} | { outline: {Vec3}, holes: {{Vec3}}? }}, margin: number?) -> number",
        "Grade a terrain onto sloping surfaces: samples inside one take its height, and those within `margin` meters (default 2) ease from its nearest edge back to their own, the strongest pull winning. Holes are left alone. How many samples moved.",
    ),
];

/// What `terrain.grid` gives, for scripts and generators alike.
pub(crate) const GRID: &[crate::api::Shape] = &[crate::api::shape(
    "TerrainGrid",
    "{ origin: Vec2, cell: Vec2 }",
    "A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner.",
)];

/// Shapes the `terrain` natives take.
pub(crate) const SHAPES: &[crate::api::Shape] = &[
    crate::api::shape(
        "Capsule",
        "{ a: Vec3, b: Vec3, half: number }",
        "A piece of levelled ground: end points and half width.",
    ),
    crate::api::shape(
        "Level",
        "{ margin: number, pieces: {Capsule}, corridors: {{Capsule}}?, clear: number?, tunnel: number?, bore: number? }",
        "How to level: ease back over `margin` m; corridors tunnel where deeper than `tunnel` m, with `bore` m of headroom.",
    ),
];

pub(crate) fn install<'scope, 'env, 'p>(
    lua: &Lua,
    scope: &'scope Scope<'scope, 'env>,
    state: &'env State<'p>,
) -> mlua::Result<()> {
    let terrain = lua.create_table()?;
    terrain.set(
        "ground",
        scope.create_function(|_, (x, z): (f32, f32)| {
            Ok(crate::geometry::ground(state.borrow().0, [x, z]))
        })?,
    )?;
    terrain.set(
        "grid",
        scope.create_function(|lua, (x, z, reach): (f32, f32, Option<f32>)| {
            match crate::geometry::ground_grid(
                &crate::geometry::terrains(state.borrow().0),
                [x, z],
                reach.unwrap_or(0.),
            ) {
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
        scope.create_function(|_, (ring, holes): (Vec<V2>, Option<Vec<Vec<V2>>>)| {
            match crate::geometry::ground_pieces(
                &crate::geometry::terrains(state.borrow().0),
                &ring,
                &holes.unwrap_or_default(),
            ) {
                Some(pieces) => pieces.map(Some).map_err(fail),
                None => Ok(None),
            }
        })?,
    )?;
    terrain.set(
        "mesh",
        scope.create_function(|lua, (ring, holes): (Vec<V2>, Option<Vec<Vec<V2>>>)| {
            match crate::geometry::ground_pieces(
                &crate::geometry::terrains(state.borrow().0),
                &ring,
                &holes.unwrap_or_default(),
            ) {
                Some(pieces) => indexed(lua, &pieces.map_err(fail)?).map(Some),
                None => Ok(None),
            }
        })?,
    )?;
    terrain.set(
        "height",
        scope.create_function(|_, (id, x, z): (String, f32, f32)| {
            let state = state.borrow();
            let entity = state
                .0
                .entities
                .get(&id)
                .filter(|e| matches!(e.kind, crate::EntityKind::Terrain { .. }))
                .ok_or_else(|| fail(format!("no terrain `{id}`")))?;
            Ok(crate::geometry::terrain_height(entity, [x, z]))
        })?,
    )?;
    terrain.set(
        "samples",
        scope.create_function(
            |_, (id, origin, spacing, width, depth): (String, V2, f32, u32, u32)| {
                let state = state.borrow();
                let entity = state
                    .0
                    .entities
                    .get(&id)
                    .filter(|e| matches!(e.kind, crate::EntityKind::Terrain { .. }))
                    .ok_or_else(|| fail(format!("no terrain `{id}`")))?;
                if !(spacing > 0.) || width == 0 || depth == 0 {
                    return Err(fail("give a positive spacing and at least 1 by 1 samples"));
                }
                if u64::from(width) * u64::from(depth) > 4_000_000 {
                    return Err(fail("at most 4 million samples at once"));
                }
                let mut heights = Vec::with_capacity((width * depth) as usize);
                for b in 0..depth {
                    for a in 0..width {
                        let p = [
                            origin[0] + a as f32 * spacing,
                            origin[1] + b as f32 * spacing,
                        ];
                        heights.push(crate::geometry::terrain_height(entity, p).ok_or_else(
                            || fail(format!("({:.1}, {:.1}) is off `{id}`", p[0], p[1])),
                        )?);
                    }
                }
                Ok(heights)
            },
        )?,
    )?;
    terrain.set(
        "route",
        scope.create_function(
            |_,
             (id, from, to, max_grade, water, favored): (
                String,
                V2,
                V2,
                f32,
                Option<f32>,
                Option<Vec<V2>>,
            )| {
                route(
                    state.borrow().0,
                    &id,
                    from,
                    to,
                    max_grade,
                    water,
                    &favored.unwrap_or_default(),
                )
                .map_err(fail)
            },
        )?,
    )?;
    terrain.set(
        "level",
        scope.create_function(|lua, (id, spec): (String, mlua::Value)| {
            let spec: Level = serde_json::from_value(read(lua, spec)?).map_err(fail)?;
            let mut state = state.borrow_mut();
            let (project, touched) = &mut *state;
            level(project, &id, &spec).map_err(fail)?;
            touched.insert(id);
            Ok(())
        })?,
    )?;
    terrain.set(
        "open",
        scope.create_function(|_, (id, rings): (String, Vec<Vec<V2>>)| {
            let mut state = state.borrow_mut();
            let (project, touched) = &mut *state;
            open(project, &id, &rings).map_err(fail)?;
            touched.insert(id);
            Ok(())
        })?,
    )?;
    terrain.set(
        "carve",
        scope.create_function(
            |_, (id, points, width, depth): (String, Vec<V3>, f32, f32)| {
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                carve(project, &id, &points, width, depth).map_err(fail)?;
                touched.insert(id);
                Ok(())
            },
        )?,
    )?;
    terrain.set(
        "under",
        scope.create_function(
            |lua, (id, surfaces, drop): (String, Vec<mlua::Value>, Option<f32>)| {
                let surfaces = surfaces
                    .into_iter()
                    .map(|s| sunk(lua, s))
                    .collect::<mlua::Result<Vec<_>>>()?;
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                let moved = under(project, &id, &surfaces, drop.unwrap_or(0.35)).map_err(fail)?;
                touched.insert(id);
                Ok(moved)
            },
        )?,
    )?;
    terrain.set(
        "grade",
        scope.create_function(
            |lua, (id, surfaces, margin): (String, Vec<mlua::Value>, Option<f32>)| {
                let surfaces = surfaces
                    .into_iter()
                    .map(|s| sunk(lua, s))
                    .collect::<mlua::Result<Vec<_>>>()?;
                let mut state = state.borrow_mut();
                let (project, touched) = &mut *state;
                let moved = grade(project, &id, &surfaces, margin.unwrap_or(2.)).map_err(fail)?;
                touched.insert(id);
                Ok(moved)
            },
        )?,
    )?;
    super::contour::add(scope, state, &terrain)?;
    let _ = give::<()>;
    lua.globals().set("terrain", terrain)
}

#[cfg(test)]
mod tests {
    #[test]
    fn welded_pieces_share_their_points_and_drop_slivers() {
        let pieces = [
            [[0., 0.], [1., 0.], [0., 1.]],
            // Shares an edge, a hair off at one end.
            [[1.0002, 0.], [1., 1.], [0., 1.]],
            // Two corners within a millimetre: no triangle left.
            [[1., 1.], [1.0003, 1.], [2., 2.]],
        ];
        let (points, indices) = super::weld(&pieces);
        assert_eq!(points, [[0., 0.], [1., 0.], [0., 1.], [1., 1.], [2., 2.]]);
        assert_eq!(indices, [1, 2, 3, 2, 4, 3]);
    }
}
