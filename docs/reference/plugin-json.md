# plugin.json reference

<!-- Generated from Mapper's source (src/api); do not edit. Regenerate with `MAPPER_BLESS=1 cargo test reference`. -->

Every field of a plugin's manifest. Types are written as Luau types: `{T}` is a list, `T?` may be left out. See [the plugins guide](../plugins.md) for how the parts fit.

## `Manifest`

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` |  |
| `api`? | `number` | The registration format (`contributes`) the plugin is written for. |
| `contributes`? | `Contributes` | Where the editor offers the tools: buttons, strips, sections, menus. |
| `depends`? | `{string}` | Plugins this one needs in use: their modules are `require("@id/...")` and their kinds and ops are there. A project cannot turn one off while a plugin in use depends on it. |
| `generators`? | `{GeneratorDecl}` | Scripts that build the entity kinds this plugin defines. |
| `hooks`? | `Hooks` | Scripts run after core edits, so the plugin can tidy what they leave. |
| `icon`? | `string?` | A PNG or SVG file in the plugin folder, shown in Settings. |
| `id` | `string` | Names the install folder and is what projects record. |
| `kind_data`? | `{string}` | Data files (`keep_clear.json`) whose keys are entity kinds that other plugins define. A key no plugin in use defines is reported as a problem, as the file would otherwise do nothing without a word. |
| `name` | `string` |  |
| `ops`? | `{OpDecl}` | Shaping ops this plugin adds, run with `shape_map` like core ones. |
| `reports`? | `{ReportDecl}` | Read-only reports on the map in this plugin's terms, run with `plugin_report`. |
| `schema`? | `number` | The version of the data its kinds store. When a map was last saved with an older one, the `migrate` hook brings its entities up to date as the map opens. |
| `tools`? | `{Tool}` |  |
| `ui`? | `string?` | A `.luau` file returning the plugin's UI instead: a function per place (toolbar, inspector, world, menus) that returns described UI (see the plugins guide). It runs only in the editor window, when the editor redraws. |
| `version` | `string` |  |

## `Bound`

A control for one value of the selected entity's `kind`.

| Field | Type | |
| --- | --- | --- |
| `label` | `string` |  |
| `max`? | `number?` |  |
| `min`? | `number?` |  |
| `options`? | `{string}` |  |
| `path` | `string` | Where the value is in the kind: `facade.floors`. |
| `type` | `ParamKind` |  |

## `Contributes`

Where a plugin puts its tools in the editor. Each entry names tools of the manifest by id; a tool's own `place` is a shorthand for one entry here. Everything is data, so nothing runs until a person uses it, and it all goes away when the project stops using the plugin.

| Field | Type | |
| --- | --- | --- |
| `assets`? | `{Section}` | Sections of the Assets tab. |
| `inspector`? | `{Section}` | Sections of the Inspector, for selections of some kinds. |
| `menus`? | `{MenuItem}` | Entries in the menus. |
| `strips`? | `{Strip}` | Named groups of tools, each its own strip in the tool column. |
| `toolbar`? | `{ToolbarEntry}` | Buttons in the tool column. |
| `world`? | `{Section}` | Sections of the World tab. |

## `ExportDecl`

A file of generated data that export writes beside the map.

| Field | Type | |
| --- | --- | --- |
| `data` | `{string}` | The results it holds, each a key of the JSON object written. A missing one is an empty list. Nothing is written when the first is empty. |
| `file` | `string` | The file's name after the map's: `lanes.json` becomes `city.lanes.json`. |

## `Far`

The distant level of detail of what a kind builds. Export draws it past `from_m` meters from the middle of what one entity builds: the patches its generator emitted with detail `far`, and the rest but `near` ones, simplified.

| Field | Type | |
| --- | --- | --- |
| `error_m` | `number` | How far, in meters, a corner may move from the surface it was on. |
| `from_m` | `number` | Distance, in meters, from which the simpler level is drawn. |
| `smallest_m`? | `number` | Pieces whose bounding box is smaller across than this are left out. |

## `FieldRef`

One setting of a tool shown as a control; with no `param`, all of the tool's settings.

| Field | Type | |
| --- | --- | --- |
| `param`? | `string?` |  |
| `tool` | `string` |  |

## `GeneratorDecl`

A script that builds entities of some kinds; see `docs/generators.md`.

| Field | Type | |
| --- | --- | --- |
| `exports`? | `{ExportDecl}` | Files export writes from the named results the generator publishes with `ctx.out.data`. |
| `kind_docs`? | `{[string]: KindDoc}` | What each kind is, for `describe_op`, checks and export. |
| `kinds` | `{string}` | The `type` values it builds. |
| `per_entity`? | `boolean` | Each entity builds on its own, so it runs (and is cached) per entity. |
| `script` | `string` | A `.luau` file in the plugin folder returning `function(ctx)`. |
| `shards`? | `boolean` | The script splits its work: it runs [`crate::generate::SHARDS`] times side by side, `ctx.shard()` giving each run its `index, count`, and their outputs are joined in shard order and cached as one. |
| `validate`? | `string?` | A `.luau` file returning `function(kind, data)`, which returns what is wrong with an entity's data or nil. It runs after the kind's schema, for what a schema cannot say, sandboxed and with no map access. |

## `Hooks`

A plugin's hooks: `.luau` files in its folder, run in the op sandbox.

| Field | Type | |
| --- | --- | --- |
| `deleted`? | `string?` | Returns `function(deleted: {Entity}, group: string?) -> {ShapeOp}?`, run after every `delete` op with the entities it removed (as they were) and the group it was given. The ops it returns, and its own map edits, belong to the same change. |
| `migrate`? | `string?` | Returns `function(entity: Entity, from: number) -> Entity?`, run on each entity of the plugin's kinds in a map saved with schema `from` older than the plugin's: it returns the entity as this schema stores it, or nil to keep it. |

## `KindDoc`

What a plugin says about one of its entity kinds.

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` | What it is and how to use it, for `describe_op`. |
| `example`? | `any` | The fields of an example entity, for `describe_op`. |
| `far`? | `Far?` | A simpler level export draws from this far away (see [`Far`]). |
| `links`? | `{string}` | Fields that name other entities by ID (a string or a list of them) whose positions are part of where this one lies, such as a road's end nodes: `ctx.near` counts them in its bounds, and a cached read of it is stale when one of them changes. |
| `schema`? | `any` | A JSON Schema object for the entity's fields (all but `type`). Every entity written is checked against it, and the `default` of each field left out is filled in when an entity is read. |
| `solid`? | `boolean` | Solid in a game without colliders of its own: export adds what it builds to the collision mesh. |
| `solid_unless`? | `{[string]: {any}}` | Field values an entity of a solid kind is not solid with: each field named, and the values of it that leave the entity out. |
| `validate`? | `string?` | A `.luau` file returning `function(data, kind)` for this kind alone, run instead of the generator's `validate`. A plugin laid out by kind has `kinds/<kind>.luau` here when the file exists. |

## `MenuItem`

An entry in a menu that runs a tool.

| Field | Type | |
| --- | --- | --- |
| `label` | `string` |  |
| `menu` | `string` | `file` or `view`. |
| `tool` | `string` |  |

## `OpDecl`

A shaping op written in Luau: `{"op": id, ...args}` runs `script`, which returns `function(args)` and edits the map through `map`.

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` | What it does, for `describe_op`. |
| `id` | `string` | The op's name, as `op` in `shape_map`. Core ops keep theirs. |
| `params_schema`? | `any` | A JSON Schema object for its arguments, used by `describe_op`, the `shape_map` schema and to check calls. |
| `script` | `string` | A `.luau` file in the plugin folder returning `function(args)`. |

## `Param`

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` | What it does, shown as the control's tooltip. |
| `default` | `any` | `null` for an `optional` setting left unset. |
| `id` | `string` |  |
| `label` | `string` |  |
| `max`? | `number?` |  |
| `min`? | `number?` |  |
| `optional`? | `boolean` | It may be unset (`null`): the tool's args then leave it out. |
| `options`? | `{string}` |  |
| `type` | `ParamKind` |  |

## `ParamKind`

`"number" \| "integer" \| "boolean" \| "string" \| "choice" \| "point"`

## `Place`

A part of the editor that can hold a plugin tool.

`"toolbar" \| "inspector" \| "world" \| "assets" \| "menu"`

## `ReportDecl`

A report written in Luau: `script` returns `function(args)`, which reads the map through `map` and the generators' results through `generated`, and returns a table.

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` | What it tells, for `describe_op`. |
| `id` | `string` | Its name, as `report` in `plugin_report`. |
| `script` | `string` | A `.luau` file in the plugin folder. |

## `Section`

A titled group of tool buttons in the Inspector or the World tab.

| Field | Type | |
| --- | --- | --- |
| `applies_to`? | `{string}` | Entity kinds this section is for (Inspector only); empty means any. |
| `bound`? | `{Bound}` | Controls that edit the selected entity itself (Inspector only), each an ordinary edit of one value in its `kind`. |
| `fields`? | `{FieldRef}` | Controls for tool settings, shown above the buttons. A tool run from anywhere in the editor uses the values set here. |
| `id` | `string` |  |
| `title` | `string` |  |
| `tools`? | `{string}` |  |

## `Strip`

| Field | Type | |
| --- | --- | --- |
| `id` | `string` |  |
| `name` | `string` |  |
| `pick`? | `boolean` | Its buttons pick their tool as the active tool, instead of running it: a click or drag in the view then runs it there. |
| `tools` | `{string}` |  |

## `Tool`

| Field | Type | |
| --- | --- | --- |
| `about`? | `string` |  |
| `defaults`? | `{[string]: any}` | For an `op` tool: what its settings start at, over the schema's own `default`s. |
| `icon`? | `string?` | Its button's icon: the name of an editor icon (`house`, `route`) or a PNG or SVG file in the plugin. |
| `id` | `string` |  |
| `name` | `string` |  |
| `op`? | `string?` | An op of this plugin the tool runs instead of a script (`city_fill`, or `city/city_fill`), as `shape_map` would with the tool's settings. Its settings are the op's `params_schema` properties (see [`params_from_schema`]), less `id` and `seed`, which the run fills. |
| `params`? | `{Param}` | Its settings. An `op` tool's come from the op; leave them out. |
| `place`? | `Place?` | Where the editor offers the tool, when `contributes` does not place it: the World tab if left out. |
| `script`? | `string?` | A `.luau` file in the plugin folder. Give `script` or `op`. |

## `ToolbarEntry`

One button in the tool column. `subtools` are tools a flyout under it offers (one level).

| Field | Type | |
| --- | --- | --- |
| `fields`? | `{string}` | Settings of the tool (by id) shown as controls in the button's flyout. |
| `subtools`? | `{string}` |  |
| `tool` | `string` |  |

