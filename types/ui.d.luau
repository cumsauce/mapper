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
export type UiScript = { toolbar: ((ctx: UiCtx) -> Made)?, inspector: ((entity: Entity, ctx: UiCtx) -> Made)?, world: ((ctx: UiCtx) -> Made)?, assets: ((ctx: UiCtx) -> Made)?, menus: { file: ((ctx: UiCtx) -> Made)?, view: ((ctx: UiCtx) -> Made)? }? }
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
--- A person's round badge: initials on a colour picked by `seed`, ringed
--- in the accent when `on` (being followed, say).
export type AvatarProps = {
	--- Sent when the avatar is clicked; not a button if missing.
	action: string?,
	--- Shown upper-cased: one or two letters.
	initials: string,
	--- The person's name, shown on hover.
	label: string?,
	--- Ringed in the accent colour.
	on: boolean?,
	--- Picks the avatar's colour from a fixed palette of five (`seed % 5`),
	--- so one person keeps one colour. A whole number.
	seed: number?,
}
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
--- A button that sends its `action`. With `menu`, it opens its children
--- (menu buttons, usually) below it instead, and a choice among them closes
--- the menu. The Mac key symbols ⌘ and ⇧ in its label and shortcut are
--- drawn as icons.
export type ButtonProps = {
	action: string?,
	--- A check mark at the right end when true: the selected entry of a
	--- menu. None when false or missing.
	checked: boolean?,
	--- Drawn dim; pressing it sends nothing. Its `tip` can say why.
	disabled: boolean?,
	--- A kit icon name ([`crate::Icon::named`]); with no label, an icon button.
	icon: string?,
	label: string?,
	menu: boolean?,
	--- Drawn pressed: a mode or a panel that is open.
	on: boolean?,
	--- Faint key text at the right end ("⇧⌘E"), as a menu entry shows.
	shortcut: string?,
	--- What the button is named on hover; an icon button's label if missing.
	tip: string?,
	variant: ButtonVariant?,
}
--- How a button reads.
export type ButtonVariant = "button" | "primary" | "menu" | "tab"
--- A labelled choice among `options`, picked from a list under it.
export type ChoiceProps = {
	bind: string,
	--- Empty: the control has no label beside it.
	label: string?,
	--- What each option shows, in the same order; the options themselves
	--- where missing.
	labels: {string}?,
	options: {string},
	--- What the setting does, on hover.
	tip: string?,
	value: string,
}
--- One thing on a lane, drawn by its `variant`.
export type ClipProps = {
	--- Sent when it is pressed.
	action: string?,
	--- The frame it hangs off, drawn as a thin link to its start.
	anchor: number?,
	--- The bind that gets `{start, end}` (whole frames) while it is dragged
	--- along its lane (a preview) and when it is let go (a change). Without
	--- it the clip stays put.
	drag: string?,
	--- A span's ends can be dragged to change `start` or `end` (with `drag`).
	edges: boolean?,
	--- Where a span or graph ends, in frames.
	["end"]: number?,
	--- A span's text, clipped to its length.
	label: string?,
	--- The value at a graph's top; the points' highest when missing.
	max: number?,
	--- The value at a graph's bottom; the points' lowest when missing.
	min: number?,
	--- A graph's points, `[frame, value]`, in frame order.
	points: {{number}}?,
	--- Drawn selected: outlined in the accent.
	selected: boolean?,
	--- Where it starts (or stands, for a key or tick), in frames.
	start: number?,
	--- How sure its place is; missing for known.
	state: ClipState?,
	--- What it is named on hover.
	tip: string?,
	variant: ClipVariant?,
}
--- How sure a clip's place is. Missing means known.
export type ClipState = "estimate" | "pending" | "stale"
--- How a clip is drawn.
export type ClipVariant = "span" | "key" | "tick" | "graph"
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
--- A labelled colour: a swatch that opens red, green and blue sliders.
--- Values are sRGB, 0 to 1. Dragging previews; letting go changes.
export type ColorProps = {
	bind: string,
	--- Empty: the control has no label beside it.
	label: string?,
	value: {number},
}
--- Children stacked top to bottom, close together.
export type ColumnProps = {
	--- As tall as its container (which must have a height): a column that
	--- holds a fixed header and one `scroll` column.
	fill: boolean?,
	--- The space between children, px; 4 if missing.
	gap: number?,
	--- Takes the height its `fill` parent has left and scrolls its children
	--- (mouse wheel) when they are taller.
	scroll: boolean?,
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
--- A button of a dialog: what it says and the action it sends.
export type DialogAction = {
	action: string,
	label: string,
}
--- A question that takes the place of a dialog's title row until answered.
export type DialogAsk = {
	cancel: DialogAction,
	--- Drawn as a dangerous choice.
	confirm: DialogAction,
	text: string,
}
--- A page of a dialog, listed down its left side.
export type DialogPage = {
	action: string,
	label: string,
	--- The open page.
	on: boolean?,
}
--- A modal card centred over a dim backdrop; its children are its body.
--- Clicking the backdrop, the × or pressing Escape sends `close`.
export type DialogProps = {
	ask: DialogAsk?,
	close: string,
	--- Page buttons down the left; none leaves the body the whole width.
	pages: {DialogPage}?,
	--- The main button, bottom right.
	primary: DialogAction?,
	--- Buttons bottom left; more than one go in a "More" menu.
	secondary: {DialogAction}?,
	title: string,
}
--- A rule between groups: horizontal, or with `vertical` a line between
--- the items of a row.
export type DividerProps = {
	vertical: boolean?,
}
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
--- A label beside any control: the child sits at the right. The inputs
--- (number, text, toggle, choice, slider, color) label themselves; this
--- labels anything else, a button or a row of them.
export type FieldProps = {
	label: string,
	--- What the setting does, on hover.
	tip: string?,
}
--- A short instruction in a bubble, as a mode's tools show.
export type HintProps = {
	text: string,
}
--- One selectable row of a list or tree. Set `key` for its identity.
export type ItemProps = {
	--- Sent when the row is clicked.
	action: string?,
	--- A checkbox before the label, ticked when true.
	check: boolean?,
	--- Sent when the checkbox is clicked.
	check_action: string?,
	--- The indent level, 12 px each.
	depth: number?,
	--- The row can be dragged; this is its payload in the `Drop` event.
	drag: string?,
	--- Rows dragged onto this one drop here: this names the target in the
	--- `Drop` event.
	drop: string?,
	--- Sent when the end button is clicked.
	end_action: string?,
	--- A small icon button at the right end (a visibility eye, say).
	end_icon: string?,
	--- The end button's name, shown on hover.
	end_label: string?,
	--- The label drawn faint (a hidden object, say).
	faint: boolean?,
	--- A fold arrow: open (pointing down) when true, closed when false, no
	--- arrow when missing. Rows in a tree without one are indented by its
	--- width, so icons line up.
	fold: boolean?,
	--- Sent when the fold arrow is clicked.
	fold_action: string?,
	--- A thin line in the left margin tying a member to its folder.
	guide: boolean?,
	--- A kit icon name ([`crate::Icon::named`]) or an image the host named
	--- in [`crate::element::ImageIcons`].
	icon: string?,
	label: string,
	--- Faint text at the right end.
	meta: string?,
	selected: boolean?,
	--- A row of a tree: without a fold arrow it keeps the arrow's 20 px
	--- gutter even at depth 0, so rows line up with or without arrows.
	--- (Rows with a fold, a depth or a guide are tree rows anyway.)
	tree: boolean?,
}
--- Plain text, with an optional icon before it. The Mac key symbols ⌘ and
--- ⇧ in it are drawn as icons (such a line does not wrap).
export type LabelProps = {
	--- A kit icon name ([`crate::Icon::named`]) or an image the host named
	--- in [`crate::element::ImageIcons`], drawn before the text in its tone.
	icon: string?,
	--- The icon's size in px; 16 if missing.
	icon_size: number?,
	size: LabelSize?,
	text: string,
	tone: LabelTone?,
	--- Wraps at its container's width (default); else one clipped line.
	wrap: boolean?,
}
--- How large a label is.
export type LabelSize = "small" | "body" | "title" | "mono"
--- How strongly a label reads.
export type LabelTone = "fg" | "dim" | "faint" | "bad" | "accent"
--- A row of a timeline: a label at the left and its clips (its children)
--- along time. Drawn on its own, it is a bare row of clips at 1 px a frame.
export type LaneProps = {
	--- Sent when its label is clicked.
	action: string?,
	--- A kit icon name ([`crate::Icon::named`]) before the label.
	icon: string?,
	--- The name at the lane's left.
	label: string?,
	--- Drawn as the selected lane: its label lit.
	selected: boolean?,
}
--- Which Bevy light a `light` entity becomes. Spot, directional and rect
--- lights shine along the entity's local -Z axis. `intensity` is lumens,
--- except for directional lights (lux). Directional lights ignore `range`.
export type LightType = "point" | "spot" | "directional" | "rect"
--- A bordered, scrolling box of rows (`item`s, its children), with an add
--- and a remove button under it when `add` is given.
export type ListProps = {
	--- The action of the + button in a bar under the rows; no bar if missing.
	add: string?,
	--- Rows dragged onto the space around the rows drop here: this names
	--- the target in the `Drop` event.
	drop: string?,
	--- Shown when there are no rows.
	empty: string?,
	--- Drawn in a bordered box (default); false sets the rows straight in
	--- the panel, with no border or background.
	frame: boolean?,
	--- The rows scroll past this height (px); none grows with them.
	max_height: number?,
	--- The action of the − button beside +; drawn disabled if missing.
	remove: string?,
}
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
	--- Empty: the control has no label beside it.
	label: string?,
	max: number?,
	min: number?,
	--- What the setting does, on hover.
	tip: string?,
	--- Shown after the label: "m", "°".
	unit: string?,
	value: number,
}
--- A pane's body under its title: the subject of the pane (a part's name),
--- a rule, then the children. Not closeable; a pane that goes away does so
--- with what it shows.
export type PanelProps = {
	--- The space between the children of its body, px; 10 if missing.
	gap: number?,
	title: string,
}
--- A named agent or client as a small pill: a dot in the name's colour
--- ([`crate::agent_color`]) and the name (cut at 18 characters), the dot and
--- border bright while it is `live`.
export type PillProps = {
	--- The whole name: it picks the colour; shown cut at 18 characters.
	label: string,
	--- Working now: bright dot, coloured border, main text.
	live: boolean?,
	--- What it says on hover; the name if missing.
	tip: string?,
}
export type Planet = "earth" | "hazy_earth" | "mars" | "venus" | "titan" | "custom"
--- A floating card: a tool's settings, a flyout of subtools. The host
--- places it; its children are its body.
export type PopoverProps = {
	--- A kit icon name ([`crate::Icon::named`]).
	icon: string?,
	title: string?,
}
--- Children side by side.
export type RowProps = {
	--- Across its whole container, on one line (a `spacer` among its
	--- children takes the spare room): a bar. Else it wraps, as wide as its
	--- children.
	fill: boolean?,
	--- The space between children, px; 6 if missing.
	gap: number?,
}
--- A titled group in a panel (Inspector, World).
export type SectionProps = {
	--- Sent when the heading of a folding section is clicked.
	action: string?,
	--- A fold arrow before the title: open (body shown) when true, closed
	--- (body hidden) when false, no arrow when missing.
	fold: boolean?,
	--- The space between the children of its body, px; 6 if missing.
	gap: number?,
	--- Short text at the heading's right: a count, a unit.
	meta: string?,
	title: string,
}
export type SkyRendering = "lookup" | "raymarched"
--- A labelled slider. Dragging sends each value as a preview, and the last
--- one, when let go, as the change.
export type SliderProps = {
	bind: string,
	--- Empty: the control has no label beside it.
	label: string?,
	max: number,
	min: number,
	--- What the value reads as ("Noon", "45°"); the number if missing.
	readout: string?,
	--- The step values snap to; 1 if missing.
	step: number?,
	value: number,
}
--- Empty space that grows to fill a row, pushing what follows to its end.
export type SpacerProps = {}
--- A row of tools on a floating panel, or a column with `vertical`. Tools
--- are named by their tooltips; a strip has no label.
export type StripProps = {
	--- A column of tools rather than a row.
	vertical: boolean?,
}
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
--- A labelled text box; edits send text to `bind`.
export type TextProps = {
	bind: string,
	commit: Commit?,
	--- Empty: the control has no label beside it.
	label: string?,
	--- Lines of a taller box under the label, full width, that wraps the
	--- text (words of a voice line, a card); a short field beside the label
	--- when missing.
	lines: number?,
	--- What the setting does, on hover.
	tip: string?,
	value: string?,
}
--- A ruler and lanes over time, with a playhead. Its children are lanes.
--- It fills its parent's width; `extent` frames fit across it.
export type TimelineProps = {
	--- The playhead's value: dragging on the ruler or an empty part of a
	--- lane sends the frame (a whole number) as a preview while dragged and
	--- as a change when let go. Without it the playhead cannot be moved.
	bind: string?,
	--- How many frames fit across the timeline's width; `frames` when
	--- missing.
	extent: number?,
	--- Frames per second, for the ruler's times (m:ss); 60 when missing.
	fps: number?,
	--- Where the playhead stands, in frames; none is drawn when negative.
	frame: number?,
	--- The length, in frames. The playhead stays within it.
	frames: number?,
	--- Draws the time over the length (`0.5 / 2.0 s`) in the corner over the
	--- lane labels, and keeps it with `frame`.
	readout: boolean?,
}
--- A labelled on / off switch.
export type ToggleProps = {
	bind: string,
	--- Empty: the control has no label beside it.
	label: string?,
	--- What the setting does, on hover.
	tip: string?,
	value: boolean?,
}
--- A tool button: an icon, named on hover, lit when `on`, or with no icon
--- its label as text. Its children, if any, are its flyout, shown under it,
--- or to its right with `beside` (a tool in a column).
export type ToolProps = {
	action: string,
	--- Its flyout opens to its right rather than under it.
	beside: boolean?,
	--- A kit icon name ([`crate::Icon::named`]) or an image the host named
	--- in [`crate::element::ImageIcons`]; empty shows the label instead.
	icon: string?,
	label: string,
	--- Marks a tool that opens a flyout (a small corner triangle).
	menu: boolean?,
	--- What the arrow half of a split tool sends.
	menu_action: string?,
	on: boolean?,
	--- A split tool's menu is open (its flyout is shown).
	open: boolean?,
	--- A toggle and its menu as two halves of one tool: the main half sends
	--- `action` and is lit in the accent when `on`; the arrow half sends
	--- `menu_action` and shows the children as a flyout while `open`.
	split: boolean?,
}
export type Transform = {
	rotation: {number},
	scale: {number},
	translation: {number},
}
--- A label over a row of number boxes, one per value (X, Y, Z by default).
--- Each box sends its own number to `<bind>.<index>`.
export type VectorProps = {
	bind: string,
	commit: Commit?,
	--- Values are shown multiplied by this and sent divided by it (57.2958
	--- shows radians as degrees).
	factor: number?,
	--- Empty: the control has no label beside it.
	label: string?,
	--- A short name per box ("U", "V"); coloured X, Y, Z, W if missing.
	labels: {string}?,
	max: number?,
	min: number?,
	value: {number},
}
--- A cube showing which way a 3D view looks. Dragging turns it about the
--- screen's vertical and horizontal axes; clicking a face, edge or corner
--- turns it to look from there.
export type ViewcubeProps = {
	--- The value events are sent to: `{q}` while dragging (a preview), and
	--- `{dir, q}` when a click has finished turning the cube. `q` is the
	--- orientation `[w, x, y, z]`, `dir` the view direction `[x, y, z]`.
	bind: string?,
	--- The starting tilt about the horizontal axis, radians; 0.52 when
	--- missing.
	pitch: number?,
	--- The cube's width and height, px; 88 when missing.
	size: number?,
	--- The starting turn about the vertical axis, radians; -0.7 when
	--- missing.
	yaw: number?,
}
--- Map-wide settings. Colors are sRGB in 0..=1.
export type World = {
	--- Absent until one is added.
	atmosphere: Atmosphere?,
	--- Viewport and game background.
	clear_color: {number}?,
}

declare ui: {
	--- A person's round badge: initials on a colour picked by `seed`, ringed
	avatar: (props: AvatarProps & Children) -> Element,
	--- A button that sends its `action`. With `menu`, it opens its children
	button: (props: ButtonProps & Children) -> Element,
	--- A labelled choice among `options`, picked from a list under it.
	choice: (props: ChoiceProps & Children) -> Element,
	--- One thing on a lane, drawn by its `variant`.
	clip: (props: ClipProps & Children) -> Element,
	--- A labelled colour: a swatch that opens red, green and blue sliders.
	color: (props: ColorProps & Children) -> Element,
	--- Children stacked top to bottom, close together.
	column: (props: ColumnProps & Children) -> Element,
	--- A modal card centred over a dim backdrop; its children are its body.
	dialog: (props: DialogProps & Children) -> Element,
	--- A rule between groups: horizontal, or with `vertical` a line between
	divider: (props: DividerProps & Children) -> Element,
	--- A label beside any control: the child sits at the right. The inputs
	field: (props: FieldProps & Children) -> Element,
	--- A short instruction in a bubble, as a mode's tools show.
	hint: (props: HintProps & Children) -> Element,
	--- One selectable row of a list or tree. Set `key` for its identity.
	item: (props: ItemProps & Children) -> Element,
	--- Plain text, with an optional icon before it. The Mac key symbols ⌘ and
	label: (props: LabelProps & Children) -> Element,
	--- A row of a timeline: a label at the left and its clips (its children)
	lane: (props: LaneProps & Children) -> Element,
	--- A bordered, scrolling box of rows (`item`s, its children), with an add
	list: (props: ListProps & Children) -> Element,
	--- A muted line of explanation.
	note: (props: NoteProps & Children) -> Element,
	--- A labelled number box; edits send numbers to `bind`.
	number: (props: NumberProps & Children) -> Element,
	--- A pane's body under its title: the subject of the pane (a part's name),
	panel: (props: PanelProps & Children) -> Element,
	--- A named agent or client as a small pill: a dot in the name's colour
	pill: (props: PillProps & Children) -> Element,
	--- A floating card: a tool's settings, a flyout of subtools. The host
	popover: (props: PopoverProps & Children) -> Element,
	--- Children side by side.
	row: (props: RowProps & Children) -> Element,
	--- A titled group in a panel (Inspector, World).
	section: (props: SectionProps & Children) -> Element,
	--- A labelled slider. Dragging sends each value as a preview, and the last
	slider: (props: SliderProps & Children) -> Element,
	--- Empty space that grows to fill a row, pushing what follows to its end.
	spacer: (props: SpacerProps & Children) -> Element,
	--- A row of tools on a floating panel, or a column with `vertical`. Tools
	strip: (props: StripProps & Children) -> Element,
	--- A labelled text box; edits send text to `bind`.
	text: (props: TextProps & Children) -> Element,
	--- A ruler and lanes over time, with a playhead. Its children are lanes.
	timeline: (props: TimelineProps & Children) -> Element,
	--- A labelled on / off switch.
	toggle: (props: ToggleProps & Children) -> Element,
	--- A tool button: an icon, named on hover, lit when `on`, or with no icon
	tool: (props: ToolProps & Children) -> Element,
	--- A label over a row of number boxes, one per value (X, Y, Z by default).
	vector: (props: VectorProps & Children) -> Element,
	--- A cube showing which way a 3D view looks. Dragging turns it about the
	viewcube: (props: ViewcubeProps & Children) -> Element,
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
	--- The plugin's tool picked as the active tool (`pick:<tool>`).
	active: string?,
	--- The selected entity.
	selected: Entity?,
	--- The map's world settings, with any preset the map has not changed filled in (the air and sun of its planet). `world.<path>` binds set them.
	world: World,
	--- Whether the map has a sun (a directional light).
	sunlit: boolean,
	--- What the Inspector shows: `state` (`none`, `one`, `many`, `draft`) and its groups (see `crates/mapper_desktop/src/editor_ui.rs`).
	inspector: any,
	--- The Assets tab: the search typed, the project's model files matching it, and whether the map is saved in a project.
	assets: { search: string, files: { string }, saved: boolean },
	--- The Scene outline (the editor's own): `groups` (sorted; `name`, `open`, `selected` when every member is, `objects`) and ungrouped `objects`, each `{ id, name, hidden, selected, group, open, cuts }`.
	scene: any,
	--- The Settings dialog while it is open (the editor's own): its page, the project's name and folder, and the installed plugins.
	settings: any,
	--- The title bar (the editor's own): the project title, its menus and the people editing.
	header: any,
	--- The status bar (the editor's own): the camera hint, the brush being drawn and the latest status.
	footer: { hint: string, brush: string, status: string },
	--- The bar at the viewport's top right (the editor's own): snapping and shading.
	viewbar: any,
	--- The tool row (the editor's own): the object tools; also the chosen tool's options.
	tools: any,
	--- The row under the tools (the editor's own): as `tools`, for the chosen tool's options.
	options: any,
	--- Under the Inspector (the editor's own): the people editing and their suggested edits.
	people: any,
	--- The sidebar's tab column (the editor's own): the open tab, and a tab per plugin with world sections.
	tabs: { tab: string, plugins: {{ id: string, name: string, icon: string }} },
	--- The UI's own flags that are on (`toggle:<flag>` flips one): a group that is open.
	flags: {[string]: boolean},
	--- The usual control of a tool setting, by bind (`<tool>.<param>`).
	setting: (bind: string) -> Element,
}
