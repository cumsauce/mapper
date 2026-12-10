# Plugins and projects

A plugin is a folder of Luau tools. It is **installed** once for you, then
**enabled** in each project that uses it. A project only records plugin ids, so
opening someone's project never brings code with it. The format may still
change.

## Layout

```
houses/
  plugin.json     what it is and what its tools ask for
  terrace.luau    one script per tool
  ui.luau         optional: where the tools appear, as described UI
  lib/            optional modules, loaded with require("name")
  roads.json      optional data file (any top-level *.json but plugin.json): an
                  object a plugin's natives read; the city plugin's road presets
```

Any top-level `.json` file of a plugin in use is plugin data. Core merges
the files of the same name across the plugins in use, key by key (the earlier
plugin wins, as it does for ops and kinds), and Luau reads them with
`plugin.data(name)`.

A project that enables the plugin can use road presets (the `roads.json` data
file: name to the fields that differ from the default) by name in `road` and
`road_route` (`"preset":"lane"`); they come before the built-in ones. The
built-in presets are the same kind of data, in `builtin/city/lib/road/presets.luau`.

See [examples/plugins/houses](../examples/plugins/houses). One plugin can hold
many tools, which is how to ship a pack.

## plugin.json

Every field, with its type, is in the [plugin.json reference](reference/plugin-json.md),
generated from the source. In short:

| Field | Meaning |
| --- | --- |
| `id` | Lowercase letters, digits, `-`, `_`, `.`. Projects record this. |
| `name`, `version`, `about` | Shown to people and agents. |
| `icon` | Optional PNG or SVG file in the plugin folder (up to 256 KB), shown in Settings → Plugins in the list and the detail header. A missing or unreadable file shows a generic glyph. SVG text is not drawn. |
| `api` | The registration format, `1`. Leave it out for the current one. |
| `tools[]` | The plugin's actions: `id`, `name`, `about`, `script` (a `.luau` file), `params`, `place` and `icon`: an editor icon's name (`house`, `route`, `block`, `pin`, …) or a PNG or SVG file in the plugin, shown on the tool's button. `entity` is not a tool id. |
| `ui` | Optional `.luau` file that places the tools in the editor; see [ui scripts](#ui-scripts). It replaces `contributes` and `place`. |
| `contributes` | Where the editor offers the tools, as data; see below. |
| `place` | Shorthand for a tool that `contributes` does not name: `toolbar`, `inspector`, `world` (default) or `menu` (File). A button runs the tool with its parameters' defaults as one undoable edit; use `shape_map` to choose settings. |
| `params[]` | `id`, `type`, `label`, `default`, and `min`/`max` or `options`. |
| `generators[]` | Entity kinds built by Luau, with `kind_docs`, `validate` and `exports`; see [generators](generators.md). A kind's `kind_docs` schema also gives it an Inspector section with no UI of its own: numbers, booleans, `enum` strings, other strings and fixed-length lists of 2–4 numbers are edited in place, a nested object is a group one level deep, and anything else shows its size. `title` names a field (else its name), `description` is its tooltip, and a field left out shows its `default` and is added when set. |
| `ops[]` | Shaping ops: `id` (the `op` name, not a core one), `script` (returns `function(args)`), `about`, and `params_schema`, a JSON Schema object for the arguments. |

## contributes

Tools are actions; `contributes` says where they appear. Every name is a tool
`id` of the same plugin, and everything goes away when a project stops using
the plugin. Nothing in it runs Luau until someone uses a button.

```json
"contributes": {
  "toolbar":   [{ "tool": "terrace", "subtools": ["detached"], "fields": ["count", "width"] }],
  "strips":    [{ "id": "houses", "name": "Build houses", "tools": ["terrace", "detached"], "pick": true }],
  "inspector": [{ "id": "houses", "title": "Houses", "applies_to": ["building"],
                 "fields": [{ "tool": "detached" }], "tools": ["detached"],
                 "bound": [{ "path": "facade.floors", "label": "Floors", "type": "integer", "min": 1 }] }],
  "world":     [{ "id": "districts", "title": "Districts", "tools": ["fill"] }],
  "menus":     [{ "menu": "file", "label": "Add a terrace…", "tool": "terrace" }]
}
```

| Key | Result |
| --- | --- |
| `toolbar[]` | One button in the tool row (at the viewport's top left, after the editor's own tools) per entry. With `subtools` (one level) or `fields` (setting ids of the tool), the button opens a flyout with the tool, its subtools and a control for each field. |
| `strips[]` | A strip of buttons of its own in the tool row (its `name` is not shown: every tool is named by its tooltip). A button runs its tool; in a strip with `"pick": true` it picks its tool as the active tool instead, beside the editor's own (move, brush, add entity). There are no modes: the active tool decides what the view does. A click on the ground runs a picked tool with its first `point` setting there, and a drag runs it with the first at the press and the second `point` setting (if any) at the release; a tool with no `point` setting just runs on a click. Other settings come from the controls. Picking it again, picking another tool, or disabling the plugin puts it down. |
| `inspector[]`, `world[]` | A titled section in the Inspector, or in the plugin's own sidebar tab (an icon after the Scene, Assets and World tabs, named on hover): controls for `fields`, then a button per tool in `tools`. `applies_to` lists entity kinds (Inspector; empty means any selection). |
| `bound[]` | Inspector only: a control that edits the selected entity itself: `path` (dotted, inside the entity's `kind`, such as `facade.floors`), `label`, `type`, and `min`/`max`/`options`. A text value is kept on Enter or when you leave the field; each change is one undoable edit, checked like any entity write. |
| `fields[]` | `{ "tool", "param" }`: a control for that setting of the tool (all of its settings if `param` is left out). A boolean toggles, a choice steps through its options, anything else is a text field kept as you type, whenever it is valid (a point is `x, z`). Values last until the editor closes, and every run of the tool, from any button or menu, uses them; settings never set use their defaults. |
| `menus[]` | An entry in the `file` or `view` menu. |

A tool whose settings no section or flyout shows runs with its defaults.

A `toolbar` place's strips join the tool row; anything else it returns (a
hint, a strip of options) goes in the row under it, beside the editor's own
tool options.

## ui scripts

`contributes` covers the usual layouts. A `ui` script describes them in
Luau instead, with the functions of the editor's own UI kit, so a plugin can
show what depends on its settings or the selection. It returns a function
per place; each returns described UI, an element or a list of them (or
`nil`):

```lua
return {
  toolbar = function(ctx)
    local open = ctx.open == "terrace"
    return ui.strip{
      ui.tool{ icon = ctx.icons.terrace, label = "Terrace", action = "open:terrace",
        on = open, menu = true,
        open and ui.popover{ title = "Terrace",
          ctx.setting("terrace.count"),
          ui.button{ label = "Run", action = "run:terrace" } } } }
  end,
  inspector = function(entity, ctx) ... end,  -- the selection, as a map holds it
  world = function(ctx) ... end,
  assets = function(ctx) ... end,             -- the Assets tab
  menus = { file = function(ctx) return { ui.button{ label = "Add…", action = "run:terrace" } } end },
}
```

`ui.<kind>{ ... }` makes an element: named fields are its properties and the
list part its children (`nil` and `false` are skipped, and a list counts as
its items). Every kind and its fields, and `ctx`, are in the
[UI reference](reference/ui.md), generated from the source. With
[`types/ui.d.luau`](../types/ui.d.luau) an editor or type checker catches a
misspelled field: annotate the table (`local places: UiScript = {...}`), as
the houses example does.

| Strings | Meaning |
| --- | --- |
| `run:<tool>` | An action that runs the tool with its settings. |
| `open:<tool>` | Opens or closes the tool's flyout (`ctx.open`); a `tool`'s children are its flyout. |
| `pick:<tool>` | Picks the tool as the active tool (`ctx.active`); a click on the ground then runs it, as for a `pick` strip. Picking it again puts it down. |
| `<tool>.<param>` | A bind to a tool setting, kept for the tool's next run. `ctx.setting("<tool>.<param>")` is that setting's usual control. |
| `entity.<path>` | A bind to a value in the selected entity's `kind`, set as one undoable edit. Give number and text fields `commit = "enter"` so each is one edit. |
| `world.<path>` | A bind to a world setting (`atmosphere.sun.orbit_deg`). A `slider` or `color` previews while dragged and is kept, as one undoable edit, when let go. Editing one value of a planet's preset keeps the rest. |
| `toggle:<flag>` | Flips one of the UI's own flags (`ctx.flags`): a group that is open. |
| `world:atmosphere:<planet>`, `world:no_atmosphere`, `world:sun` | Add or remove the sky, or add a sun. |

`ctx` holds `plugin`, `params` (every setting's value, by tool),
`icons` (each tool's icon, by tool), `open`, `active` (this plugin's
only), `selected`, `world` (the world settings, presets filled in),
`sunlit`, `flags`, `inspector` and `assets`. Tools placed with `place: "assets"` and `contributes.assets`
sections appear in the Assets tab.

The editor's own panels are scripts of this kind, in
[`crates/mapper_desktop/src/ui/`](../crates/mapper_desktop/src/ui/). `editor.luau`
requires one module per panel: `scene` (the Scene outline and the sidebar
tabs), `world` (World tab), `inspector`, `assets` (Assets tab), `settings` (the
Settings dialog), `header` and `footer` (the bars). `world.luau` is a good
example of sliders, colours, dropdowns and a group that opens;
`inspector.luau` of `vector` rows (`factor` shows radians as degrees). Their
own binds and `editor:` actions are listed in `crates/mapper_desktop/src/editor_ui.rs`.

`scene`, `settings`, `header` and `footer` are editor-only places: their
data is `ctx.scene`, `ctx.settings`, `ctx.header` and `ctx.footer`, and a
plugin cannot add to them. Lists are `list` rows of `item`s (with `fold`,
`check`, `end_icon`, `drag` and `drop`), with `label`, `spacer` and `dialog`
(a modal card) for the rest; see the [UI reference](reference/ui.md).

The editor calls these functions when it redraws, never per frame, in a
sandbox with `require` (the plugin's `lib`) and a limit of 250 ms per call;
they cannot change the map. The sandbox is loaded once and kept, and a call
whose arguments are the same as last time is not run again: its result is
kept. So a function must depend only on its arguments and keep no state of
its own between calls. A function that fails or returns something that
is not an element shows its error in place. See
[examples/plugins/houses/ui.luau](../examples/plugins/houses/ui.luau).

## Preinstalled plugins

Plugins that ship inside Mapper (`builtin/`, such as `city`) are plugins like
any other, only preinstalled: the same manifest, files and layout, read
through the same registry (`src/plugin/registry.rs`). The differences are
only these: they are on in every project until it turns one off (the
project file's `disabled` list; installed ones are off until its `plugins`
list turns them on), they update with Mapper, and they cannot be removed.
Settings → Plugins lists them as "preinstalled", with a checkbox like the
rest, and `list_plugins` marks them `preinstalled: true`. No installed
plugin may take a preinstalled one's id (`install` refuses it). Their files
are embedded in the app, all but `tests/`.

The plugins a project uses give every op, hook, report, generator, kind,
export and data file, in order: preinstalled first, then installed. Where two
give the same op, kind, report or data key, the earlier one's is used; a kind
an earlier plugin builds is not built by a later one. While a map is open,
its project's plugins are the ones in use (they are set before the map is
read, so its kinds are checked by them); opening, saving elsewhere and
changing the project's plugins update them, and the editor redraws. Each
edit, report and tool runs with the plugins of its own map's project.

Parameter types are `number`, `integer`, `boolean`, `string`, `choice` (needs
`options`) and `point` (`[x, z]`). Every parameter has a default. The script
reads checked values from `args`; unknown or out-of-range ones are refused.

## Ops

A plugin can also add shaping ops. `{"op": "<id>", ...}` in `shape_map` (or a
script's `map.shape`) runs the op's script, in a project that enables the
plugin, like a core op: what it changes through `map` is ordinary edits, and
no run is recorded. The script returns `function(args)`; `args` are the op's
fields, checked against `params_schema` (`type`, `properties`, `required`,
`items`, `enum`, `minimum`/`maximum`, `minItems`/`maxItems`,
`additionalProperties: false`). A `seed` field seeds `math.random`. Raise a
plain error with `error(text, 0)`. The built-in `city` plugin's ops (`road`,
`city_fill` and the rest, in `builtin/city/ops`) are written this way.

## Hooks

`plugin.json` may name scripts that run after core edits, so a plugin can tidy
what they leave behind:

```json
"hooks": { "deleted": "hooks/deleted.luau" }
```

`deleted` returns `function(deleted: {Entity}, group: string?) -> {ShapeOp}?`.
It runs after every `delete` op (also one a script or plugin op asks for with
`map.shape`), once per plugin in use that declares it, preinstalled ones first. `deleted` holds the removed entities as they were,
`group` the op's `group` (nil if it gave none). It runs in the plugin op
sandbox (`map.*`, `require` of the plugin's `lib`), and its edits and the ops
it returns belong to the same change. Deletes made while a hook runs run no
hooks. The city plugin's hook rejoins a road that a deleted group's
cul-de-sacs had split.

## Tests

A plugin's `tests/` folder holds `.luau` files, each returning a table of
named test functions. Every test runs on a fresh, empty map in the op
sandbox (`map.*` including `map.shape`, `generated.*`, `require` of the
plugin's `lib`) and passes unless it raises an error; a failure names its
file and line. Shared helpers go in `tests/lib/` and load as
`require("test/<name>")`. `generated.meshes{entity, material, far, uvs}`
gives the drawn triangles, `generated.entities(kind)` what the
generators made, `generated.surfaces` samples procedural materials,
`generated.export_error()` says whether the map would export,
`plugin.report(id)` runs a report and `plugin.check(kind)` validates a
kind, so a test can check what its kinds build. Files run side by side;
a file's tests run in order. The built-in
preinstalled plugins' tests run with `cargo test -p mapper --lib preinstalled_plugin_tests`
(`MAPPER_TEST=text` runs those whose `file/name` contains it).

## Writing a tool

`run` is the name of the run being made. Build the IDs and group of what you
make from it, so that two runs never collide. What the run made before is
already cleared when the script starts. `selection` lists the IDs the person
had selected when they ran the tool (over MCP, the op's `selection` field),
so an Inspector tool can act on what it was run from.

The script API and limits are in [the scripting guide](scripting.md). `require`
reaches only the plugin's own `lib` folder.

In the app, Settings → Plugins installs from a folder (+) or a zip (More). While developing, install again after each change; it replaces the old copy.
Only `plugin.json` and `.luau` files are copied (4 MB in all).

## Using plugins over MCP

1. `manage_plugins` with `action: "install"` and an absolute `path` to a plugin folder or a `.zip` of one (`plugin.json` at its top or in one folder; only it and `.luau` files are read).
2. `manage_plugins` with `action: "enable"` and the `id`. The map must be saved.
3. `list_plugins` shows tools, parameters and what is enabled.
4. Run one with `shape_map`:

```json
{"op":"plugin","plugin":"houses","tool":"terrace","args":{"count":5},"seed":1}
```

The result is ordinary entities in one undoable edit.

## Runs

The map remembers each run as a `plugin_run` entity named `terrace-1` and so on
(or the `run` you give): the plugin, tool, settings, seed and what it made. It
holds no code, and nothing re-runs by itself.

- Update it. Settings you leave out are kept:
  `{"op":"plugin","run":"terrace-1","args":{"count":6}}`
- Delete what it made: `{"op":"plugin_remove","run":"terrace-1"}`
- Keep the objects and forget the run:
  `{"op":"plugin_detach","run":"terrace-1"}`

In the editor, selecting something a run made (or the run) shows a Run section in the Inspector with its
settings and Update, Detach and Remove buttons (an Overwrite button appears
after a refusal).

Update and remove refuse if something the run made was changed or deleted by
hand, and name it. Pass `overwrite: true` to replace it anyway. Only objects the
tool **created** belong to the run; changes it made to things that already
existed (such as leveling terrain) are not taken back.

## Where things live

- Installed plugins: `friendslop/mapper/plugins/<id>/` in the user's data folder
  (`~/Library/Application Support` on macOS, `~/.local/share` elsewhere, or
  `FRIENDSLOP_DATA_DIR`).
- Removed plugins wait in `.removed/` beside them until replaced; Settings
  offers Undo right after a removal (no confirmation is asked).
- Project settings: `mapper.project.json`. A map belongs to the nearest folder
  at or above it that has one; otherwise enabling a plugin creates it beside
  the map.

```json
{ "name": "The Old Mill", "plugins": ["houses"] }
```

An agent that joined a map shared from another machine cannot manage that
host's project.
