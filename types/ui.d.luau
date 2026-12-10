-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`.
-- Plugin ui scripts: A plugin's `ui` script returns a function per place of the editor (`UiScript`). The editor calls them when it redraws, each in a fresh sandbox with a 250 ms limit; they describe UI and cannot change the map. `require` reaches only the plugin's `lib` folder.

--- A plan point `[x, z]` in meters.
export type Vec2 = {number}
--- A point `[x, y, z]` in meters, Y up.
export type Vec3 = {number}
--- A closed outline of plan points.
export type Ring = {Vec2}
--- Described UI: a kind, its props and its children.
export type Element = { type: string, key: string?, children: {Element}?, [string]: any }
--- An element's list part: its children. `nil` and `false` are skipped; a list counts as its items.
export type Children = { [number]: (Element | {Element} | false)? }
--- What a place's function returns.
export type Made = Element | {Element} | nil
--- What a `ui` script returns: a function per place. Annotate it (`local places: UiScript = {...}`) to have it checked.
export type UiScript = { toolbar: ((ctx: UiCtx) -> Made)?, inspector: ((entity: Entity, ctx: UiCtx) -> Made)?, world: ((ctx: UiCtx) -> Made)?, menus: { file: ((ctx: UiCtx) -> Made)?, view: ((ctx: UiCtx) -> Made)? }?, modes: {{ id: string, name: string }}? }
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
--- A button that sends its `action`.
export type ButtonProps = {
	action: string,
	label: string,
	variant: ButtonVariant?,
}
--- How a button reads.
export type ButtonVariant = "button" | "primary" | "menu"
--- A labelled choice among `options`; a click moves to the next one.
export type ChoiceProps = {
	bind: string,
	label: string,
	options: {string},
	value: string,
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
--- When a field reports what was typed.
export type Commit = "typing" | "enter"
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
--- A short instruction in a bubble, as a mode's tools show.
export type HintProps = {
	text: string,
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
--- A muted line of explanation.
export type NoteProps = {
	text: string,
}
--- A labelled number box; edits send numbers to `bind`.
export type NumberProps = {
	bind: string,
	commit: Commit?,
	label: string,
	max: number?,
	min: number?,
	--- Shown after the label: "m", "°".
	unit: string?,
	value: number,
}
--- A floating card: a tool's settings, a flyout of subtools. The host
--- places it; its children are its body.
export type PopoverProps = {
	--- A kit icon name ([`crate::Icon::named`]).
	icon: string?,
	title: string?,
}
--- Children side by side.
export type RowProps = {[string]: any}
--- A titled group in a panel (Inspector, World).
export type SectionProps = {
	--- Short text at the heading's right: a count, a unit.
	meta: string?,
	title: string,
}
--- A named column of tools.
export type StripProps = {
	label: string?,
}
export type TerrainLayer = {
	--- "#RRGGBB" or "mat:name".
	material: string,
	--- Coverage at each height sample, 0 to 255.
	weights: {number},
}
--- A labelled text box; edits send text to `bind`.
export type TextProps = {
	bind: string,
	commit: Commit?,
	label: string,
	value: string?,
}
--- A labelled on / off switch.
export type ToggleProps = {
	bind: string,
	label: string,
	value: boolean?,
}
--- A tool button: an icon, named on hover, lit when `on`. Its children, if
--- any, are its flyout, shown to its right.
export type ToolProps = {
	action: string,
	--- A kit icon name ([`crate::Icon::named`]) or an image the host named
	--- in [`crate::element::ImageIcons`].
	icon: string,
	label: string,
	--- Marks a tool that opens a flyout (a small corner triangle).
	menu: boolean?,
	on: boolean?,
}
export type Transform = {
	rotation: {number},
	scale: {number},
	translation: {number},
}

declare ui: {
	--- A button that sends its `action`.
	button: (props: ButtonProps & Children) -> Element,
	--- A labelled choice among `options`; a click moves to the next one.
	choice: (props: ChoiceProps & Children) -> Element,
	--- A short instruction in a bubble, as a mode's tools show.
	hint: (props: HintProps & Children) -> Element,
	--- A muted line of explanation.
	note: (props: NoteProps & Children) -> Element,
	--- A labelled number box; edits send numbers to `bind`.
	number: (props: NumberProps & Children) -> Element,
	--- A floating card: a tool's settings, a flyout of subtools. The host
	popover: (props: PopoverProps & Children) -> Element,
	--- Children side by side.
	row: (props: RowProps & Children) -> Element,
	--- A titled group in a panel (Inspector, World).
	section: (props: SectionProps & Children) -> Element,
	--- A named column of tools.
	strip: (props: StripProps & Children) -> Element,
	--- A labelled text box; edits send text to `bind`.
	text: (props: TextProps & Children) -> Element,
	--- A labelled on / off switch.
	toggle: (props: ToggleProps & Children) -> Element,
	--- A tool button: an icon, named on hover, lit when `on`. Its children, if
	tool: (props: ToolProps & Children) -> Element,
	--- An element of a kind by name, for a kind whose name is not a valid field.
	element: (kind: string, props: {[string]: any}) -> Element,
}
--- A module from the plugin's `lib` folder, loaded once.
declare require: (name: string) -> any
export type UiCtx = {
	--- The plugin's id.
	plugin: string,
	--- Every tool setting's value now, by tool and setting.
	params: {[string]: {[string]: any}},
	--- Each tool's icon name, by tool.
	icons: {[string]: string},
	--- The tool whose flyout is open.
	open: string?,
	--- The mode tool picked.
	active: string?,
	--- The plugin's mode, while one is chosen.
	mode: string?,
	--- The selected entity.
	selected: Entity?,
	--- The usual control of a tool setting, by bind (`<tool>.<param>`).
	setting: (bind: string) -> Element,
}
