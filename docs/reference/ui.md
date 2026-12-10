# UI reference

<!-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`. -->

Described UI for plugin `ui` scripts. The [plugins guide](../plugins.md#ui-scripts) explains places, actions and binds.

## Plugin ui scripts

A plugin's `ui` script returns a function per place of the editor (`UiScript`). The editor calls them when it redraws, each in a fresh sandbox with a 250 ms limit; they describe UI and cannot change the map. `require` reaches only the plugin's `lib` folder.

Definitions for editors: [`types/ui.d.luau`](../../types/ui.d.luau).

### `ui`

| Name | Type | |
| --- | --- | --- |
| `ui.button` | `(props: ButtonProps & Children) -> Element` | A button that sends its `action`. |
| `ui.choice` | `(props: ChoiceProps & Children) -> Element` | A labelled choice among `options`; a click moves to the next one. |
| `ui.hint` | `(props: HintProps & Children) -> Element` | A short instruction in a bubble, as a mode's tools show. |
| `ui.note` | `(props: NoteProps & Children) -> Element` | A muted line of explanation. |
| `ui.number` | `(props: NumberProps & Children) -> Element` | A labelled number box; edits send numbers to `bind`. |
| `ui.popover` | `(props: PopoverProps & Children) -> Element` | A floating card: a tool's settings, a flyout of subtools. The host |
| `ui.row` | `(props: RowProps & Children) -> Element` | Children side by side. |
| `ui.section` | `(props: SectionProps & Children) -> Element` | A titled group in a panel (Inspector, World). |
| `ui.strip` | `(props: StripProps & Children) -> Element` | A named column of tools. |
| `ui.text` | `(props: TextProps & Children) -> Element` | A labelled text box; edits send text to `bind`. |
| `ui.toggle` | `(props: ToggleProps & Children) -> Element` | A labelled on / off switch. |
| `ui.tool` | `(props: ToolProps & Children) -> Element` | A tool button: an icon, named on hover, lit when `on`. Its children, if |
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
| `UiCtx.active` | `string?` | The mode tool picked. |
| `UiCtx.mode` | `string?` | The plugin's mode, while one is chosen. |
| `UiCtx.selected` | `Entity?` | The selected entity. |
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
| `UiScript` | `{ toolbar: ((ctx: UiCtx) -> Made)?, inspector: ((entity: Entity, ctx: UiCtx) -> Made)?, world: ((ctx: UiCtx) -> Made)?, menus: { file: ((ctx: UiCtx) -> Made)?, view: ((ctx: UiCtx) -> Made)? }?, modes: {{ id: string, name: string }}? }` | What a `ui` script returns: a function per place. Annotate it (`local places: UiScript = {...}`) to have it checked. |
| `Entity` | from the JSON schema |  See `describe_op`. |
| `ButtonProps` | from the JSON schema | A button that sends its `action`. See `describe_op`. |
| `ChoiceProps` | from the JSON schema | A labelled choice among `options`; a click moves to the next one. See `describe_op`. |
| `HintProps` | from the JSON schema | A short instruction in a bubble, as a mode's tools show. See `describe_op`. |
| `NoteProps` | from the JSON schema | A muted line of explanation. See `describe_op`. |
| `NumberProps` | from the JSON schema | A labelled number box; edits send numbers to `bind`. See `describe_op`. |
| `PopoverProps` | from the JSON schema | A floating card: a tool's settings, a flyout of subtools. The host See `describe_op`. |
| `RowProps` | from the JSON schema | Children side by side. See `describe_op`. |
| `SectionProps` | from the JSON schema | A titled group in a panel (Inspector, World). See `describe_op`. |
| `StripProps` | from the JSON schema | A named column of tools. See `describe_op`. |
| `TextProps` | from the JSON schema | A labelled text box; edits send text to `bind`. See `describe_op`. |
| `ToggleProps` | from the JSON schema | A labelled on / off switch. See `describe_op`. |
| `ToolProps` | from the JSON schema | A tool button: an icon, named on hover, lit when `on`. Its children, if See `describe_op`. |

## Elements

Each `ui.<kind>{...}` takes these fields; its list part is its children.

### `button`

A button that sends its `action`.

| Field | Type | |
| --- | --- | --- |
| `action` | `string` |  |
| `label` | `string` |  |
| `variant`? | `ButtonVariant` |  |

### `choice`

A labelled choice among `options`; a click moves to the next one.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `options` | `{string}` |  |
| `value` | `string` |  |

### `hint`

A short instruction in a bubble, as a mode's tools show.

| Field | Type | |
| --- | --- | --- |
| `text` | `string` |  |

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
| `meta`? | `string?` | Short text at the heading's right: a count, a unit. |
| `title` | `string` |  |

### `strip`

A named column of tools.

| Field | Type | |
| --- | --- | --- |
| `label`? | `string?` |  |

### `text`

A labelled text box; edits send text to `bind`.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `commit`? | `Commit` |  |
| `label` | `string` |  |
| `value`? | `string` |  |

### `toggle`

A labelled on / off switch.

| Field | Type | |
| --- | --- | --- |
| `bind` | `string` |  |
| `label` | `string` |  |
| `value`? | `boolean` |  |

### `tool`

A tool button: an icon, named on hover, lit when `on`. Its children, if any, are its flyout, shown to its right.

| Field | Type | |
| --- | --- | --- |
| `action` | `string` |  |
| `icon` | `string` | A kit icon name ([`crate::Icon::named`]) or an image the host named in [`crate::element::ImageIcons`]. |
| `label` | `string` |  |
| `menu`? | `boolean` | Marks a tool that opens a flyout (a small corner triangle). |
| `on`? | `boolean` |  |

