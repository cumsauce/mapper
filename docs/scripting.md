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

| Name | Meaning |
| --- | --- |
| `map.get(id)` | One entity as a table, or `nil`. |
| `map.has(id)` | Whether an entity exists, without reading it. |
| `map.list(type)` | All entities, or those of one kind such as `"road"`. |
| `map.put(entity)` | Add or replace. `id` and `kind` are required; `name`, `revision` and transform fields may be left out. |
| `map.delete(id)` | Remove; returns whether it existed. |
| `map.shape(op)` | Run one shaping op (not `drop` or `script`). |
| `plugin.data(name)` | The merged object of the plugins' JSON data file `name` (such as `roads.json`), or empty. |
| `generated.data(name)`, `generated.warnings()` | What the generators make of the map as it stands: a named result such as `lanes`, and their warnings. |
| `geo.transform(p, t)`, `geo.area(ring)`, `geo.inside(p, ring)` | Small geometry helpers. |
| `geo.length(a, b)`, `geo.longest(ring)`, `geo.inset(ring, by)` | Plan distance, the one-based corner starting the longest side, and a ring moved inwards (nil if it loses its shape). |
| `geo.nearest(points, p)` | The distance, segment plus fraction (from 0) and point of a path of `[x, y, z]` points nearest `[x, z]`. |
| `geo.faces(edges)` | The faces a planar graph encloses: edges `{id, a, b, points, inset}` in, `{corners, area_m2, y, ids}` out, largest first. |
| `curve.new(points, radius, spiral)` | An alignment of straights, clothoids and arcs through `[x, z]` points: `{stations, length, min_radius}`. Also `curve.sample`, `span`, `grade`, `bank`, `clone`, `max_grade`. |
| `terrain.ground(x, z)` | Terrain height under a point, or nil. |
| `terrain.route(terrain, from, to, max_grade, water, favored)` | A gentle way over a terrain; ground near `favored` `[x, z]` points is cheaper. |
| `terrain.level(terrain, spec)` | Level a terrain under capsules `{a, b, half}` and tunnel under corridors; see `src/geom/terrain.rs`. |
| `terrain.carve(terrain, points, width, depth)` | Cut a channel along points whose heights are the surface. |
| `terrain.under(terrain, surfaces, drop)` | Sink a terrain under surfaces (rings of `[x, y, z]` points) so none shows through: samples inside follow `drop` (default 0.35 m) beneath, and none next to a surface stands above it. Returns how many it moved. |
| `stone.course(d, material, rails, weather, seed)` | Generators only: a course of chipped stones along rails, drawn into the mesh builder `d`. |
| `grid.flood(spec)` | Where a body can walk on a plan; see `src/geom/grid.rs`. |
| `args` | The op's `args`. |
| `run` | In a plugin, the name of the run; otherwise `nil`. |
| `math.random` | Seeded by the op's `seed`, so a run repeats. |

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
