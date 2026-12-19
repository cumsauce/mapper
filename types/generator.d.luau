-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`.
-- Generators: A plugin generator's entry returns `function(ctx)`, run when the map lowers its plugin kinds. It reads the map through `ctx` and adds what it makes through `ctx.out` and `draw`; it cannot change the map. Globals are read-only; `require` reaches only the plugin's `lib`.

--- A plan point `[x, z]` in meters.
export type Vec2 = {number}
--- A point `[x, y, z]` in meters, Y up.
export type Vec3 = {number}
--- A closed outline of plan points.
export type Ring = {Vec2}
--- An edge of a planar graph between nodes `a` and `b`, pulled in by `inset` on each side.
export type FaceEdge = { id: string, a: string, b: string, points: {Vec3}, inset: number? }
--- A face of a planar graph: its corners, area, height and the edges around it.
export type Face = { corners: Ring, area_m2: number, y: number, ids: {string} }
--- A face of a straight skeleton: the one-based ring edge it rises from and its corners, the edge's two first; y is the distance from the edge's line.
export type SkeletonFace = { edge: number, points: {Vec3} }
--- A walk grid as in `GridSpec` (boxes `[x0, x1, z0, z1]`), for `geo.flood_trace`.
export type TraceSpec = { width: number, depth: number, cell: number, edge: number, clear: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, outline: boolean?, grow: number?, simplify: number? }
--- The way to target number `target`, from a start's cell to its cell.
export type TracePath = { target: number, points: {Vec2} }
--- What `geo.streamlines` lays out. `levels` default to one of 60 m; `noise.amount` is the most it turns the field, in degrees, over `scale` meters. `min_gap` is the shortest stretch between two crossings: at a pair nearer, the finer line goes; dead-end tails shorter than `stub` (no less than `min_gap`) are cut; an end within `join` of another line is moved onto it; lines crossing fewer than `min_crossings` others are dropped; a dead end inside the area reaches up to `connect` meters on (or bends, within 0.6 of that) to meet a line. Defaults: step 1, lookahead 40, min_length 30, max_length 3000, min_gap 30, stub min_gap, join 6, min_crossings 1, connect 1.5 times the finest spacing, simplify 1.
export type StreamSpec = { bounds: Ring, avoid: {Ring}?, elements: {StreamElement}?, heights: StreamHeights?, noise: { amount: number, scale: number, seed: number? }?, levels: {{ spacing: number }}?, seeds: {Vec2}?, step: number?, lookahead: number?, min_length: number?, max_length: number?, stub: number?, min_gap: number?, join: number?, connect: number?, min_crossings: number?, simplify: number? }
--- A basis field: `grid` (`angle` degrees, everywhere or round `at`), `radial` (round `at`) or `along` (`line`). Its weight (default 1) falls off as exp(-(d / decay)^2) with distance from `at` or `line`; without `decay` it holds everywhere.
export type StreamElement = { kind: "grid" | "radial" | "along", at: Vec2?, angle: number?, line: {Vec2}?, decay: number?, weight: number? }
--- A heightfield as `terrain.samples` gives it; its field's strength is the slope times `weight` (default 10, so a 10% slope counts as much as one element).
export type StreamHeights = { origin: Vec2, spacing: number, width: number, depth: number, values: {number}, weight: number? }
--- One traced line: its level (1 coarsest) and family.
export type StreamLine = { points: {Vec2}, level: number, major: boolean }
--- Where lines `a` and `b` (indices into `lines`) cross, and how far along each.
export type StreamCrossing = { a: number, b: number, at: Vec2, along_a: number, along_b: number }
--- A model in its own frame (meters, Y up): its extent `min` to `max` ({x, y, z}) and its triangles by colour.
export type AssetMesh = { min: {number}, max: {number}, parts: {AssetPart} }
--- Triangles of one colour (`#rrggbb`, sRGB): `points` is a flat x, y, z list, nine numbers a triangle, counter-clockwise seen from outside.
export type AssetPart = { color: string, points: {number} }
--- A point of an alignment: distance along it, plan point, height, direction, bank and lift.
export type Station = { s: number, p: Vec2, y: number, d: Vec2, tilt: number, lift: number }
--- An alignment from `curve.new`; pass it back to the other `curve` functions.
export type Curve = { stations: {Station}, length: number, min_radius: number, pi: {number} }
--- A plan of `width` by `depth` meters in cells; walls as `segments`, blocks as `boxes` `[x0, z0, x1, z1]`.
export type GridSpec = { width: number, depth: number, cell: number, edge: number, clear: number, margin: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, bounds: boolean? }
--- A cross-section of a stone course at distance `s`.
export type Rail = { s: number, foot: Vec3, top: Vec3, back: Vec3 }
--- A prefab group or a piece placed in the map; give one of `prefab` and `piece` (a piece has no pivot: its origin is placed).
export type Placement = { id: string, prefab: string?, piece: string?, pivot: Vec3?, transform: Transform?, hidden: boolean?, group: string? }
--- A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner.
export type TerrainGrid = { origin: Vec2, cell: Vec2 }
--- How a game's physics treats a placed model.
export type Body = "static" | "dynamic"
export type BrushOperation = "add" | "subtract"
export type BrushShape = {
	type: "box",
} | {
	type: "wedge",
} | {
	sides: number,
	type: "cylinder",
} | {
	sides: number,
	type: "cone",
} | {
	segments: number,
	type: "sphere",
} | {
	steps: number,
	type: "stairs",
} | {
	segments: number,
	--- Ring thickness as a percentage of the half width and height.
	thickness: number,
	type: "arch",
}
export type ColliderShape = {
	size: {number},
	type: "box",
} | {
	radius: number,
	type: "sphere",
} | {
	height: number,
	radius: number,
	type: "capsule",
} | {
	type: "mesh",
}
--- The solid a brush fills its `size` with. Cylinders and cones stand along
--- local Y. A wedge and stairs are low at the front (+Z) and full height at
--- the back (-Z).
--- Which level of detail a mesh patch belongs to. Export draws `near`
--- patches close up and `far` ones from the distance the generating kind's
--- `far.from_m` gives, and simplifies the rest for its far level; `far`
--- patches never collide, and only export draws them.
export type Detail = "all" | "near" | "far"
export type Entity = {
	components: {[string]: any}?,
	group: string?,
	hidden: boolean?,
	id: string,
	kind: EntityKind,
	name: string,
	revision: number,
	transform: Transform,
}
export type EntityKind = {
	args: any,
	--- Each object made, with a fingerprint that shows later hand edits.
	made: {[string]: string},
	plugin: string,
	seed: number,
	tool: string,
	type: "plugin_run",
} | {
	--- Faces that differ from the brush's own material and mapping.
	faces: {
		back: FaceStyle?,
		bottom: FaceStyle?,
		front: FaceStyle?,
		left: FaceStyle?,
		right: FaceStyle?,
		top: FaceStyle?,
	}?,
	--- How the material is laid over every face.
	mapping: Mapping?,
	material: string?,
	operation: BrushOperation,
	--- The solid fitted into `size`.
	shape: BrushShape?,
	size: {number},
	--- Additive brush IDs that a subtract brush cuts. Empty cuts all of them.
	targets: {string}?,
	type: "brush",
} | {
	--- The level of detail it is drawn at, when the kind that generated
	--- it declares a far level.
	detail: Detail?,
	indices: {number},
	material: string?,
	type: "mesh_patch",
	uvs: {{number}}?,
	--- The UVs count meters, so a Modeler material keeps its own tile
	--- size. Otherwise they count texture repeats.
	uvs_in_meters: boolean?,
	vertices: {{number}},
} | {
	depth: number,
	heights: {number},
	--- Cells left open, counted row by row, where tunnels come through.
	holes: {number}?,
	--- Materials painted over `material`, bottom first.
	layers: {TerrainLayer}?,
	material: string?,
	spacing: number,
	--- Finer tiles over the base grid where edits asked for more detail
	--- (see [`heightfield`]).
	tiles: TerrainTiles?,
	type: "terrain",
	width: number,
} | {
	asset: string,
	--- Whether a game holds it in place or simulates it.
	body: Body?,
	source: string?,
	type: "linked_prop",
} | {
	color: {number},
	intensity: number,
	light_type: LightType?,
	range: number,
	type: "light",
} | {
	shape: ColliderShape,
	type: "collider",
} | {
	category: string,
	type: "marker",
} | {
	--- The group's origin; its bottom center when absent.
	pivot: {number}?,
	prefab: string,
	type: "instance",
} | {
	type: string,
}
export type FaceStyle = {
	mapping: Mapping?,
	--- "#RRGGBB", a project-relative image, or "mat:name" for a Modeler material.
	material: string?,
}
--- Which Bevy light a `light` entity becomes. Spot, directional and rect
--- lights shine along the entity's local -Z axis. `intensity` is lumens,
--- except for directional lights (lux). Directional lights ignore `range`.
export type LightType = "point" | "spot" | "directional" | "rect"
--- Texture placement on a brush face.
export type Mapping = {
	--- Shift along the face, in meters.
	offset: {number}?,
	--- Turn on the face, in degrees.
	rotation: number?,
	--- Meters one repeat of the texture covers. Absent uses the material's own
	--- tile size, or 1 m for image files.
	tile: number?,
}
--- An entity to write: `name`, `revision` and transform fields may be left out.
export type NewEntity = {
	components: {[string]: any}?,
	group: string?,
	hidden: boolean?,
	id: string,
	kind: EntityKind,
	name: string?,
	revision: number?,
	transform: NewTransform?,
}
--- Transform fields; those left out keep their value.
export type NewTransform = {
	rotation: {number}?,
	scale: {number}?,
	translation: {number}?,
}
export type TerrainLayer = {
	--- "#RRGGBB" or "mat:name".
	material: string,
	--- Coverage at each height sample, 0 to 255.
	weights: {number},
}
--- Finer tiles over the base grid, written by terrain edits: `level:x:z` to compressed samples. Leave them as they are; edit heights with terrain ops.
export type TerrainTiles = {[string]: string}
export type Transform = {
	rotation: {number},
	scale: {number},
	translation: {number},
}

declare plugin: {
	--- The merged object of the plugins' JSON data file `name` (such as `keep_clear.json`), or empty. A generator's cached results are kept only while the data files stay the same.
	data: (name: string) -> {[string]: any},
}
declare draw: {
	--- A mesh to draw into; `d:emit` turns it into entities.
	new: () -> Draw,
}
export type Draw = {
	--- A triangle facing `toward`.
	triangle: (self: Draw, material: string, p: {Vec3}, toward: Vec3) -> (),
	--- A quad of four corners facing `toward`.
	quad: (self: Draw, material: string, p: {Vec3}, toward: Vec3) -> (),
	--- A quad with its own texture coordinates.
	textured: (self: Draw, material: string, p: {Vec3}, uvs: {Vec2}, toward: Vec3) -> (),
	--- Triangles in one call: a texture coordinate for each point, three one-based indices a triangle, each facing `toward`. For surfaces of thousands of triangles, where a call each is slow.
	mesh: (self: Draw, material: string, points: {Vec3}, uvs: {Vec2}, indices: {number}, toward: Vec3) -> (),
	--- A flat floor filling a ring at height `y`.
	floor: (self: Draw, material: string, ring: Ring, y: number) -> (),
	--- A wall from `a` to `b` between two heights, facing `toward`.
	wall: (self: Draw, material: string, a: Vec2, b: Vec2, bottom: number, top: number, toward: Vec2) -> (),
	--- Weather what is drawn so far, except the `clean` materials.
	weather: (self: Draw, seed: string, amount: number, grain: number, clean: {string}?) -> (),
	--- Turn what is drawn into the mesh patches of the piece `name` (see `Out.piece`), at a level of detail.
	piece: (self: Draw, name: string, detail: ("all" | "near" | "far")?) -> (),
	--- Turn what is drawn into mesh patches `owner#n`, at a level of detail.
	emit: (self: Draw, owner: string, name: string?, group: string?, detail: ("all" | "near" | "far")?) -> (),
}
declare geo: {
	--- Triangles filling a ring, as one-based corner indices.
	triangulate: (ring: Ring) -> {{number}},
	--- A repeatable seed from a name.
	seed: (name: string) -> number,
	--- A point moved by a transform.
	transform: (p: Vec3, t: Transform) -> Vec3,
	--- The local point a transform moves to `p`: world to local.
	untransform: (p: Vec3, t: Transform) -> Vec3,
	--- The plan area of a ring, in square meters.
	area: (ring: Ring) -> number,
	--- Whether a plan point is inside a ring.
	inside: (p: Vec2, ring: Ring) -> boolean,
	--- The plan distance between two points.
	length: (a: Vec2, b: Vec2) -> number,
	--- The one-based corner that starts the ring's longest side.
	longest: (ring: Ring) -> number,
	--- The ring moved inwards by `by` meters, or nil if it loses its shape.
	inset: (ring: Ring, by: number) -> Ring?,
	--- The distance, segment plus fraction (from 0) and point of a path nearest a plan point.
	nearest: (points: {Vec3}, p: Vec2) -> (number, number, Vec3),
	--- For each plan point, the side of a closed ring nearest it: the one-based corner the side starts at, how far along it (0 to 1) and the distance. One call for thousands of points.
	near_ring: (ring: {Vec2}, points: {Vec2}) -> ({number}, {number}, {number}),
	--- The faces a planar graph encloses, largest first.
	faces: (edges: {FaceEdge}) -> {Face},
	--- The straight skeleton of a simple ring: for each edge the face its wavefront sweeps, y being the distance from that edge.
	skeleton: (ring: Ring) -> {SkeletonFace},
	--- The walk grid of `grid.flood` traced: a shortest way from a start to each target it reaches, and with `outline` the outlines of the reached area grown by `grow` and simplified within `simplify`.
	flood_trace: (spec: TraceSpec) -> { reached: {boolean}, paths: {TracePath}, rings: {Ring} },
	--- Evenly spaced lines through a blended tensor field (grid, radial, along a line, a heightfield's contours, turned by noise), traced coarse level first: street layouts that bend, ring a centre and follow the land. Lines are simplified, short dead-end tails cut and lines crossing nothing dropped; every crossing is listed.
	streamlines: (spec: StreamSpec) -> { lines: {StreamLine}, crossings: {StreamCrossing} },
	--- The union, difference (a less b) or intersection of two sets of rings: outer rings counter-clockwise, holes clockwise.
	boolean: (a: {Ring}, b: {Ring}, op: "union" | "difference" | "intersection") -> {Ring},
	--- Rings grown by `by` meters (shrunk when negative), corners round unless `join` says: outer rings counter-clockwise, holes clockwise.
	offset: (rings: {Ring}, by: number, join: ("round" | "miter" | "square")?) -> {Ring},
	--- Triangles filling a ring less its holes, as one-based indices into the ring's corners followed by each hole's.
	fill: (ring: Ring, holes: {Ring}?) -> {{number}},
}
declare paint: {
	--- The name of a generated shader material for a paint sheet.
	material: (sheet: {[string]: any}) -> string,
}
--- Smooth repeatable noise at a plan point, with features `size` meters apart.
declare noise: (p: Vec2, size: Vec2, seed: number) -> number
--- A module from the plugin's `lib` folder, loaded once.
declare require: (name: string) -> any
declare terrain: {
	--- The terrain height under a plan point, or nil.
	ground: (x: number, z: number) -> number?,
	--- The cells of the terrain under a plan point (the one `terrain.ground` reads): the finest drawn within `reach` m of it (default 0), or nil.
	grid: (x: number, z: number, reach: number?) -> TerrainGrid?,
	--- Plan triangles filling a ring less its holes, cut along the triangles the terrain under its first corner over one is drawn as (at every level of detail), so a surface draped from them lies over one terrain triangle each; nil when no corner is over a terrain.
	pieces: (ring: {Vec2}, holes: {{Vec2}}?) -> {{Vec2}}?,
	--- `terrain.pieces` as an indexed mesh: each plan point once (points within a millimetre are one) and three one-based indices a triangle, ready for `Draw:mesh`. Much cheaper to walk than the pieces.
	mesh: (ring: {Vec2}, holes: {{Vec2}}?) -> { points: {Vec2}, indices: {number} }?,
}
export type Ctx = {
	--- Entities of a kind (or all). For the generator's own kinds, one entity at a time when it builds per entity.
	entities: (kind: string?) -> {Entity},
	--- Every entity of a kind, the generator's own kinds too, whose points come within the plan area `{min x, min z, max x, max z}`: the neighbours of what it builds. The result can hold an entity more than meets the area, never one less. A cached build is redone when one of them changes.
	near: (kind: string, area: {number}) -> {Entity},
	--- One entity, or nil.
	get: (id: string) -> Entity?,
	--- Which part of its work a generator declared with `shards` does: `index, count`, index from 1. Every part runs the whole script side by side; each builds its share and the outputs are joined in shard order. `1, 1` for any other generator.
	shard: () -> (number, number),
	--- A repeatable seed from a name.
	seed: (name: string) -> number,
	--- Where the generator puts what it makes.
	out: Out,
}
export type Out = {
	--- Add an entity; `name`, `revision` and transform fields may be left out.
	entity: (entity: NewEntity) -> (),
	--- Place a prefab group of the map (`prefab`) or a piece (`piece`).
	place: (placement: Placement) -> (),
	--- Build a piece once: entities in its own frame, origin where it is placed. Place it with `out.place { piece = name }` as often as needed; export stores it once and draws each placement as a copy. Entities are added by ID: one the piece already has is ignored, so a piece built again is unchanged, and one built differently needs another name.
	piece: (name: string, entities: {NewEntity}) -> (),
	--- A warning shown with the map.
	warn: (text: string) -> (),
	--- Say that entities of `kind` are drawn as plain stand-ins.
	stand_in: (kind: string) -> (),
	--- A named result for exports, reports and `generated.data`, such as `lanes`.
	data: (name: string, value: any) -> (),
}
declare json: {
	--- The value JSON `text` holds; an error if it is not JSON.
	decode: (text: string) -> any,
	--- `value` as compact JSON text.
	encode: (value: any) -> string,
}
declare assets: {
	--- The triangles of a glTF binary (`.glb`) a plugin ships, by path (`@std/art/x.glb`), grouped by flat colour; coplanar faces are kept 4 mm apart and faces under the base dropped.
	mesh: (path: string) -> AssetMesh,
}
declare curve: {
	--- An alignment of straights, clothoids and arcs through plan points.
	new: (points: {Vec2}, radius: number, spiral: number) -> Curve,
	--- The alignment at a distance along it.
	sample: (axis: Curve, s: number) -> Station,
	--- The stations between two distances, with both ends.
	span: (axis: Curve, from: number, to: number) -> {Station},
	--- Give the alignment heights at its points, easing over `ends` meters at each end.
	grade: (axis: Curve, heights: {number}, ends: {number}) -> (),
	--- Bank the alignment into its curves.
	bank: (axis: Curve, degrees: number, reach: number, ends: {number}) -> (),
	--- A copy to change on its own.
	clone: (axis: Curve) -> Curve,
	--- The steepest grade along the alignment, as rise over run.
	max_grade: (axis: Curve) -> number,
}
declare grid: {
	--- Where a body can walk on a plan: which targets it reaches from the starts, and the area the reached cells cover.
	flood: (spec: GridSpec) -> { reached: {boolean}, bounds: {number}? },
}
declare stone: {
	--- A course of chipped stones along rails, drawn into `d`.
	course: (d: Draw, material: string, rails: {Rail}, weather: number, seed: number) -> (),
}
