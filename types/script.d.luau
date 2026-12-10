-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`.
-- Scripts, tools, ops and reports: A `script` shaping op, a plugin tool, a plugin op or a plugin report. It may change the map through `map` (a report's changes are thrown away). No files, network or processes; `require` reaches only a plugin's `lib` folder. A run stops after 20 seconds or 256 MB.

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
--- A point of an alignment: distance along it, plan point, height, direction, bank and lift.
export type Station = { s: number, p: Vec2, y: number, d: Vec2, tilt: number, lift: number }
--- An alignment from `curve.new`; pass it back to the other `curve` functions.
export type Curve = { stations: {Station}, length: number, min_radius: number, pi: {number} }
--- A plan of `width` by `depth` meters in cells; walls as `segments`, blocks as `boxes` `[x0, z0, x1, z1]`.
export type GridSpec = { width: number, depth: number, cell: number, edge: number, clear: number, margin: number, segments: {{Vec2}}?, boxes: {{number}}?, starts: {Vec2}?, targets: {Vec2}?, bounds: boolean? }
--- A piece of levelled ground: end points and half width.
export type Capsule = { a: Vec3, b: Vec3, half: number }
--- How to level: ease back over `margin` m; corridors tunnel where deeper than `tunnel` m, with `bore` m of headroom.
export type Level = { margin: number, pieces: {Capsule}, corridors: {{Capsule}}?, clear: number?, tunnel: number?, bore: number? }
export type Axis = "x" | "y" | "z"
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
	type: "terrain",
	width: number,
} | {
	asset: string,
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
export type Sculpt = "raise" | "lower" | "smooth" | "flatten"
export type ShapeOp = {
	center: {number},
	id: string,
	material: string?,
	op: "terrain_create",
	--- Width (X) and depth (Z) in meters.
	size: {number},
	--- Meters between height samples.
	spacing: number,
} | {
	amount: number,
	at: {number},
	--- World height that flatten blends toward.
	height: number?,
	id: string,
	mode: Sculpt,
	op: "terrain_sculpt",
	radius: number,
} | {
	amount: number,
	--- Meters between hills.
	feature: number,
	id: string,
	op: "terrain_noise",
	seed: number?,
} | {
	id: string,
	op: "brush_to_mesh",
} | {
	--- Local meters.
	by: {number},
	id: string,
	op: "mesh_move",
	vertices: {number},
} | {
	distance: number,
	id: string,
	op: "mesh_extrude",
	triangles: {number},
} | {
	id: string,
	op: "mesh_delete",
	triangles: {number},
} | {
	id: string,
	mapping: Mapping?,
	op: "mesh_uv_project",
} | {
	id: string,
	op: "mesh_uv_set",
	uvs: {{number}},
	vertices: {number},
} | {
	at: {number},
	id: string,
	--- "#RRGGBB" or "mat:name".
	material: string,
	op: "terrain_paint",
	radius: number,
	--- Coverage added at the center, 0 to 1.
	strength: number,
} | {
	count: number,
	ids: {string},
	offset: {number},
	op: "array",
} | {
	at: number,
	axis: Axis,
	--- Keep the originals and mirror copies of them.
	copy: boolean?,
	ids: {string},
	op: "mirror",
} | {
	count: number,
	id: string,
	max: {number},
	min: {number},
	--- A terrain to stand the copies on; they keep their height above
	--- y = 0 as height above the ground.
	on: string?,
	op: "scatter",
	seed: number?,
	--- Turn each copy randomly about Y.
	spin: boolean?,
} | {
	group: string?,
	ids: {string},
	op: "group",
} | {
	from: string,
	op: "rename_group",
	to: string,
} | {
	args: any,
	op: "plugin",
	--- Replace objects of this run that were changed or deleted by hand.
	overwrite: boolean?,
	--- Not needed when updating a run.
	plugin: string?,
	run: string?,
	seed: number?,
	tool: string?,
} | {
	op: "plugin_remove",
	overwrite: boolean?,
	run: string,
} | {
	op: "plugin_detach",
	run: string,
} | {
	args: any,
	op: "script",
	--- A script file inside the map's project folder.
	path: string?,
	seed: number?,
	--- The script itself, or give `path`.
	source: string?,
} | {
	at: {number},
	id: string,
	op: "prefab_place",
	prefab: string,
	--- Turn about Y in radians.
	yaw: number?,
} | {
	ids: {string},
	--- Meters above the surface; negative sinks in.
	offset: number?,
	--- What to stand on. Omit for any terrain, brush or mesh patch.
	on: {string}?,
	op: "drop",
}
export type TerrainLayer = {
	--- "#RRGGBB" or "mat:name".
	material: string,
	--- Coverage at each height sample, 0 to 255.
	weights: {number},
}
export type Transform = {
	rotation: {number},
	scale: {number},
	translation: {number},
}

declare map: {
	--- One entity, or nil.
	get: (id: string) -> Entity?,
	--- Whether an entity exists, without reading it.
	has: (id: string) -> boolean,
	--- All entities, or those of one kind such as `"road"`.
	list: (kind: string?) -> {Entity},
	--- Add or replace. `id` and `kind` are required; `name`, `revision` and transform fields may be left out.
	put: (entity: NewEntity) -> (),
	--- Remove an entity; whether it existed.
	delete: (id: string) -> boolean,
	--- Run one shaping op (not `drop` or `script`).
	shape: (op: ShapeOp) -> (),
}
declare plugin: {
	--- The merged object of the plugins' JSON data file `name` (such as `roads.json`), or empty.
	data: (name: string) -> {[string]: any},
}
declare generated: {
	--- A named result of the generators for the map as it stands, such as `lanes`.
	data: (name: string) -> any,
	--- What the generators warn about for the map as it stands.
	warnings: () -> {string},
}
--- A module from the plugin's `lib` folder, loaded once.
declare require: (name: string) -> any
--- The op's or tool's arguments, checked.
declare args: {[string]: any}
--- In a plugin tool, the name of the run; otherwise nil.
declare run: string?
declare geo: {
	--- A point moved by a transform.
	transform: (p: Vec3, t: Transform) -> Vec3,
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
	--- The faces a planar graph encloses, largest first.
	faces: (edges: {FaceEdge}) -> {Face},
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
declare terrain: {
	--- The terrain height under a plan point, or nil.
	ground: (x: number, z: number) -> number?,
	--- A gentle way over a terrain; ground near `favored` points is cheaper.
	route: (terrain: string, from: Vec2, to: Vec2, max_grade: number, water: number?, favored: {Vec2}?) -> {Vec3},
	--- Level a terrain under capsules, tunnelling under deep corridors.
	level: (terrain: string, spec: Level) -> (),
	--- Cut a channel along points whose heights are the surface.
	carve: (terrain: string, points: {Vec3}, width: number, depth: number) -> (),
	--- Sink a terrain under surfaces so none shows through; how many samples moved.
	under: (terrain: string, surfaces: {{Vec3}}, drop: number?) -> number,
}
