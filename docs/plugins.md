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
  lib/            optional modules, loaded with require("name")
  roads.json      optional data file (any top-level *.json but plugin.json): an
                  object a plugin's natives read; the city plugin's road presets
```

Any top-level `.json` file of an enabled plugin is plugin data. Core merges
the files of the same name across plugins (later plugins win) and scopes them
to each op (`plugin::data_file(name)`) for the plugin's natives to read.

A project that enables the plugin can use road presets (the `roads.json` data
file: name to the fields that differ from the default) by name in `road` and
`road_route` (`"preset":"lane"`); they come before the built-in ones. The
built-in presets are the same kind of data, in `builtin/city/lib/road/presets.luau`.

See [examples/plugins/houses](../examples/plugins/houses). One plugin can hold
many tools, which is how to ship a pack.

## plugin.json

| Field | Meaning |
| --- | --- |
| `id` | Lowercase letters, digits, `-`, `_`, `.`. Projects record this. |
| `name`, `version`, `about` | Shown to people and agents. |
| `tools[]` | `id`, `name`, `about`, `script` (a `.luau` file), `params` and `place`. |
| `place` | Where the editor offers the tool: `toolbar`, `inspector`, `world` (default) or `menu` (File). A button runs it with its parameters' defaults as one undoable edit; use `shape_map` to choose settings. |
| `params[]` | `id`, `type`, `label`, `default`, and `min`/`max` or `options`. |
| `generators[]` | Entity kinds built by Luau, with `kind_docs`, `validate` and `exports`; see [generators](generators.md). |
| `ops[]` | Shaping ops: `id` (the `op` name, not a core one), `script` (returns `function(args)`), `about`, and `params_schema`, a JSON Schema object for the arguments. |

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

## Writing a tool

`run` is the name of the run being made. Build the IDs and group of what you
make from it, so that two runs never collide. What the run made before is
already cleared when the script starts.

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
