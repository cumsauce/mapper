# Scripting

A script is a Luau program that builds a map from the same primitives the MCP
service offers. To keep one and reuse it across projects, make it a
[plugin](plugins.md). It runs once, in the `shape_map` call that asks for it, and
leaves ordinary editable entities. Maps do not store or re-run scripts, so
opening a map shared by someone else runs nothing.

```json
{"op":"script","path":"scripts/market.luau",
 "args":{"spacing":4},"seed":1}
```

Give `source` (the program text) or `path` (a file inside the map's project
folder; the map must be saved).

## API

A script gets `map`, `plugin.data`, `generated` (what the generators make of
the map), the geometry natives (`geo`, `curve`, `terrain`, `grid`), `args`,
`selection`, `run` and `require`. `map` offers what an MCP agent has:

| Job | Functions |
| --- | --- |
| Read entities | `get`, `has`, `list(kind)`, `find{ids, kind, group, name, area}` |
| Change them | `put` (whole entity), `patch(id, set)` (a merge, as MCP's `patch`), `unset(id, fields)`, `delete` |
| Run ops | `shape(op)`: any core op, `drop` included, or a plugin op such as `road`; not `script` or a `plugin` tool run |
| Measure the built map | `space{ids, without, scope}` takes a snapshot of every evaluated surface; ask it `bounds`, `raycast`, `closest` and `ground` as often as you like. `measure`, `section`, `route` and `spawns` match the MCP tools |
| The project | `assets(query)` (models and their sizes), `materials(query)` |
| World settings | `world()`, `set_world(world)` |

A snapshot does not follow later changes: take another after moving things.
A script that sets the world lands it with its other edits as one step, which
cannot be suggested. Every
function, with its Luau type, is in the [Luau reference](reference/luau.md)
(`describe_op {"kind":"topic:luau"}` over MCP), generated from the source.
Editors and type checkers can use [`types/script.d.luau`](../types/script.d.luau);
`scripts/check-luau.sh` checks the shipped scripts with it. `math.random` is
seeded by the op's `seed`, so a run repeats.

Tables have the same shape as the MCP JSON; `describe_op` gives each entity's
fields. Lua cannot tell an empty list from an empty table, so leave an empty
list out.

## Limits

No files, network or processes; `require` only reaches a plugin's `lib` folder. A run stops after 20 seconds or
256 MB, and any error discards all of its changes.

## Writing a good script

- Put everything it makes in one `group`, with IDs built from `args.id`, so
  running it again replaces rather than duplicates. Delete what a smaller run
  no longer makes.
- Take positions and sizes from `args`, with defaults.
- Say in a comment at the top how to call it.
- Check the result with `plugin_report` `roads` warnings and `view_map`.

Examples live in [examples/plugins](../examples/plugins). The tests run every
tool with its defaults, so add new examples there.

## What belongs in a script

Mapper provides general primitives; a particular style, layout or game rule is
a script. If a script cannot express something, add the missing primitive
rather than a special case. See [the architecture notes](architecture.md).

`geo.boolean` and `geo.offset` combine and grow plan regions: a block less a
river grown by its banks is `geo.boolean({block}, geo.offset(river, 3),
"difference")`. Results are outer rings counter-clockwise, holes clockwise.
