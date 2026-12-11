# UI reference

<!-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`. -->

Described UI for plugin `ui` scripts. The [plugins guide](../plugins.md#ui-scripts) explains places, actions and binds.

## Plugin ui scripts

A plugin's `ui` script returns a function per place of the editor (`UiScript`). The editor calls them when it redraws, each in a fresh sandbox with a 250 ms limit; they describe UI and cannot change the map. `require` reaches only the plugin's `lib` folder.

Definitions for editors: [`types/ui.d.luau`](../../types/ui.d.luau).

### `ui`

| Name | Type | |
| --- | --- | --- |
| `ui.avatar` | `(props: AvatarProps & Children) -> Element` | A person's round badge: initials on a colour picked by `seed`, ringed |
| `ui.button` | `(props: ButtonProps & Children) -> Element` | A button that sends its `action`. With `menu`, it opens its children |
| `ui.choice` | `(props: ChoiceProps & Children) -> Element` | A labelled choice among `options`, picked from a list under it. |
| `ui.clip` | `(props: ClipProps & Children) -> Element` | One thing on a lane, drawn by its `variant`. |
| `ui.color` | `(props: ColorProps & Children) -> Element` | A labelled colour: a swatch that opens red, green and blue sliders. |
| `ui.column` | `(props: ColumnProps & Children) -> Element` | Children stacked top to bottom, close together. |
| `ui.dialog` | `(props: DialogProps & Children) -> Element` | A modal card centred over a dim backdrop; its children are its body. |
| `ui.divider` | `(props: DividerProps & Children) -> Element` | A rule between groups: horizontal, or with `vertical` a line between |
| `ui.hint` | `(props: HintProps & Children) -> Element` | A short instruction in a bubble, as a mode's tools show. |
| `ui.item` | `(props: ItemProps & Children) -> Element` | One selectable row of a list or tree. Set `key` for its identity. |
| `ui.label` | `(props: LabelProps & Children) -> Element` | Plain text, with an optional icon before it. The Mac key symbols ⌘ and |
| `ui.lane` | `(props: LaneProps & Children) -> Element` | A row of a timeline: a label at the left and its clips (its children) |
| `ui.list` | `(props: ListProps & Children) -> Element` | A bordered, scrolling box of rows (`item`s, its children), with an add |
| `ui.note` | `(props: NoteProps & Children) -> Element` | A muted line of explanation. |
| `ui.number` | `(props: NumberProps & Children) -> Element` | A labelled number box; edits send numbers to `bind`. |
| `ui.popover` | `(props: PopoverProps & Children) -> Element` | A floating card: a tool's settings, a flyout of subtools. The host |
| `ui.row` | `(props: RowProps & Children) -> Element` | Children side by side. |
| `ui.section` | `(props: SectionProps & Children) -> Element` | A titled group in a panel (Inspector, World). |
| `ui.slider` | `(props: SliderProps & Children) -> Element` | A labelled slider. Dragging sends each value as a preview, and the last |
| `ui.spacer` | `(props: SpacerProps & Children) -> Element` | Empty space that grows to fill a row, pushing what follows to its end. |
| `ui.strip` | `(props: StripProps & Children) -> Element` | A row of tools on a floating panel, or a column with `vertical`. Tools |
| `ui.text` | `(props: TextProps & Children) -> Element` | A labelled text box; edits send text to `bind`. |
| `ui.timeline` | `(props: TimelineProps & Children) -> Element` | A ruler and lanes over time, with a playhead. Its children are lanes. |
| `ui.toggle` | `(props: ToggleProps & Children) -> Element` | A labelled on / off switch. |
| `ui.tool` | `(props: ToolProps & Children) -> Element` | A tool button: an icon, named on hover, lit when `on`, or with no icon |
| `ui.vector` | `(props: VectorProps & Children) -> Element` | A label over a row of number boxes, one per value (X, Y, Z by default). |
| `ui.element` | `(kind: string, props: {[string]: any}) -> Element` | An element of a kind by name, for a kind whose name is not a valid field. |

### Globals

| Name | Type | |
| --- | --- | --- |
| `require` | `(name: string) -> any` | A module from the plugin's `lib` folder, loaded once. |

### `UiCtx`

| Name | Type | |
| --- | --- | --- |
| `UiCtx.plugin` | `string` | The plugin's id. |
| `UiCtx.params` | `{[string]: {[string]: any}}` | Every tool setting's value now, by tool and setting. |
| `UiCtx.icons` | `{[string]: string}` | Each tool's icon name, by tool. |
| `UiCtx.open` | `string?` | The tool whose flyout is open. |
| `UiCtx.active` | `string?` | The plugin's tool picked as the active tool (`pick:<tool>`). |
| `UiCtx.selected` | `Entity?` | The selected entity. |
| `UiCtx.world` | `World` | The map's world settings, with any preset the map has not changed filled in (the air and sun of its planet). `world.<path>` binds set them. |
| `UiCtx.sunlit` | `boolean` | Whether the map has a sun (a directional light). |
| `UiCtx.inspector` | `any` | What the Inspector shows: `state` (`none`, `one`, `many`, `draft`) and its groups (see `crates/mapper_desktop/src/editor_ui.rs`). |
| `UiCtx.assets` | `{ search: string, files: { string }, saved: boolean }` | The Assets tab: the search typed, the project's model files matching it, and whether the map is saved in a project. |
| `UiCtx.scene` | `any` | The Scene outline (the editor's own): `groups` (sorted; `name`, `open`, `selected` when every member is, `objects`) and ungrouped `objects`, each `{ id, name, hidden, selected, group, open, cuts }`. |
| `UiCtx.settings` | `any` | The Settings dialog while it is open (the editor's own): its page, the project's name and folder, and the installed plugins. |
| `UiCtx.header` | `any` | The title bar (the editor's own): the project title, its menus and the people editing. |
| `UiCtx.footer` | `{ hint: string, brush: string, status: string }` | The status bar (the editor's own): the camera hint, the brush being drawn and the latest status. |
| `UiCtx.viewbar` | `any` | The bar at the viewport's top right (the editor's own): snapping and shading. |
| `UiCtx.tools` | `any` | The tool row (the editor's own): the object tools; also the chosen tool's options. |
| `UiCtx.options` | `any` | The row under the tools (the editor's own): as `tools`, for the chosen tool's options. |
| `UiCtx.people` | `any` | Under the Inspector (the editor's own): the people editing and their suggested edits. |
| `UiCtx.tabs` | `{ tab: string, plugins: {{ id: string, name: string, icon: string }} }` | The sidebar's tab column (the editor's own): the open tab, and a tab per plugin with world sections. |
| `UiCtx.flags` | `{[string]: boolean}` | The UI's own flags that are on (`toggle:<flag>` flips one): a group that is open. |
| `UiCtx.setting` | `(bind: string) -> Element` | The usual control of a tool setting, by bind (`<tool>.<param>`). |

### Types

| Type | Luau | |
| --- | --- | --- |
| `Vec2` | `{number}` | A plan point `[x, z]` in meters. |
| `Vec3` | `{number}` | A point `[x, y, z]` in meters, Y up. |
| `Ring` | `{Vec2}` | A closed outline of plan points. |
| `Element` | `{ type: string, key: string?, children: {Element}?, [string]: any }` | Described UI: a kind, its props and its children. |
| `Children` | `{ [number]: (Element \| {Element} \| false)? }` | An element's list part: its children. `nil` and `false` are skipped; a list counts as its items. |
| `Made` | `Element \| {Element} \| nil` | What a place's function returns. |
| `UiScript` | `{ toolbar: ((ctx: UiCtx) -> Made)?, inspector: ((entity: Entity, ctx: UiCtx) -> Made)?, world: ((ctx: UiCtx) -> Made)?, assets: ((ctx: UiCtx) -> Made)?, menus: { file: ((ctx: UiCtx) -> Made)?, view: ((ctx: UiCtx) -> Made)? }? }` | What a `ui` script returns: a function per place. Annotate it (`local places: UiScript = {...}`) to have it checked. |
| `Entity` | from the JSON schema |  See `describe_op`. |
| `World` | from the JSON schema | Map-wide settings. Colors are sRGB in 0..=1. See `describe_op`. |
| `AvatarProps` | from the JSON schema | A person's round badge: initials on a colour picked by `seed`, ringed See `describe_op`. |
| `ButtonProps` | from the JSON schema | A button that sends its `action`. With `menu`, it opens its children See `describe_op`. |
| `ChoiceProps` | from the JSON schema | A labelled choice among `options`, picked from a list under it. See `describe_op`. |
| `ClipProps` | from the JSON schema | One thing on a lane, drawn by its `variant`. See `describe_op`. |
| `ColorProps` | from the JSON schema | A labelled colour: a swatch that opens red, green and blue sliders. See `describe_op`. |
| `ColumnProps` | from the JSON schema | Children stacked top to bottom, close together. See `describe_op`. |
| `DialogProps` | from the JSON schema | A modal card centred over a dim backdrop; its children are its body. See `describe_op`. |
| `DividerProps` | from the JSON schema | A rule between groups: horizontal, or with `vertical` a line between See `describe_op`. |
| `HintProps` | from the JSON schema | A short instruction in a bubble, as a mode's tools show. See `describe_op`. |
| `ItemProps` | from the JSON schema | One selectable row of a list or tree. Set `key` for its identity. See `describe_op`. |
| `LabelProps` | from the JSON schema | Plain text, with an optional icon before it. The Mac key symbols ⌘ and See `describe_op`. |
| `LaneProps` | from the JSON schema | A row of a timeline: a label at the left and its clips (its children) See `describe_op`. |
| `ListProps` | from the JSON schema | A bordered, scrolling box of rows (`item`s, its children), with an add See `describe_op`. |
| `NoteProps` | from the JSON schema | A muted line of explanation. See `describe_op`. |
| `NumberProps` | from the JSON schema | A labelled number box; edits send numbers to `bind`. See `describe_op`. |
| `PopoverProps` | from the JSON schema | A floating card: a tool's settings, a flyout of subtools. The host See `describe_op`. |
| `RowProps` | from the JSON schema | Children side by side. See `describe_op`. |
| `SectionProps` | from the JSON schema | A titled group in a panel (Inspector, World). See `describe_op`. |
| `SliderProps` | from the JSON schema | A labelled slider. Dragging sends each value as a preview, and the last See `describe_op`. |
| `SpacerProps` | from the JSON schema | Empty space that grows to fill a row, pushing what follows to its end. See `describe_op`. |
| `StripProps` | from the JSON schema | A row of tools on a floating panel, or a column with `vertical`. Tools See `describe_op`. |
| `TextProps` | from the JSON schema | A labelled text box; edits send text to `bind`. See `describe_op`. |
| `TimelineProps` | from the JSON schema | A ruler and lanes over time, with a playhead. Its children are lanes. See `describe_op`. |
| `ToggleProps` | from the JSON schema | A labelled on / off switch. See `describe_op`. |
| `ToolProps` | from the JSON schema | A tool button: an icon, named on hover, lit when `on`, or with no icon See `describe_op`. |
| `VectorProps` | from the JSON schema | A label over a row of number boxes, one per value (X, Y, Z by default). See `describe_op`. |

## Elements

Each `ui.<kind>{...}` takes these fields; its list part is its children.

### `avatar`

A person's round badge: initials on a colour picked by `seed`, ringed in the accent when `on` (being followed, say).

| Field | Type | |
| --- | --- | --- |
| `action`? | `string?` | Sent when the avatar is clicked; not a button if missing. |
| `initials` | `string` | Shown upper-cased: one or two letters. |
| `label`? | `string?` | The person's name, shown on hover. |
| `on`? | `boolean` | Ringed in the accent colour. |
| `seed`? | `number` | Picks the avatar's colour from a fixed palette of five (`seed % 5`), so one person keeps one colour. A whole number. |

### `button`

A button that sends its `action`. With `menu`, it opens its children (menu buttons, usually) below it instead, and a choice among them closes the menu. The Mac key symbols ⌘ and ⇧ in its label and shortcut are drawn as icons.

| Field | Type | |
| --- | --- | --- |
| `action`? | `string` |  |
| `checked`? | `boolean?` | A check mark at the right end when true: the selected entry of a menu. None when false or missing. |
| `icon`? | `string?` | A kit icon name ([`crate::Icon::named`]); with no label, an icon button. |
| `label`? | `string` |  |
| `menu`? | `boolean` |  |
| `on`? | `boolean` | Drawn pressed: a mode or a panel that is open. |
| `shortcut`? | `string?` | Faint key text at the right end ("⇧⌘E"), as a menu entry shows. |
| `tip`? | `string?` | What the button is named on hover; an icon button's label if missing. |
| `variant`? | `ButtonVariant` |  |

### `choice`

A labelled choice among `options`, picked from a list under it.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `labels`? | `{string}?` | What each option shows, in the same order; the options themselves where missing. |
| `options` | `{string}` |  |
| `tip`? | `string?` | What the setting does, on hover. |
| `value` | `string` |  |

### `clip`

One thing on a lane, drawn by its `variant`.

| Field | Type | |
| --- | --- | --- |
| `action`? | `string?` | Sent when it is pressed. |
| `anchor`? | `number?` | The frame it hangs off, drawn as a thin link to its start. |
| `drag`? | `string?` | The bind that gets `{start, end}` (whole frames) while it is dragged along its lane (a preview) and when it is let go (a change). Without it the clip stays put. |
| `edges`? | `boolean` | A span's ends can be dragged to change `start` or `end` (with `drag`). |
| `end`? | `number?` | Where a span or graph ends, in frames. |
| `label`? | `string` | A span's text, clipped to its length. |
| `max`? | `number?` | The value at a graph's top; the points' highest when missing. |
| `min`? | `number?` | The value at a graph's bottom; the points' lowest when missing. |
| `points`? | `{{number}}` | A graph's points, `[frame, value]`, in frame order. |
| `selected`? | `boolean` | Drawn selected: outlined in the accent. |
| `start`? | `number` | Where it starts (or stands, for a key or tick), in frames. |
| `state`? | `ClipState?` | How sure its place is; missing for known. |
| `tip`? | `string?` | What it is named on hover. |
| `variant`? | `ClipVariant` |  |

### `color`

A labelled colour: a swatch that opens red, green and blue sliders. Values are sRGB, 0 to 1. Dragging previews; letting go changes.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `value` | `{number}` |  |

### `column`

Children stacked top to bottom, close together.

`{[string]: any}`

### `dialog`

A modal card centred over a dim backdrop; its children are its body. Clicking the backdrop, the × or pressing Escape sends `close`.

| Field | Type | |
| --- | --- | --- |
| `ask`? | `DialogAsk?` |  |
| `close` | `string` |  |
| `pages`? | `{DialogPage}` | Page buttons down the left; none leaves the body the whole width. |
| `primary`? | `DialogAction?` | The main button, bottom right. |
| `secondary`? | `{DialogAction}` | Buttons bottom left; more than one go in a "More" menu. |
| `title` | `string` |  |

### `divider`

A rule between groups: horizontal, or with `vertical` a line between the items of a row.

| Field | Type | |
| --- | --- | --- |
| `vertical`? | `boolean` |  |

### `hint`

A short instruction in a bubble, as a mode's tools show.

| Field | Type | |
| --- | --- | --- |
| `text` | `string` |  |

### `item`

One selectable row of a list or tree. Set `key` for its identity.

| Field | Type | |
| --- | --- | --- |
| `action`? | `string` | Sent when the row is clicked. |
| `check`? | `boolean?` | A checkbox before the label, ticked when true. |
| `check_action`? | `string?` | Sent when the checkbox is clicked. |
| `depth`? | `number` | The indent level, 12 px each. |
| `drag`? | `string?` | The row can be dragged; this is its payload in the `Drop` event. |
| `drop`? | `string?` | Rows dragged onto this one drop here: this names the target in the `Drop` event. |
| `end_action`? | `string?` | Sent when the end button is clicked. |
| `end_icon`? | `string?` | A small icon button at the right end (a visibility eye, say). |
| `end_label`? | `string?` | The end button's name, shown on hover. |
| `faint`? | `boolean` | The label drawn faint (a hidden object, say). |
| `fold`? | `boolean?` | A fold arrow: open (pointing down) when true, closed when false, no arrow when missing. Rows in a tree without one are indented by its width, so icons line up. |
| `fold_action`? | `string?` | Sent when the fold arrow is clicked. |
| `guide`? | `boolean` | A thin line in the left margin tying a member to its folder. |
| `icon`? | `string?` | A kit icon name ([`crate::Icon::named`]) or an image the host named in [`crate::element::ImageIcons`]. |
| `label` | `string` |  |
| `meta`? | `string?` | Faint text at the right end. |
| `selected`? | `boolean` |  |
| `tree`? | `boolean` | A row of a tree: without a fold arrow it keeps the arrow's 20 px gutter even at depth 0, so rows line up with or without arrows. (Rows with a fold, a depth or a guide are tree rows anyway.) |

### `label`

Plain text, with an optional icon before it. The Mac key symbols ⌘ and ⇧ in it are drawn as icons (such a line does not wrap).

| Field | Type | |
| --- | --- | --- |
| `icon`? | `string?` | A kit icon name ([`crate::Icon::named`]) or an image the host named in [`crate::element::ImageIcons`], drawn before the text in its tone. |
| `icon_size`? | `number?` | The icon's size in px; 16 if missing. |
| `size`? | `LabelSize` |  |
| `text` | `string` |  |
| `tone`? | `LabelTone` |  |
| `wrap`? | `boolean` | Wraps at its container's width (default); else one clipped line. |

### `lane`

A row of a timeline: a label at the left and its clips (its children) along time. Drawn on its own, it is a bare row of clips at 1 px a frame.

| Field | Type | |
| --- | --- | --- |
| `action`? | `string?` | Sent when its label is clicked. |
| `icon`? | `string?` | A kit icon name ([`crate::Icon::named`]) before the label. |
| `label`? | `string` | The name at the lane's left. |
| `selected`? | `boolean` | Drawn as the selected lane: its label lit. |

### `list`

A bordered, scrolling box of rows (`item`s, its children), with an add and a remove button under it when `add` is given.

| Field | Type | |
| --- | --- | --- |
| `add`? | `string?` | The action of the + button in a bar under the rows; no bar if missing. |
| `drop`? | `string?` | Rows dragged onto the space around the rows drop here: this names the target in the `Drop` event. |
| `empty`? | `string?` | Shown when there are no rows. |
| `frame`? | `boolean` | Drawn in a bordered box (default); false sets the rows straight in the panel, with no border or background. |
| `max_height`? | `number?` | The rows scroll past this height (px); none grows with them. |
| `remove`? | `string?` | The action of the − button beside +; drawn disabled if missing. |

### `note`

A muted line of explanation.

| Field | Type | |
| --- | --- | --- |
| `text` | `string` |  |

### `number`

A labelled number box; edits send numbers to `bind`.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `commit`? | `Commit` |  |
| `label` | `string` |  |
| `max`? | `number?` |  |
| `min`? | `number?` |  |
| `tip`? | `string?` | What the setting does, on hover. |
| `unit`? | `string?` | Shown after the label: "m", "°". |
| `value` | `number` |  |

### `popover`

A floating card: a tool's settings, a flyout of subtools. The host places it; its children are its body.

| Field | Type | |
| --- | --- | --- |
| `icon`? | `string?` | A kit icon name ([`crate::Icon::named`]). |
| `title`? | `string?` |  |

### `row`

Children side by side.

`{[string]: any}`

### `section`

A titled group in a panel (Inspector, World).

| Field | Type | |
| --- | --- | --- |
| `action`? | `string?` | Sent when the heading of a folding section is clicked. |
| `fold`? | `boolean?` | A fold arrow before the title: open (body shown) when true, closed (body hidden) when false, no arrow when missing. |
| `meta`? | `string?` | Short text at the heading's right: a count, a unit. |
| `title` | `string` |  |

### `slider`

A labelled slider. Dragging sends each value as a preview, and the last one, when let go, as the change.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `max` | `number` |  |
| `min` | `number` |  |
| `readout`? | `string?` | What the value reads as ("Noon", "45°"); the number if missing. |
| `step`? | `number?` | The step values snap to; 1 if missing. |
| `value` | `number` |  |

### `spacer`

Empty space that grows to fill a row, pushing what follows to its end.

`{[string]: any}`

### `strip`

A row of tools on a floating panel, or a column with `vertical`. Tools are named by their tooltips; a strip has no label.

| Field | Type | |
| --- | --- | --- |
| `vertical`? | `boolean` | A column of tools rather than a row. |

### `text`

A labelled text box; edits send text to `bind`.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `commit`? | `Commit` |  |
| `label` | `string` |  |
| `lines`? | `number?` | Lines of a taller box under the label, full width, that wraps the text (words of a voice line, a card); a short field beside the label when missing. |
| `tip`? | `string?` | What the setting does, on hover. |
| `value`? | `string` |  |

### `timeline`

A ruler and lanes over time, with a playhead. Its children are lanes. It fills its parent's width; `extent` frames fit across it.

| Field | Type | |
| --- | --- | --- |
| `bind`? | `string?` | The playhead's value: dragging on the ruler or an empty part of a lane sends the frame (a whole number) as a preview while dragged and as a change when let go. Without it the playhead cannot be moved. |
| `extent`? | `number?` | How many frames fit across the timeline's width; `frames` when missing. |
| `fps`? | `number` | Frames per second, for the ruler's times (m:ss); 60 when missing. |
| `frame`? | `number` | Where the playhead stands, in frames; none is drawn when negative. |
| `frames`? | `number` | The length, in frames. The playhead stays within it. |

### `toggle`

A labelled on / off switch.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `tip`? | `string?` | What the setting does, on hover. |
| `value`? | `boolean` |  |

### `tool`

A tool button: an icon, named on hover, lit when `on`, or with no icon its label as text. Its children, if any, are its flyout, shown under it, or to its right with `beside` (a tool in a column).

| Field | Type | |
| --- | --- | --- |
| `action` | `string` |  |
| `beside`? | `boolean` | Its flyout opens to its right rather than under it. |
| `icon`? | `string` | A kit icon name ([`crate::Icon::named`]) or an image the host named in [`crate::element::ImageIcons`]; empty shows the label instead. |
| `label` | `string` |  |
| `menu`? | `boolean` | Marks a tool that opens a flyout (a small corner triangle). |
| `on`? | `boolean` |  |

### `vector`

A label over a row of number boxes, one per value (X, Y, Z by default). Each box sends its own number to `<bind>.<index>`.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `commit`? | `Commit` |  |
| `factor`? | `number?` | Values are shown multiplied by this and sent divided by it (57.2958 shows radians as degrees). |
| `label` | `string` |  |
| `labels`? | `{string}?` | A short name per box ("U", "V"); coloured X, Y, Z, W if missing. |
| `max`? | `number?` |  |
| `min`? | `number?` |  |
| `value` | `{number}` |  |

