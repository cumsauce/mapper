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
--- A piece of levelled ground: end points and half width.
export type Capsule = { a: Vec3, b: Vec3, half: number }
--- How to level: ease back over `margin` m; corridors tunnel where deeper than `tunnel` m, with `bore` m of headroom.
export type Level = { margin: number, pieces: {Capsule}, corridors: {{Capsule}}?, clear: number?, tunnel: number?, bore: number? }
--- A terrain's cells: the plan point of its first sample and one cell's size. Each cell is drawn as two triangles split from its +x corner to its +z corner.
export type TerrainGrid = { origin: Vec2, cell: Vec2 }
--- Which entities to list; every field given must match.
export type Filter = { ids: {string}?, kind: string?, group: string?, name: string?, area: { min: Vec2, max: Vec2 }? }
--- What a snapshot holds: only `ids`, or everything but `without`; visual surfaces (the default), colliders or both.
export type SpaceSpec = { ids: {string}?, without: {string}?, scope: ("visual" | "collision" | "all")? }
--- An axis-aligned box in world meters.
export type Bounds = { min: Vec3, max: Vec3 }
--- A surface point: whose it is, where, how far from the query and which way it faces.
export type Hit = { entity_id: string, position: Vec3, distance_m: number, normal: Vec3, source: string }
--- An entity a query could not evaluate, and why.
export type Unavailable = { entity_id: string, reason: string, detail: string? }
--- The gap between two entities, with the closest point on each.
export type Measure = { measurement: { distance_m: number, point_a: Vec3, point_b: Vec3, meets_clearance: boolean? }?, solid: any?, unavailable: {Unavailable} }
--- Segments in the plane's own two coordinates (`z, y` across X, `x, z` across Y, `x, y` across Z).
export type Section = { sections: {{ entity_id: string, source: string, segments: {{{number}}} }}, unavailable: {Unavailable}, total_segments: number, next_offset: number? }
--- A walk to check and the body making it: radius 0.3, height 1.8, step 0.3 m and 45 degrees unless given.
export type Route = { from: Vec3, to: Vec3, via: {Vec3}?, radius: number?, height: number?, step: number?, max_slope: number?, cell: number? }
--- Whether the walk is possible; `reachable` is nil when something could not be evaluated.
export type RouteCheck = { reachable: boolean?, computed_reachable: boolean, message: string, cell_m: number, unavailable: {Unavailable} }
--- Each spawn marker's floor, headroom and enclosing colliders.
export type SpawnReport = { checks: {{ marker_id: string, passed: boolean?, supported: boolean, below: Hit?, obstruction: Hit?, inside_colliders: {string} }}, unsupported_colliders: {string} }
--- A model as a linked_prop `asset` path; a prop resting on height h goes at y = h - min[2].
export type Asset = { asset: string, size: Vec3?, min: Vec3?, max: Vec3?, triangles: number, error: string? }
--- A tiling material and the meters one repeat covers.
export type Material = { material: string, tile_m: number, description: string, tags: {string} }
--- Air that works for any body. Thickness is optical depth straight up.
export type Air = {
	--- Light an upper layer absorbs, as ozone does.
	absorber_color: {number},
	absorber_thickness: number,
	--- Share of the light dust and haze scatter rather than absorb.
	dust_color: {number},
	--- Dust's forward scattering, -1 to 1.
	dust_forward: number,
	dust_scale_height_km: number,
	dust_thickness: number,
	--- Light the gas scatters, strongest channel at full.
	gas_color: {number},
	gas_scale_height_km: number,
	gas_thickness: number,
}
--- Bevy's atmosphere. The sun is a directional light in the map.
export type Atmosphere = {
	--- What the air is made of. Absent: the planet preset's own.
	air: Air?,
	ground_albedo: {number}?,
	--- Distance over which aerial haze is computed.
	haze_km: number?,
	--- Height of the air above the planet surface.
	height_km: number?,
	--- Which planet's air scatters the light.
	planet: Planet?,
	--- Planet radius.
	radius_km: number?,
	rendering: SkyRendering?,
	--- Brightness of the light the sky casts on the map.
	sky_light: number?,
	sky_samples: number?,
	--- Where the sun stands. Setting it aims the map's sun light.
	sun: SunPath?,
}
export type Axis = "x" | "y" | "z"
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
export type Planet = "earth" | "hazy_earth" | "mars" | "venus" | "titan" | "custom"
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
	op: "terrain_simplify",
	--- Meters a tile may add and still fold. Default 0.01.
	tolerance: number?,
} | {
	depth: number,
	heights: {number},
	id: string,
	op: "terrain_heights",
	origin: {number},
	spacing: number,
	width: number,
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
	group: string?,
	ids: {string}?,
	kind: string?,
	op: "delete",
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
	--- The IDs the person has selected, which the tool reads as
	--- `selection`.
	selection: {string}?,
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
	--- The IDs the person has selected, which the script reads as
	--- `selection`.
	selection: {string}?,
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
export type SkyRendering = "lookup" | "raymarched"
--- The sun's place in the sky, in angles so any body reads the same. North
--- is -Z and east is +X until `north_deg` turns them.
export type SunPath = {
	--- 0 to 180; past 90 the body spins backwards.
	axial_tilt_deg: number?,
	illuminance_lx: number?,
	latitude_deg: number?,
	--- Turns north clockwise as seen from above.
	north_deg: number?,
	--- Position in the orbit from the spring equinox, 0 to 360.
	orbit_deg: number?,
	--- The body's turn from local noon, -180 to 180.
	rotation_deg: number?,
	--- Apparent diameter of the sun.
	size_deg: number?,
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
--- Map-wide settings. Colors are sRGB in 0..=1.
export type World = {
	--- Absent until one is added.
	atmosphere: Atmosphere?,
	--- Viewport and game background.
	clear_color: {number}?,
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
	--- Run one shaping op or plugin op, such as `drop` or `road` (not `script` or a `plugin` tool run).
	shape: (op: ShapeOp) -> (),
	--- The entities matching every field given: `ids`, `kind`, `group`, `name` (part of ID or name) and plan `area`.
	find: (filter: Filter) -> {Entity},
	--- Change part of an entity and return it: objects merge, arrays and values replace, nil fields are kept.
	patch: (id: string, set: {[string]: any}) -> Entity,
	--- Clear optional fields, such as `group`, given as dotted paths; returns the entity.
	unset: (id: string, fields: {string}) -> Entity,
	--- The world settings: clear color and atmosphere.
	world: () -> World,
	--- Replace the world settings; a changed sun path aims the Sun light when the edit lands.
	set_world: (world: World) -> (),
	--- A snapshot of the map's evaluated surfaces (brushes after cuts, meshes, terrain, generated geometry, linked models and colliders) to measure many times.
	space: (spec: SpaceSpec?) -> Space,
	--- Closest points of two entities and the gap between them; `solid` adds shared volume for closed solids.
	measure: (a: string, b: string, clearance: number?, solid: boolean?) -> Measure,
	--- Where an axis-aligned plane cuts the map's surfaces and colliders, as segments per entity: 4096 at a time from `offset`.
	section: (axis: "x" | "y" | "z", at: number, ids: {string}?, offset: number?) -> Section,
	--- Whether a body can walk from one point to another over the map's collision geometry.
	route: (spec: Route) -> RouteCheck,
	--- Floor and headroom at visible `spawn` markers, or one marker.
	spawns: (marker: string?, standing: number?, drop: number?) -> SpawnReport,
	--- The glTF models in the map's project folder, with their size relative to their origin.
	assets: (query: string?) -> {Asset},
	--- The tiling materials the map can use, as `material` values with their tile size.
	materials: (query: string?) -> {Material},
}
declare plugin: {
	--- The merged object of the plugins' JSON data file `name` (such as `roads.json`), or empty.
	data: (name: string) -> {[string]: any},
	--- What a plugin report (as `plugin_report` runs it) tells of the map as it stands.
	report: (id: string, args: {[string]: any}?) -> any,
	--- Why an entity kind does not fit its plugin's schema and validator, or nil when it fits.
	check: (kind: {type: string, [string]: any}) -> string?,
}
declare generated: {
	--- A named result of the generators for the map as it stands, such as `lanes`.
	data: (name: string) -> any,
	--- What the generators warn about for the map as it stands.
	warnings: () -> {string},
	--- The triangles the map draws as it stands, generated ones included: those of `entity` (an ID, or an owner's ID before `#`), whose material starts with `material`; `far` adds distant levels, `uvs` the texture coordinates.
	meshes: (spec: { entity: string?, material: string?, far: boolean?, uvs: boolean? }?) -> { { entity: string, material: string?, detail: string, positions: {Vec3}, indices: {number}, uvs: {{number}}? } },
	--- Faces the map draws that face the same way within 2 mm of one plane and overlap, so they z-fight (what `audit_map` reports as `coincident_faces`), the pairs of meshes with the most overlap first.
	coincident: () -> { { entity_a: string, material_a: string?, entity_b: string, material_b: string?, area_m2: number, triangles: number, at: Vec3, facing: Vec3 } },
	--- The entities the generators make of the map as it stands (IDs `owner#...`), of one kind's `type` if given.
	entities: (kind: string?) -> {Entity},
	--- The procedural surfaces of the meshes `generated.meshes` would give: each layer's material and texel bytes, and the surface sampled at `uv` meters (default `{0, 0}`). Meshes with plain materials are left out.
	surfaces: (spec: { entity: string?, material: string? }?, uv: {number}?) -> { { entity: string, material: string?, layers: { { name: string, tile: number, texels: number } }, sample: { color: Vec3, normal: Vec3, roughness: number, metallic: number } } },
	--- Why the map as it stands would not export, or nil when it would. Nothing is exported; a saved map is checked in its own folder.
	export_error: () -> string?,
}
--- A module from the plugin's `lib` folder, loaded once.
declare require: (name: string) -> any
--- The op's or tool's arguments, checked.
declare args: {[string]: any}
--- In a plugin tool, the name of the run; otherwise nil.
declare run: string?
--- The IDs selected when the tool or script was run; empty when nothing was.
declare selection: {string}
export type Space = {
	--- The box around every surface in the snapshot, or nil if it is empty.
	bounds: (self: Space) -> Bounds?,
	--- The first surface along a ray, within `max` meters.
	raycast: (self: Space, origin: Vec3, direction: Vec3, max: number?) -> Hit?,
	--- The surface point nearest a point, within `max` meters.
	closest: (self: Space, point: Vec3, max: number?) -> Hit?,
	--- The highest surface over a plan point.
	ground: (self: Space, x: number, z: number) -> Hit?,
	--- What could not be evaluated, such as a linked model of an unsaved map; queries do not see it.
	unavailable: (self: Space) -> {Unavailable},
}
declare geo: {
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
declare terrain: {
	--- The terrain height under a plan point, or nil.
	ground: (x: number, z: number) -> number?,
	--- The cells of the terrain under a plan point (the one `terrain.ground` reads): the finest drawn within `reach` m of it (default 0), or nil.
	grid: (x: number, z: number, reach: number?) -> TerrainGrid?,
	--- Plan triangles filling a ring less its holes, cut along the triangles the terrain under its first corner over one is drawn as (at every level of detail), so a surface draped from them lies over one terrain triangle each; nil when no corner is over a terrain.
	pieces: (ring: {Vec2}, holes: {{Vec2}}?) -> {{Vec2}}?,
	--- `terrain.pieces` as an indexed mesh: each plan point once (points within a millimetre are one) and three one-based indices a triangle, ready for `Draw:mesh`. Much cheaper to walk than the pieces.
	mesh: (ring: {Vec2}, holes: {{Vec2}}?) -> { points: {Vec2}, indices: {number} }?,
	--- One terrain's height under a plan point, or nil off it.
	height: (terrain: string, x: number, z: number) -> number?,
	--- One terrain's drawn heights on a grid: `width` by `depth` samples from `origin`, `spacing` meters apart, row by row with X fastest (as the `terrain_heights` op takes them). Fails where the grid runs off the terrain.
	samples: (terrain: string, origin: Vec2, spacing: number, width: number, depth: number) -> {number},
	--- Opens a terrain inside plan rings of [x, z] corners, at every level of detail (a pit cut in a road); its heights stay.
	open: (terrain: string, rings: {{Vec2}}) -> (),
	--- A gentle way over a terrain; ground near `favored` points is cheaper.
	route: (terrain: string, from: Vec2, to: Vec2, max_grade: number, water: number?, favored: {Vec2}?) -> {Vec3},
	--- Level a terrain under capsules, tunnelling under deep corridors.
	level: (terrain: string, spec: Level) -> (),
	--- Cut a channel along points whose heights are the surface.
	carve: (terrain: string, points: {Vec3}, width: number, depth: number) -> (),
	--- Sink a terrain under surfaces (rings, or outlines with holes left alone) so none shows through; how many samples moved.
	under: (terrain: string, surfaces: {{Vec3} | { outline: {Vec3}, holes: {{Vec3}}? }}, drop: number?) -> number,
	--- Grade a terrain onto sloping surfaces: samples inside one take its height, and those within `margin` meters (default 2) ease from its nearest edge back to their own, the strongest pull winning. Holes are left alone. How many samples moved.
	grade: (terrain: string, surfaces: {{Vec3} | { outline: {Vec3}, holes: {{Vec3}}? }}, margin: number?) -> number,
	--- Where a terrain lies below `level`, as rings (within `area` if given): outer rings counter-clockwise, holes clockwise.
	contour: (terrain: string, level: number, area: {Ring}?) -> {Ring},
}
declare json: {
	--- The value JSON `text` holds; an error if it is not JSON.
	decode: (text: string) -> any,
	--- `value` as compact JSON text.
	encode: (value: any) -> string,
}
