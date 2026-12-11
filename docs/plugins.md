# Plugins and projects

A plugin is a folder of Luau tools. It is **installed** once for you, then
**enabled** in each project that uses it. A project only records plugin ids, so
opening someone's project never brings code with it. The format may still
change.

## Layout

```
houses/
  plugin.json     what it is, what it depends on and what its tools ask for
  terrace.luau    one script per tool
  ui.luau         optional: where the tools appear, as described UI
  lib/            optional modules, loaded with require("name")
  kinds/          optional, one kind each: <kind>.json (schema, example, solid,
                  far, links), <kind>.md (its about), <kind>.luau (its validator)
  ops/            optional, one op each: <id>.json ({params_schema}), <id>.md
                  (its about), <id>.luau (its script)
  schemas/        optional JSON the others share through "$ref"
  art/            optional .glb models, read with assets.mesh("@houses/art/x.glb"),
                  for a plugin that ships its own; Mapper's own stand-ins are
                  boxes (see [Structuring plugins](#structuring-plugins))
  roads.json      optional data file (any top-level *.json but plugin.json): an
                  object a plugin's natives read; the city plugin's road presets
```

`plugin.json` may also declare kinds and ops inline (`kind_docs`, `ops`), and
what it declares there wins over `kinds/` and `ops/`. Anywhere in these JSON
files, `{"$ref": "schemas/species.json"}` stands for that file (or a part of
it: `"schemas/road.json#/props"`), and the keys beside `$ref` are laid over
it, so a copy can keep its own `description`.

Any top-level `.json` file of a plugin in use is plugin data. Core merges
the files of the same name across the plugins in use, key by key: a later
plugin's key replaces an earlier one's, and installed plugins come after the
preinstalled ones, so an installed plugin can override a preinstalled preset.
Luau reads them with `plugin.data(name)`. A data file that is not a JSON
object is left out and listed among the problems (below).

## Your first plugin

[examples/plugins/bollards](../examples/plugins/bollards) is the smallest
plugin that adds a kind, an op and a tool. Read its files in this order:

1. `plugin.json`: the id, `depends: ["std"]` (for `@std/box`), one generator
   that draws the kind `bollard_row`, and a tool that runs the op of the same
   name.
2. `kinds/bollard_row.json` is the kind's `schema` (types, bounds,
   `default`s, which are filled in when an entity is read) and an `example`;
   `.md` is its description for `describe_op`; `.luau` checks what a schema
   cannot say (`count * spacing`) by returning text, or nil when it is fine.
3. `bollards.luau` is the generator: `function(ctx)` takes
   `ctx.entities(kind)`, draws with `draw.new()` and calls `d:emit(id, name,
   group)`. Put the entity's `transform` on the points, as the file does.
4. `ops/bollard_row.json|.md|.luau` is an op: `params_schema`, a description,
   and a script returning `function(args)` that edits through `map`. The tool
   in `plugin.json` has no script, only `"op"`, so its settings come from the
   schema (see [Writing a tool](#writing-a-tool)).
5. `tests/bollards.luau` returns a table of named functions. Each runs on an
   empty map: `map.put` something, then look at `generated.meshes`.

Run it with `mapper --test-plugin examples/plugins/bollards`; install it from
Settings → Plugins (+) or `manage_plugins`, then enable it in a project.
The example is tested with the rest of the repository, so it stays correct.

## Structuring plugins

Where something belongs decides how well it travels:

- **Core** knows entities, geometry, terrain, grids and the editing model, and
  never a game or place concept. Roads, buildings, plants and stunts are
  plugin kinds. If a plugin needs something generic that core lacks, add a
  generic native; do not put the plugin's name or kinds in Rust.
- **`std`** holds helpers any plugin may want (`vec`, `spacing`, `drape`,
  `font`, `art`, `box`). A helper two plugins both need moves here.
- **A plugin** owns its kinds, ops, schemas and tests. It reaches another
  plugin's code only through `depends` and `@id/...`, so the dependency is
  stated and checked.
- **Data files** let plugins extend one another without naming each other.
  The owner defines a contract and reads it with `plugin.data`; others add
  entries. `nature` reads `keep_clear.json` and `stand_on.json` that `city`
  fills with its own kinds (see [nature](nature.md)); `nature` lists them in
  `kind_data`, so a key naming a kind nobody defines is a reported problem.
  Prefer this to a dependency when the owner must work without the extender.
- **Art is placeholder only.** Draw stand-ins from boxes (`@std/art`,
  `@std/box`), never `.glb` or modelled art, and give each asset a slot
  (`prefab` or glTF) so a game replaces the placeholder. A new asset is a
  new box model in std's art. The `art/` folder and `assets.mesh` exist for
  plugins that ship their own models, not for Mapper's.
- **Data stays plain.** An op or generator produces entities a person or an
  agent could have written, so every result can be edited and diffed.

When a kind's stored shape changes, raise `schema` and write a `migrate` hook
([Versions and migrating maps](#versions-and-migrating-maps)); old maps then
open unchanged.

## Dependencies and names

`depends: ["std"]` names the plugins this one needs. Their modules are
`require("@std/vec")`; inside such a module, plain names stay in its own
plugin. A plugin whose dependency is not in use is left out, and a plugin in
use cannot be turned off while another depends on it. The preinstalled `std`
plugin holds general helpers (`vec`, `spacing`, `drape`, `font`, `art`).

Kinds, ops and reports share one namespace across the plugins in use. When two
plugins add the same name, the first keeps it and the clash is a problem:
`list_plugins` shows it, the app logs it, and turning on a plugin that would
clash is refused. Either plugin's op or report is always reachable as
`plugin/name` (`city/road`); op ids cannot contain `.`, `-` or `/`.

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
| `kind_data` | Data files at the top of the plugin (`keep_clear.json`) whose keys are entity kinds other plugins define. A key no plugin in use defines is reported in `list_plugins` problems. |
| `tools[]` | The plugin's actions: `id`, `name`, `about`, either `script` (a `.luau` file) with `params`, or `op` (an op: the plugin's own, or `<plugin>/<op>` of another, whose settings the tool then writes in `params`; see [Writing a tool](#writing-a-tool)) with optional `defaults`, then `place` and `icon`: an editor icon's name (`house`, `route`, `block`, `pin`, …) or a PNG or SVG file in the plugin, shown on the tool's button. `entity` is not a tool id. |
| `ui` | Optional `.luau` file that places the tools in the editor; see [ui scripts](#ui-scripts). It replaces `contributes` and `place`. |
| `contributes` | Where the editor offers the tools, as data; see below. |
| `place` | Shorthand for a tool that `contributes` does not name: `toolbar`, `inspector`, `world` (default) or `menu` (File). A button runs the tool with its parameters' defaults as one undoable edit; use `shape_map` to choose settings. |
| `params[]` | `id`, `type` (`number`, `integer`, `boolean`, `string`, `choice`, `point`), `label`, `about`, `default`, and `min`/`max` or `options`. With `optional: true` the default may be `null`: the setting is then left out of the tool's args until set. |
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

## Versions and migrating maps

A plugin's `schema` in `plugin.json` (default 1) is the version of the data
its kinds store. Raise it when a release changes that data so that older maps
no longer fit: a renamed or removed field, a new required one, a changed unit
or a renamed kind. A new optional field with a default needs no new schema.

A map records the schema of every plugin in use when it is saved, in its
`schemas` (`{"city": 2}`). A map that names no schema for a plugin, as every
map saved before schemas existed, is at 1. Entries for plugins not in use are
kept.

When a map opens with a plugin whose `schema` is newer than the recorded one,
the plugin's `migrate` hook brings its entities up to date:

```json
"schema": 3,
"hooks": { "migrate": "hooks/migrate.luau" }
```

```luau
-- hooks/migrate.luau
return function(entity, from)
  if from == 1 and entity.kind.type == "road" then
    entity.kind.width_m = entity.kind.width
    entity.kind.width = nil
    return entity
  end
  if from == 2 and entity.kind.type == "lane" then
    entity.kind.type = "road_lane" -- renamed in schema 3
    return entity
  end
  return nil -- keep it as it is
end
```

The hook gets each entity as stored (`id`, `name`, `transform`, `kind` with
its `type` and fields) and `from`, the schema it is in, and returns the entity
as schema `from + 1` stores it, or nil to keep it. Mapper calls it once per
step, `from` running from the recorded schema up to the plugin's `schema`
minus one, so each step only handles one change; a later step sees what the
earlier ones returned. It sees the entities of the plugin's kinds and those of
kinds no plugin in use defines, so it can rename a kind; return nil for ones
that are not yours. The returned entity must keep its `id`. Fields the current
kind schema gives defaults are already filled in. The hook runs sandboxed with
`require` of the plugin's `lib` and no map access.

Opening the map reads its entities unchecked, runs the hooks of every plugin in
use (preinstalled ones first), then checks the result as usual: a hook that
errors, or an entity that still does not fit, stops the map opening with a
message naming the plugin and entity. The rewritten entities and their
plugins' new schemas are one edit in the person's undo history, described as
`Migrated 3 entities to city schema 3`, and the map is unsaved until it is
saved; `open_map` lists them under `migrated`. Undoing it puts back both the
old entities and the old recorded schema, so the map migrates again when it
next opens. Plugins whose data needed nothing get their schemas recorded
without an edit or unsaved changes. A plugin turned on after the map opened is
recorded at its schema when the map is saved.

A map saved with a newer schema than the plugin's (an older plugin opening a
newer map) is left as it is. Test a migration in the plugin's `tests/` by
calling the hook's function on old entities.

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
a file's tests run in order. See [Testing a plugin](#testing-a-plugin)
to run them.

## Testing a plugin

```
my_plugin/
  plugin.json
  lib/...
  tests/
    roads.luau        -- return { name = function() ... end, ... }
    lib/common.luau   -- require("test/common")
```

Run any plugin's tests with the app, no Rust needed:

```sh
mapper --test-plugin path/to/my_plugin           # every test
mapper --test-plugin path/to/my_plugin roads/    # those whose file/name contains it
```

It reads the folder, puts only that plugin and the plugins it depends on
(preinstalled or from the library) in use, and runs `tests/*.luau`. A
test can `require` the plugin's `lib` modules, its dependencies' as
`@dep/...`, and the `tests/lib/` helpers as `test/<name>`. It prints each
failure as `FAIL plugin: file: name: message`, then `N tests ran, M
failed`, and exits 1 when a test fails or none ran.

The preinstalled plugins' tests ship with Mapper's source, not the app:
`mapper --test-plugin city` says so; from a checkout run
`mapper --test-plugin builtin/city`, or all of them with `cargo test -p
mapper --lib preinstalled_plugin_tests` (`MAPPER_TEST=text` filters the
same way). Library code calls `mapper::testing::test_plugin`.

## Writing a tool

`run` is the name of the run being made. Build the IDs and group of what you
make from it, so that two runs never collide. What the run made before is
already cleared when the script starts. `selection` lists the IDs the person
had selected when they ran the tool (over MCP, the op's `selection` field),
so an Inspector tool can act on what it was run from.

A tool that only runs one of the plugin's ops with its settings needs no
script: give `op` (`city_fill`, or `city/city_fill`) instead of `script` and
`params`. `op` may also name another plugin's op (`nature/river`); its
settings are then not read from the op, so the tool writes them out in
`params`, and the op is looked up when the tool runs.

```json
{"id": "fill_blocks", "name": "Fill all blocks", "op": "city_fill",
 "defaults": {"district": "midtown"}}
```

Its settings are the op's `params_schema` properties, by name, so
`contributes` fields name them (`{"tool": "fill_blocks", "param":
"district"}`): a number or integer (with `minimum`/`maximum`), a boolean, a
string, a string `enum` (a choice) and an array of exactly two numbers (a
point). Properties of other types are not settings. `title` (else the name)
labels a setting and `description` is its `about`. A setting starts at
`defaults`, else the property's `default`; a required property with neither
starts at zero, `""` or its first option, and any other is optional and left
out until set. `id` and `seed` are not settings: the op gets the run's name
as `id` and a draw from the run's seed as `seed`. The tool then runs
`{"op": "<plugin>/<op>", ...settings}` as `shape_map` would, and the run is
recorded like a script tool's.

The script API and limits are in [the scripting guide](scripting.md). `require`
reaches the plugin's own `lib` folder and, as `@id/...`, its dependencies'.

In the app, Settings → Plugins installs from a folder (+) or a zip (More). While developing, install again after each change; it replaces the old copy.
Only `plugin.json`, `.luau`, `.json`, `.md`, `.glb` and small image files are copied (16 MB in all).

## Using plugins over MCP

1. `manage_plugins` with `action: "install"` and an absolute `path` to a plugin folder or a `.zip` of one (`plugin.json` at its top or in one folder; only the files above are read).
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
