# Luau reference

<!-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`. -->

What each Luau sandbox offers beyond the standard library. The guides explain how to use it: [scripting](../scripting.md), [generators](../generators.md), [plugins](../plugins.md).

## Scripts, tools, ops and reports

A `script` shaping op, a plugin tool, a plugin op or a plugin report. It may change the map through `map` (a report's changes are thrown away). No files, network or processes; `require` reaches only a plugin's `lib` folder. A run stops after 20 seconds or 256 MB.

Definitions for editors: [`types/script.d.luau`](../../types/script.d.luau).

### `map`

| Name | Type | |
| --- | --- | --- |
| `map.get` | `(id: string) -> Entity?` | One entity, or nil. |
| `map.has` | `(id: string) -> boolean` | Whether an entity exists, without reading it. |
| `map.list` | `(kind: string?) -> {Entity}` | All entities, or those of one kind such as `"road"`. |
| `map.put` | `(entity: NewEntity) -> ()` | Add or replace. `id` and `kind` are required; `name`, `revision` and transform fields may be left out. |
| `map.delete` | `(id: string) -> boolean` | Remove an entity; whether it existed. |
| `map.shape` | `(op: ShapeOp) -> ()` | Run one shaping op or plugin op, such as `drop` or `road` (not `script` or a `plugin` tool run). |
| `map.find` | `(filter: Filter) -> {Entity}` | The entities matching every field given: `ids`, `kind`, `group`, `name` (part of ID or name) and plan `area`. |
| `map.patch` | `(id: string, set: {[string]: any}) -> Entity` | Change part of an entity and return it: objects merge, arrays and values replace, nil fields are kept. |
| `map.unset` | `(id: string, fields: {string}) -> Entity` | Clear optional fields, such as `group`, given as dotted paths; returns the entity. |
| `map.world` | `() -> World` | The world settings: clear color and atmosphere. |
| `map.set_world` | `(world: World) -> ()` | Replace the world settings; a changed sun path aims the Sun light when the edit lands. |
| `map.space` | `(spec: SpaceSpec?) -> Space` | A snapshot of the map's evaluated surfaces (brushes after cuts, meshes, terrain, generated geometry, linked models and colliders) to measure many times. |
| `map.measure` | `(a: string, b: string, clearance: number?, solid: boolean?) -> Measure` | Closest points of two entities and the gap between them; `solid` adds shared volume for closed solids. |
| `map.section` | `(axis: "x" \| "y" \| "z", at: number, ids: {string}?, offset: number?) -> Section` | Where an axis-aligned plane cuts the map's surfaces and colliders, as segments per entity: 4096 at a time from `offset`. |
| `map.route` | `(spec: Route) -> RouteCheck` | Whether a body can walk from one point to another over the map's collision geometry. |
| `map.spawns` | `(marker: string?, standing: number?, drop: number?) -> SpawnReport` | Floor and headroom at visible `spawn` markers, or one marker. |
| `map.assets` | `(query: string?) -> {Asset}` | The glTF models in the map's project folder, with their size relative to their origin. |
| `map.materials` | `(query: string?) -> {Material}` | The tiling materials the map can use, as `material` values with their tile size. |

### `plugin`

| Name | Type | |
| --- | --- | --- |
| `plugin.data` | `(name: string) -> {[string]: any}` | The merged object of the plugins' JSON data file `name` (such as `roads.json`), or empty. |
| `plugin.report` | `(id: string, args: {[string]: any}?) -> any` | What a plugin report (as `plugin_report` runs it) tells of the map as it stands. |
| `plugin.check` | `(kind: {type: string, [string]: any}) -> string?` | Why an entity kind does not fit its plugin's schema and validator, or nil when it fits. |

### `generated`

| Name | Type | |
| --- | --- | --- |
| `generated.data` | `(name: string) -> any` | A named result of the generators for the map as it stands, such as `lanes`. |
| `generated.warnings` | `() -> {string}` | What the generators warn about for the map as it stands. |
| `generated.meshes` | `(spec: { entity: string?, material: string?, far: boolean?, uvs: boolean? }?) -> { { entity: string, material: string?, detail: string, positions: {Vec3}, indices: {number}, uvs: {{number}}? } }` | The triangles the map draws as it stands, generated ones included: those of `entity` (an ID, or an owner's ID before `#`), whose material starts with `material`; `far` adds distant levels, `uvs` the texture coordinates. |
| `generated.coincident` | `() -> { { entity_a: string, material_a: string?, entity_b: string, material_b: string?, area_m2: number, triangles: number, at: Vec3, facing: Vec3 } }` | Faces the map draws that face the same way within 2 mm of one plane and overlap, so they z-fight (what `audit_map` reports as `coincident_faces`), the pairs of meshes with the most overlap first. |
| `generated.entities` | `(kind: string?) -> {Entity}` | The entities the generators make of the map as it stands (IDs `owner#...`), of one kind's `type` if given. |
| `generated.surfaces` | `(spec: { entity: string?, material: string? }?, uv: {number}?) -> { { entity: string, material: string?, layers: { { name: string, tile: number, texels: number } }, sample: { color: Vec3, normal: Vec3, roughness: number, metallic: number } } }` | The procedural surfaces of the meshes `generated.meshes` would give: each layer's material and texel bytes, and the surface sampled at `uv` meters (default `{0, 0}`). Meshes with plain materials are left out. |
| `generated.export_error` | `() -> string?` | Why the map as it stands would not export, or nil when it would. Nothing is exported; a saved map is checked in its own folder. |

### Globals

| Name | Type | |
| --- | --- | --- |
| `require` | `(name: string) -> any` | A module from the plugin's `lib` folder, loaded once. |
| `args` | `{[string]: any}` | The op's or tool's arguments, checked. |
| `run` | `string?` | In a plugin tool, the name of the run; otherwise nil. |
| `selection` | `{string}` | The IDs selected when the tool or script was run; empty when nothing was. |

### `Space`

| Name | Type | |
| --- | --- | --- |
| `Space:bounds` | `(self: Space) -> Bounds?` | The box around every surface in the snapshot, or nil if it is empty. |
| `Space:raycast` | `(self: Space, origin: Vec3, direction: Vec3, max: number?) -> Hit?` | The first surface along a ray, within `max` meters. |
| `Space:closest` | `(self: Space, point: Vec3, max: number?) -> Hit?` | The surface point nearest a point, within `max` meters. |
| `Space:ground` | `(self: Space, x: number, z: number) -> Hit?` | The highest surface over a plan point. |
| `Space:unavailable` | `(self: Space) -> {Unavailable}` | What could not be evaluated, such as a linked model of an unsaved map; queries do not see it. |

### `geo`

| Name | Type | |
| --- | --- | --- |
| `geo.transform` | `(p: Vec3, t: Transform) -> Vec3` | A point moved by a transform. |
| `geo.untransform` | `(p: Vec3, t: Transform) -> Vec3` | The local point a transform moves to `p`: world to local. |
| `geo.area` | `(ring: Ring) -> number` | The plan area of a ring, in square meters. |
| `geo.inside` | `(p: Vec2, ring: Ring) -> boolean` | Whether a plan point is inside a ring. |
| `geo.length` | `(a: Vec2, b: Vec2) -> number` | The plan distance between two points. |
| `geo.longest` | `(ring: Ring) -> number` | The one-based corner that starts the ring's longest side. |
| `geo.inset` | `(ring: Ring, by: number) -> Ring?` | The ring moved inwards by `by` meters, or nil if it loses its shape. |
| `geo.nearest` | `(points: {Vec3}, p: Vec2) -> (number, number, Vec3)` | The distance, segment plus fraction (from 0) and point of a path nearest a plan point. |
| `geo.near_ring` | `(ring: {Vec2}, points: {Vec2}) -> ({number}, {number}, {number})` | For each plan point, the side of a closed ring nearest it: the one-based corner the side starts at, how far along it (0 to 1) and the distance. One call for thousands of points. |
| `geo.faces` | `(edges: {FaceEdge}) -> {Face}` | The faces a planar graph encloses, largest first. |
| `geo.skeleton` | `(ring: Ring) -> {SkeletonFace}` | The straight skeleton of a simple ring: for each edge the face its wavefront sweeps, y being the distance from that edge. |
| `geo.flood_trace` | `(spec: TraceSpec) -> { reached: {boolean}, paths: {TracePath}, rings: {Ring} }` | The walk grid of `grid.flood` traced: a shortest way from a start to each target it reaches, and with `outline` the outlines of the reached area grown by `grow` and simplified within `simplify`. |
| `geo.streamlines` | `(spec: StreamSpec) -> { lines: {StreamLine}, crossings: {StreamCrossing} }` | Evenly spaced lines through a blended tensor field (grid, radial, along a line, a heightfield's contours, turned by noise), traced coarse level first: street layouts that bend, ring a centre and follow the land. Lines are simplified, short dead-end tails cut and lines crossing nothing dropped; every crossing is listed. |
| `geo.boolean` | `(a: {Ring}, b: {Ring}, op: "union" \| "difference" \| "intersection") -> {Ring}` | The union, difference (a less b) or intersection of two sets of rings: outer rings counter-clockwise, holes clockwise. |
| `geo.offset` | `(rings: {Ring}, by: number, join: ("round" \| "miter" \| "square")?) -> {Ring}` | Rings grown by `by` meters (shrunk when negative), corners round unless `join` says: outer rings counter-clockwise, holes clockwise. |
| `geo.fill` | `(ring: Ring, holes: {Ring}?) -> {{number}}` | Triangles filling a ring less its holes, as one-based indices into the ring's corners followed by each hole's. |

### `assets`

| Name | Type | |
| --- | --- | --- |
| `assets.mesh` | `(path: string) -> AssetMesh` | The triangles of a glTF binary (`.glb`) a plugin ships, by path (`@std/art/x.glb`), grouped by flat colour; coplanar faces are kept 4 mm apart and faces under the base dropped. |

### `curve`

| Name | Type | |
| --- | --- | --- |
| `curve.new` | `(points: {Vec2}, radius: number, spiral: number) -> Curve` | An alignment of straights, clothoids and arcs through plan points. |
| `curve.sample` | `(axis: Curve, s: number) -> Station` | The alignment at a distance along it. |
| `curve.span` | `(axis: Curve, from: number, to: number) -> {Station}` | The stations between two distances, with both ends. |
| `curve.grade` | `(axis: Curve, heights: {number}, ends: {number}) -> ()` | Give the alignment heights at its points, easing over `ends` meters at each end. |
| `curve.bank` | `(axis: Curve, degrees: number, reach: number, ends: {number}) -> ()` | Bank the alignment into its curves. |
| `curve.clone` | `(axis: Curve) -> Curve` | A copy to change on its own. |
| `curve.max_grade` | `(axis: Curve) -> number` | The steepest grade along the alignment, as rise over run. |

### `grid`

| Name | Type | |
| --- | --- | --- |
| `grid.flood` | `(spec: GridSpec) -> { reached: {boolean}, bounds: {number}? }` | Where a body can walk on a plan: which targets it reaches from the starts, and the area the reached cells cover. |

### `terrain`

| Name | Type | |
| --- | --- | --- |
| `terrain.ground` | `(x: number, z: number) -> number?` | The terrain height under a plan point, or nil. |
| `terrain.grid` | `(x: number, z: number, reach: number?) -> TerrainGrid?` | The cells of the terrain under a plan point (the one `terrain.ground` reads): the finest drawn within `reach` m of it (default 0), or nil. |
| `terrain.pieces` | `(ring: {Vec2}, holes: {{Vec2}}?) -> {{Vec2}}?` | Plan triangles filling a ring less its holes, cut along the triangles the terrain under its first corner over one is drawn as (at every level of detail), so a surface draped from them lies over one terrain triangle each; nil when no corner is over a terrain. |
| `terrain.mesh` | `(ring: {Vec2}, holes: {{Vec2}}?) -> { points: {Vec2}, indices: {number} }?` | `terrain.pieces` as an indexed mesh: each plan point once (points within a millimetre are one) and three one-based indices a triangle, ready for `Draw:mesh`. Much cheaper to walk than the pieces. |
| `terrain.height` | `(terrain: string, x: number, z: number) -> number?` | One terrain's height under a plan point, or nil off it. |
| `terrain.samples` | `(terrain: string, origin: Vec2, spacing: number, width: number, depth: number) -> {number}` | One terrain's drawn heights on a grid: `width` by `depth` samples from `origin`, `spacing` meters apart, row by row with X fastest (as the `terrain_heights` op takes them). Fails where the grid runs off the terrain. |
| `terrain.open` | `(terrain: string, rings: {{Vec2}}) -> ()` | Opens a terrain inside plan rings of [x, z] corners, at every level of detail (a pit cut in a road); its heights stay. |
| `terrain.route` | `(terrain: string, from: Vec2, to: Vec2, max_grade: number, water: number?, favored: {Vec2}?) -> {Vec3}` | A gentle way over a terrain; ground near `favored` points is cheaper. |
| `terrain.level` | `(terrain: string, spec: Level) -> ()` | Level a terrain under capsules, tunnelling under deep corridors. |
| `terrain.carve` | `(terrain: string, points: {Vec3}, width: number, depth: number) -> ()` | Cut a channel along points whose heights are the surface. |
| `terrain.under` | `(terrain: string, surfaces: {{Vec3} \| { outline: {Vec3}, holes: {{Vec3}}? }}, drop: number?) -> number` | Sink a terrain under surfaces (rings, or outlines with holes left alone) so none shows through; how many samples moved. |
| `terrain.grade` | `(terrain: string, surfaces: {{Vec3} \| { outline: {Vec3}, holes: {{Vec3}}? }}, margin: number?) -> number` | Grade a terrain onto sloping surfaces: samples inside one take its height, and those within `margin` meters (default 2) ease from its nearest edge back to their own, the strongest pull winning. Holes are left alone. How many samples moved. |
| `terrain.contour` | `(terrain: string, level: number, area: {Ring}?) -> {Ring}` | Where a terrain lies below `level`, as rings (within `area` if given): outer rings counter-clockwise, holes clockwise. |

### `json`

| Name | Type | |
| --- | --- | --- |
| `json.decode` | `(text: string) -> any` | The value JSON `text` holds; an error if it is not JSON. |
| `json.encode` | `(value: any) -> string` | `value` as compact JSON text. |

### Types

| Type | Luau | |
| --- | --- | --- |
| `Vec2` | `{number}` | A plan point `[x, z]` in meters. |
| `Vec3` | `{number}` | A point `[x, y, z]` in meters, Y up. |
| `Ring` | `{Vec2}` | A closed outline of plan points. |
| `FaceEdge` | `{ id: string, a: string, b: string, points: {Vec3}, inset: number? }` | An edge of a planar graph between nodes `a` and `b`, pulled in by `inset` on each side. |
| `Face` | `{ corners: Ring, area_m2: number, y: number, ids: {string} }` | A face of a planar graph: its corners, area, height and the edges around it. |
| `SkeletonFace` | `{ edge: number, points: {Vec3} }` | A face of a straight skeleton: the one-based ring edge it rises from and its corners, the edge's two first; y is the distance from the edge's line. |
| `TraceSpec` | `{ width: number, depth: number, cell: number, edge: number, clear: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, outline: boolean?, grow: number?, simplify: number? }` | A walk grid as in `GridSpec` (boxes `[x0, x1, z0, z1]`), for `geo.flood_trace`. |
| `TracePath` | `{ target: number, points: {Vec2} }` | The way to target number `target`, from a start's cell to its cell. |
| `StreamSpec` | `{ bounds: Ring, avoid: {Ring}?, elements: {StreamElement}?, heights: StreamHeights?, noise: { amount: number, scale: number, seed: number? }?, levels: {{ spacing: number }}?, seeds: {Vec2}?, step: number?, lookahead: number?, min_length: number?, max_length: number?, stub: number?, min_gap: number?, join: number?, connect: number?, min_crossings: number?, simplify: number? }` | What `geo.streamlines` lays out. `levels` default to one of 60 m; `noise.amount` is the most it turns the field, in degrees, over `scale` meters. `min_gap` is the shortest stretch between two crossings: at a pair nearer, the finer line goes; dead-end tails shorter than `stub` (no less than `min_gap`) are cut; an end within `join` of another line is moved onto it; lines crossing fewer than `min_crossings` others are dropped; a dead end inside the area reaches up to `connect` meters on (or bends, within 0.6 of that) to meet a line. Defaults: step 1, lookahead 40, min_length 30, max_length 3000, min_gap 30, stub min_gap, join 6, min_crossings 1, connect 1.5 times the finest spacing, simplify 1. |
| `StreamElement` | `{ kind: "grid" \| "radial" \| "along", at: Vec2?, angle: number?, line: {Vec2}?, decay: number?, weight: number? }` | A basis field: `grid` (`angle` degrees, everywhere or round `at`), `radial` (round `at`) or `along` (`line`). Its weight (default 1) falls off as exp(-(d / decay)^2) with distance from `at` or `line`; without `decay` it holds everywhere. |
| `StreamHeights` | `{ origin: Vec2, spacing: number, width: number, depth: number, values: {number}, weight: number? }` | A heightfield as `terrain.samples` gives it; its field's strength is the slope times `weight` (default 10, so a 10% slope counts as much as one element). |
| `StreamLine` | `{ points: {Vec2}, level: number, major: boolean }` | One traced line: its level (1 coarsest) and family. |
| `StreamCrossing` | `{ a: number, b: number, at: Vec2, along_a: number, along_b: number }` | Where lines `a` and `b` (indices into `lines`) cross, and how far along each. |
| `AssetMesh` | `{ min: {number}, max: {number}, parts: {AssetPart} }` | A model in its own frame (meters, Y up): its extent `min` to `max` ({x, y, z}) and its triangles by colour. |
| `AssetPart` | `{ color: string, points: {number} }` | Triangles of one colour (`#rrggbb`, sRGB): `points` is a flat x, y, z list, nine numbers a triangle, counter-clockwise seen from outside. |
| `Station` | `{ s: number, p: Vec2, y: number, d: Vec2, tilt: number, lift: number }` | A point of an alignment: distance along it, plan point, height, direction, bank and lift. |
| `Curve` | `{ stations: {Station}, length: number, min_radius: number, pi: {number} }` | An alignment from `curve.new`; pass it back to the other `curve` functions. |
| `GridSpec` | `{ width: number, depth: number, cell: number, edge: number, clear: number, margin: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, bounds: boolean? }` | A plan of `width` by `depth` meters in cells; walls as `segments`, blocks as `boxes` `[x0, z0, x1, z1]`. |
| `Capsule` | `{ a: Vec3, b: Vec3, half: number }` | A piece of levelled ground: end points and half width. |
| `Level` | `{ margin: number, pieces: {Capsule}, corridors: {{Capsule}}?, clear: number?, tunnel: number?, bore: number? }` | How to level: ease back over `margin` m; corridors tunnel where deeper than `tunnel` m, with `bore` m of headroom. |
| `TerrainGrid` | `{ origin: Vec2, cell: Vec2 }` | A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner. |
| `Filter` | `{ ids: {string}?, kind: string?, group: string?, name: string?, area: { min: Vec2, max: Vec2 }? }` | Which entities to list; every field given must match. |
| `SpaceSpec` | `{ ids: {string}?, without: {string}?, scope: ("visual" \| "collision" \| "all")? }` | What a snapshot holds: only `ids`, or everything but `without`; visual surfaces (the default), colliders or both. |
| `Bounds` | `{ min: Vec3, max: Vec3 }` | An axis-aligned box in world meters. |
| `Hit` | `{ entity_id: string, position: Vec3, distance_m: number, normal: Vec3, source: string }` | A surface point: whose it is, where, how far from the query and which way it faces. |
| `Unavailable` | `{ entity_id: string, reason: string, detail: string? }` | An entity a query could not evaluate, and why. |
| `Measure` | `{ measurement: { distance_m: number, point_a: Vec3, point_b: Vec3, meets_clearance: boolean? }?, solid: any?, unavailable: {Unavailable} }` | The gap between two entities, with the closest point on each. |
| `Section` | `{ sections: {{ entity_id: string, source: string, segments: {{{number}}} }}, unavailable: {Unavailable}, total_segments: number, next_offset: number? }` | Segments in the plane's own two coordinates (`z, y` across X, `x, z` across Y, `x, y` across Z). |
| `Route` | `{ from: Vec3, to: Vec3, via: {Vec3}?, radius: number?, height: number?, step: number?, max_slope: number?, cell: number? }` | A walk to check and the body making it: radius 0.3, height 1.8, step 0.3 m and 45 degrees unless given. |
| `RouteCheck` | `{ reachable: boolean?, computed_reachable: boolean, message: string, cell_m: number, unavailable: {Unavailable} }` | Whether the walk is possible; `reachable` is nil when something could not be evaluated. |
| `SpawnReport` | `{ checks: {{ marker_id: string, passed: boolean?, supported: boolean, below: Hit?, obstruction: Hit?, inside_colliders: {string} }}, unsupported_colliders: {string} }` | Each spawn marker's floor, headroom and enclosing colliders. |
| `Asset` | `{ asset: string, size: Vec3?, min: Vec3?, max: Vec3?, triangles: number, error: string? }` | A model as a linked_prop `asset` path; a prop resting on height h goes at y = h - min[2]. |
| `Material` | `{ material: string, tile_m: number, description: string, tags: {string} }` | A tiling material and the meters one repeat covers. |
| `Entity` | from the JSON schema |  See `describe_op`. |
| `NewEntity` | from the JSON schema | An entity to write: `name`, `revision` and transform fields may be left out. See `describe_op`. |
| `ShapeOp` | from the JSON schema |  See `describe_op`. |
| `Transform` | from the JSON schema |  See `describe_op`. |
| `World` | from the JSON schema | Map-wide settings. Colors are sRGB in 0..=1. See `describe_op`. |

## Generators

A plugin generator's entry returns `function(ctx)`, run when the map lowers its plugin kinds. It reads the map through `ctx` and adds what it makes through `ctx.out` and `draw`; it cannot change the map. Globals are read-only; `require` reaches only the plugin's `lib`.

Definitions for editors: [`types/generator.d.luau`](../../types/generator.d.luau).

### `plugin`

| Name | Type | |
| --- | --- | --- |
| `plugin.data` | `(name: string) -> {[string]: any}` | The merged object of the plugins' JSON data file `name` (such as `keep_clear.json`), or empty. A generator's cached results are kept only while the data files stay the same. |

### `draw`

| Name | Type | |
| --- | --- | --- |
| `draw.new` | `() -> Draw` | A mesh to draw into; `d:emit` turns it into entities. |

### `Draw`

| Name | Type | |
| --- | --- | --- |
| `Draw:triangle` | `(self: Draw, material: string, p: {Vec3}, toward: Vec3) -> ()` | A triangle facing `toward`. |
| `Draw:quad` | `(self: Draw, material: string, p: {Vec3}, toward: Vec3) -> ()` | A quad of four corners facing `toward`. |
| `Draw:textured` | `(self: Draw, material: string, p: {Vec3}, uvs: {Vec2}, toward: Vec3) -> ()` | A quad with its own texture coordinates. |
| `Draw:mesh` | `(self: Draw, material: string, points: {Vec3}, uvs: {Vec2}, indices: {number}, toward: Vec3) -> ()` | Triangles in one call: a texture coordinate for each point, three one-based indices a triangle, each facing `toward`. For surfaces of thousands of triangles, where a call each is slow. |
| `Draw:floor` | `(self: Draw, material: string, ring: Ring, y: number) -> ()` | A flat floor filling a ring at height `y`. |
| `Draw:wall` | `(self: Draw, material: string, a: Vec2, b: Vec2, bottom: number, top: number, toward: Vec2) -> ()` | A wall from `a` to `b` between two heights, facing `toward`. |
| `Draw:weather` | `(self: Draw, seed: string, amount: number, grain: number, clean: {string}?) -> ()` | Weather what is drawn so far, except the `clean` materials. |
| `Draw:piece` | `(self: Draw, name: string, detail: ("all" \| "near" \| "far")?) -> ()` | Turn what is drawn into the mesh patches of the piece `name` (see `Out.piece`), at a level of detail. |
| `Draw:emit` | `(self: Draw, owner: string, name: string?, group: string?, detail: ("all" \| "near" \| "far")?) -> ()` | Turn what is drawn into mesh patches `owner#n`, at a level of detail. |

### `geo`

| Name | Type | |
| --- | --- | --- |
| `geo.triangulate` | `(ring: Ring) -> {{number}}` | Triangles filling a ring, as one-based corner indices. |
| `geo.seed` | `(name: string) -> number` | A repeatable seed from a name. |
| `geo.transform` | `(p: Vec3, t: Transform) -> Vec3` | A point moved by a transform. |
| `geo.untransform` | `(p: Vec3, t: Transform) -> Vec3` | The local point a transform moves to `p`: world to local. |
| `geo.area` | `(ring: Ring) -> number` | The plan area of a ring, in square meters. |
| `geo.inside` | `(p: Vec2, ring: Ring) -> boolean` | Whether a plan point is inside a ring. |
| `geo.length` | `(a: Vec2, b: Vec2) -> number` | The plan distance between two points. |
| `geo.longest` | `(ring: Ring) -> number` | The one-based corner that starts the ring's longest side. |
| `geo.inset` | `(ring: Ring, by: number) -> Ring?` | The ring moved inwards by `by` meters, or nil if it loses its shape. |
| `geo.nearest` | `(points: {Vec3}, p: Vec2) -> (number, number, Vec3)` | The distance, segment plus fraction (from 0) and point of a path nearest a plan point. |
| `geo.near_ring` | `(ring: {Vec2}, points: {Vec2}) -> ({number}, {number}, {number})` | For each plan point, the side of a closed ring nearest it: the one-based corner the side starts at, how far along it (0 to 1) and the distance. One call for thousands of points. |
| `geo.faces` | `(edges: {FaceEdge}) -> {Face}` | The faces a planar graph encloses, largest first. |
| `geo.skeleton` | `(ring: Ring) -> {SkeletonFace}` | The straight skeleton of a simple ring: for each edge the face its wavefront sweeps, y being the distance from that edge. |
| `geo.flood_trace` | `(spec: TraceSpec) -> { reached: {boolean}, paths: {TracePath}, rings: {Ring} }` | The walk grid of `grid.flood` traced: a shortest way from a start to each target it reaches, and with `outline` the outlines of the reached area grown by `grow` and simplified within `simplify`. |
| `geo.streamlines` | `(spec: StreamSpec) -> { lines: {StreamLine}, crossings: {StreamCrossing} }` | Evenly spaced lines through a blended tensor field (grid, radial, along a line, a heightfield's contours, turned by noise), traced coarse level first: street layouts that bend, ring a centre and follow the land. Lines are simplified, short dead-end tails cut and lines crossing nothing dropped; every crossing is listed. |
| `geo.boolean` | `(a: {Ring}, b: {Ring}, op: "union" \| "difference" \| "intersection") -> {Ring}` | The union, difference (a less b) or intersection of two sets of rings: outer rings counter-clockwise, holes clockwise. |
| `geo.offset` | `(rings: {Ring}, by: number, join: ("round" \| "miter" \| "square")?) -> {Ring}` | Rings grown by `by` meters (shrunk when negative), corners round unless `join` says: outer rings counter-clockwise, holes clockwise. |
| `geo.fill` | `(ring: Ring, holes: {Ring}?) -> {{number}}` | Triangles filling a ring less its holes, as one-based indices into the ring's corners followed by each hole's. |

### `paint`

| Name | Type | |
| --- | --- | --- |
| `paint.material` | `(sheet: {[string]: any}) -> string` | The name of a generated shader material for a paint sheet. |

### Globals

| Name | Type | |
| --- | --- | --- |
| `noise` | `(p: Vec2, size: Vec2, seed: number) -> number` | Smooth repeatable noise at a plan point, with features `size` meters apart. |
| `require` | `(name: string) -> any` | A module from the plugin's `lib` folder, loaded once. |

### `terrain`

| Name | Type | |
| --- | --- | --- |
| `terrain.ground` | `(x: number, z: number) -> number?` | The terrain height under a plan point, or nil. |
| `terrain.grid` | `(x: number, z: number, reach: number?) -> TerrainGrid?` | The cells of the terrain under a plan point (the one `terrain.ground` reads): the finest drawn within `reach` m of it (default 0), or nil. |
| `terrain.pieces` | `(ring: {Vec2}, holes: {{Vec2}}?) -> {{Vec2}}?` | Plan triangles filling a ring less its holes, cut along the triangles the terrain under its first corner over one is drawn as (at every level of detail), so a surface draped from them lies over one terrain triangle each; nil when no corner is over a terrain. |
| `terrain.mesh` | `(ring: {Vec2}, holes: {{Vec2}}?) -> { points: {Vec2}, indices: {number} }?` | `terrain.pieces` as an indexed mesh: each plan point once (points within a millimetre are one) and three one-based indices a triangle, ready for `Draw:mesh`. Much cheaper to walk than the pieces. |

### `Ctx`

| Name | Type | |
| --- | --- | --- |
| `Ctx.entities` | `(kind: string?) -> {Entity}` | Entities of a kind (or all). For the generator's own kinds, one entity at a time when it builds per entity. |
| `Ctx.near` | `(kind: string, area: {number}) -> {Entity}` | Every entity of a kind, the generator's own kinds too, whose points come within the plan area `{min x, min z, max x, max z}`: the neighbours of what it builds. The result can hold an entity more than meets the area, never one less. A cached build is redone when one of them changes. |
| `Ctx.get` | `(id: string) -> Entity?` | One entity, or nil. |
| `Ctx.shard` | `() -> (number, number)` | Which part of its work a generator declared with `shards` does: `index, count`, index from 1. Every part runs the whole script side by side; each builds its share and the outputs are joined in shard order. `1, 1` for any other generator. |
| `Ctx.seed` | `(name: string) -> number` | A repeatable seed from a name. |
| `Ctx.out` | `Out` | Where the generator puts what it makes. |

### `Out`

| Name | Type | |
| --- | --- | --- |
| `Out.entity` | `(entity: NewEntity) -> ()` | Add an entity; `name`, `revision` and transform fields may be left out. |
| `Out.place` | `(placement: Placement) -> ()` | Place a prefab group of the map (`prefab`) or a piece (`piece`). |
| `Out.piece` | `(name: string, entities: {NewEntity}) -> ()` | Build a piece once: entities in its own frame, origin where it is placed. Place it with `out.place { piece = name }` as often as needed; export stores it once and draws each placement as a copy. Entities are added by ID: one the piece already has is ignored, so a piece built again is unchanged, and one built differently needs another name. |
| `Out.warn` | `(text: string) -> ()` | A warning shown with the map. |
| `Out.stand_in` | `(kind: string) -> ()` | Say that entities of `kind` are drawn as plain stand-ins. |
| `Out.data` | `(name: string, value: any) -> ()` | A named result for exports, reports and `generated.data`, such as `lanes`. |

### `json`

| Name | Type | |
| --- | --- | --- |
| `json.decode` | `(text: string) -> any` | The value JSON `text` holds; an error if it is not JSON. |
| `json.encode` | `(value: any) -> string` | `value` as compact JSON text. |

### `assets`

| Name | Type | |
| --- | --- | --- |
| `assets.mesh` | `(path: string) -> AssetMesh` | The triangles of a glTF binary (`.glb`) a plugin ships, by path (`@std/art/x.glb`), grouped by flat colour; coplanar faces are kept 4 mm apart and faces under the base dropped. |

### `curve`

| Name | Type | |
| --- | --- | --- |
| `curve.new` | `(points: {Vec2}, radius: number, spiral: number) -> Curve` | An alignment of straights, clothoids and arcs through plan points. |
| `curve.sample` | `(axis: Curve, s: number) -> Station` | The alignment at a distance along it. |
| `curve.span` | `(axis: Curve, from: number, to: number) -> {Station}` | The stations between two distances, with both ends. |
| `curve.grade` | `(axis: Curve, heights: {number}, ends: {number}) -> ()` | Give the alignment heights at its points, easing over `ends` meters at each end. |
| `curve.bank` | `(axis: Curve, degrees: number, reach: number, ends: {number}) -> ()` | Bank the alignment into its curves. |
| `curve.clone` | `(axis: Curve) -> Curve` | A copy to change on its own. |
| `curve.max_grade` | `(axis: Curve) -> number` | The steepest grade along the alignment, as rise over run. |

### `grid`

| Name | Type | |
| --- | --- | --- |
| `grid.flood` | `(spec: GridSpec) -> { reached: {boolean}, bounds: {number}? }` | Where a body can walk on a plan: which targets it reaches from the starts, and the area the reached cells cover. |

### `stone`

| Name | Type | |
| --- | --- | --- |
| `stone.course` | `(d: Draw, material: string, rails: {Rail}, weather: number, seed: number) -> ()` | A course of chipped stones along rails, drawn into `d`. |

### Types

| Type | Luau | |
| --- | --- | --- |
| `Vec2` | `{number}` | A plan point `[x, z]` in meters. |
| `Vec3` | `{number}` | A point `[x, y, z]` in meters, Y up. |
| `Ring` | `{Vec2}` | A closed outline of plan points. |
| `FaceEdge` | `{ id: string, a: string, b: string, points: {Vec3}, inset: number? }` | An edge of a planar graph between nodes `a` and `b`, pulled in by `inset` on each side. |
| `Face` | `{ corners: Ring, area_m2: number, y: number, ids: {string} }` | A face of a planar graph: its corners, area, height and the edges around it. |
| `SkeletonFace` | `{ edge: number, points: {Vec3} }` | A face of a straight skeleton: the one-based ring edge it rises from and its corners, the edge's two first; y is the distance from the edge's line. |
| `TraceSpec` | `{ width: number, depth: number, cell: number, edge: number, clear: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, outline: boolean?, grow: number?, simplify: number? }` | A walk grid as in `GridSpec` (boxes `[x0, x1, z0, z1]`), for `geo.flood_trace`. |
| `TracePath` | `{ target: number, points: {Vec2} }` | The way to target number `target`, from a start's cell to its cell. |
| `StreamSpec` | `{ bounds: Ring, avoid: {Ring}?, elements: {StreamElement}?, heights: StreamHeights?, noise: { amount: number, scale: number, seed: number? }?, levels: {{ spacing: number }}?, seeds: {Vec2}?, step: number?, lookahead: number?, min_length: number?, max_length: number?, stub: number?, min_gap: number?, join: number?, connect: number?, min_crossings: number?, simplify: number? }` | What `geo.streamlines` lays out. `levels` default to one of 60 m; `noise.amount` is the most it turns the field, in degrees, over `scale` meters. `min_gap` is the shortest stretch between two crossings: at a pair nearer, the finer line goes; dead-end tails shorter than `stub` (no less than `min_gap`) are cut; an end within `join` of another line is moved onto it; lines crossing fewer than `min_crossings` others are dropped; a dead end inside the area reaches up to `connect` meters on (or bends, within 0.6 of that) to meet a line. Defaults: step 1, lookahead 40, min_length 30, max_length 3000, min_gap 30, stub min_gap, join 6, min_crossings 1, connect 1.5 times the finest spacing, simplify 1. |
| `StreamElement` | `{ kind: "grid" \| "radial" \| "along", at: Vec2?, angle: number?, line: {Vec2}?, decay: number?, weight: number? }` | A basis field: `grid` (`angle` degrees, everywhere or round `at`), `radial` (round `at`) or `along` (`line`). Its weight (default 1) falls off as exp(-(d / decay)^2) with distance from `at` or `line`; without `decay` it holds everywhere. |
| `StreamHeights` | `{ origin: Vec2, spacing: number, width: number, depth: number, values: {number}, weight: number? }` | A heightfield as `terrain.samples` gives it; its field's strength is the slope times `weight` (default 10, so a 10% slope counts as much as one element). |
| `StreamLine` | `{ points: {Vec2}, level: number, major: boolean }` | One traced line: its level (1 coarsest) and family. |
| `StreamCrossing` | `{ a: number, b: number, at: Vec2, along_a: number, along_b: number }` | Where lines `a` and `b` (indices into `lines`) cross, and how far along each. |
| `AssetMesh` | `{ min: {number}, max: {number}, parts: {AssetPart} }` | A model in its own frame (meters, Y up): its extent `min` to `max` ({x, y, z}) and its triangles by colour. |
| `AssetPart` | `{ color: string, points: {number} }` | Triangles of one colour (`#rrggbb`, sRGB): `points` is a flat x, y, z list, nine numbers a triangle, counter-clockwise seen from outside. |
| `Station` | `{ s: number, p: Vec2, y: number, d: Vec2, tilt: number, lift: number }` | A point of an alignment: distance along it, plan point, height, direction, bank and lift. |
| `Curve` | `{ stations: {Station}, length: number, min_radius: number, pi: {number} }` | An alignment from `curve.new`; pass it back to the other `curve` functions. |
| `GridSpec` | `{ width: number, depth: number, cell: number, edge: number, clear: number, margin: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, bounds: boolean? }` | A plan of `width` by `depth` meters in cells; walls as `segments`, blocks as `boxes` `[x0, z0, x1, z1]`. |
| `Rail` | `{ s: number, foot: Vec3, top: Vec3, back: Vec3 }` | A cross-section of a stone course at distance `s`. |
| `Placement` | `{ id: string, prefab: string?, piece: string?, pivot: Vec3?, transform: Transform?, hidden: boolean?, group: string? }` | A prefab group or a piece placed in the map; give one of `prefab` and `piece` (a piece has no pivot: its origin is placed). |
| `TerrainGrid` | `{ origin: Vec2, cell: Vec2 }` | A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner. |
| `Entity` | from the JSON schema |  See `describe_op`. |
| `NewEntity` | from the JSON schema | An entity to write: `name`, `revision` and transform fields may be left out. See `describe_op`. |
| `Transform` | from the JSON schema |  See `describe_op`. |

