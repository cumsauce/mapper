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

A script gets `map` (read and change entities, run ops), `plugin.data`,
`generated` (what the generators make of the map), the geometry natives
(`geo`, `curve`, `terrain`, `grid`), `args`, `run` and `require`. Every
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
