# Nature: plantings and rivers

The preinstalled `nature` plugin (`builtin/nature`, depending only on `std`)
owns the `planting` kind and the `plant` and `river` ops. It knows no other
plugin's kinds: what plants keep clear of, what they stand on, how a river's
water is written and most named species mixes come from data files other
plugins publish (see [keep clear](#keep-clear-and-the-other-data-files)).
The city plugin depends on nature and publishes them for its roads,
buildings and grounds.

- [Plantings](#plantings)
- [Rivers](#rivers)
- [Keep clear and the other data files](#keep-clear-and-the-other-data-files)
- [Why ground stays in city](#why-ground-stays-in-city)

## Plantings

A `planting` places plants by rule: over an area (`outline` of local
`[x, y, z]` corners, less `holes`) or along a line (`points`, `closed` for a
loop): a grove, a park's trees, a hedge row, an avenue. `parts` adds more
areas or lines planted by the same rules (every front yard of a block in
one entity). The quickest way to write one is the `plant` op:

```json
{"op":"plant","id":"grove","outline":[[0,0],[40,0],[40,30],[0,30]],"mix":"woods","clumps":0.5}
{"op":"plant","id":"hedge","points":[[0,-5],[20,-5]],"species":[{"style":"hedge","size":[1,1]}],"jitter":0}
{"op":"plant","id":"field","on":"grove","mix":"meadow","edge":6}
```

Points are world `[x, z]` (on the terrain) or `[x, y, z]`; `on` plants over
another entity's `outline` and `holes` (any kind that has them, such as a
city ground). Writing again with the same `id` replaces the planting.

- **Species**: `species` lists `{style, weight, spacing, size, color, yaw,
  prefab, asset, name}`; left empty, the named `mix` gives them. Mixes are
  the merged `mixes.json` data of the plugins in use: nature has `woods`
  (dense, more conifers) and `meadow` (grass, a few bushes); the city plugin
  adds `park`, `yard`, `garden`, `hedge`, `avenue` and `palms`. No mix, or
  one no plugin has (the generator warns), plants `woods`. `style` is the
  built-in placeholder (`round`, `conifer`, `palm`, `bush`, `hedge`,
  `grass`), which also sets the default spacing, colour and turn. `size` is
  a scale range picked per plant. A `prefab` (a group in the map) or `asset`
  (a linked glTF) replaces the placeholder, its origin on the ground: models
  built elsewhere (a Modeler tree) drop in this way.
- **Area**: seeded blue noise (dart throwing over a grid): no two plants
  stand closer than half the sum of their spacings. `density` (0 to 1)
  spaces them out (spacing over its square root), `edge` thins them over
  that many meters toward the outline and holes, and `clumps` (0 to 1,
  `clump_size` meters apart) gathers them in clusters with clearings
  between, from smooth noise. `seed` varies the layout (default: from the
  ID); the same seed and outline give the same plants. `limit` caps the
  count (default 2000).
- **Line**: a slot every spacing of the species picked there, the first
  half a spacing in, each nudged up to `jitter` meters along and across;
  a hedge section turns so its own X runs along the line (a hedge model is
  long in X, as a fence panel is) and is stretched to meet the next section.
- **Clear of the map**: each plant keeps `keep_clear` meters (default 1)
  plus a quarter of its spacing from what the `avoid` groups cover. Groups
  are declared in `keep_clear.json`; left out, `avoid` is every group a
  declaration marks default, and an empty list avoids nothing. With the
  city plugin: `roads` (carriageway and sidewalks along the drawn
  alignment, turnaround bulbs), `buildings` (footprints), `walks` (any
  ground's walks; a car park's aisles only with `parking` too), `water` and
  `parking` grounds (all default), and `paved` (paving, asphalt, plaza,
  gravel and parking grounds).
- **Seated**: a plant stands 5 cm into the top surface under it that
  `stand_on.json` names (with city: a ground, draped as drawn), else on the
  terrain, else at the planting's own heights. It turns at random (a hedge
  along its line).

Each placeholder is the piece `nature/plant/<style>/<colour>`, drawn once (a
few dozen triangles) and placed per plant, so export stores it once. The
generator publishes `plants` game data: `{at, heading, scale, species,
style, model, owner}` per plant, exported as `<map>.plants.json`.

Other plugins use the catalogue from Luau with
`require("@nature/plants/species")` (and `nature` in their `depends`): the
city's street and ground trees name a style with `plant`.

## Rivers

- `{"op":"river","id":"water","terrain":"land","points":[...],"width":20,
  "depth":3}` cuts the bed (`terrain.carve`); point heights are the water
  surface. The water is the entity the `water.json` `river` entry of a
  plugin in use describes; with none, only the bed is cut. With city it is
  a ground of surface `water`, so a road given heights above it becomes a
  bridge and a draped road follows the bed ([cities](cities.md#rivers-and-tunnels)).

## Keep clear and the other data files

Nature reads four data files (top-level `.json` files of any plugin in use,
merged key by key; see [plugins](plugins.md)) with `plugin.data`. Each is
plain data, so nature never requires another plugin's Luau, and a plugin
that owns a kind is the one that says how nature treats it.

**`keep_clear.json`**: entity kind to a list of rules (one object is one
rule). A rule:

| Field | Meaning |
| --- | --- |
| `group` | The name a planting's `avoid` lists, or a list of names that must all be avoided. |
| `default` | The group(s) are avoided when a planting leaves `avoid` out. |
| `when`, `unless` | `{path: value or [values]}`: the rule applies when every `when` field matches and no `unless` field does. |
| `each` | A list field: the rule applies to each item (`when`, `unless`, the shape and `half` then read the item). |
| `area` | A field of local points: the ring (by the entity's transform) is kept clear, inside and `half` beyond. |
| `line` | A field of local points, or `{from, via, to, radius, spiral}`: the positions of the entities the `from` and `to` fields link to, the world points of `via` between, drawn as a `curve.new` alignment when `radius` or `spiral` (measures) are given. Kept clear `half` either side. |
| `point` | `true`: the entity's position, kept clear `half` round. |
| `half` | A measure, meters (default 0). |
| `reach` | Meters the shape may lie beyond the entity's bounds as `ctx.near` finds them (a road's width, a bulb). |

A measure is a number; a dotted field path (a non-number reads as 0);
`{"field": path, "or": n}`; or `{"sum": [[coef, measure, ...], ...],
"plus": n}`, the sum of each coefficient times its measures. City's road
rule, for example, gives the half width with sidewalks as
`0.5 median + 0.5 lanes × lane width (each way) + parking + bike + bus
lane + sidewalk` from the road's `profile`, and its turnaround rule a point
of `bulb_radius` (or 10) plus 3 meters. The per-planting override stays the
planting's `avoid` and `keep_clear`.

**`stand_on.json`**: entity kind to `{when, unless, outline, holes, drape,
lift, ease}`: the fields of the surface plants stand on (`drape` names a
boolean field: draped over a terrain with `lift` and `ease` as measures,
else spanned from the outline's heights).

**`water.json`**: `river` is `{kind, outline}`: the fields of the entity a
river's water is (`kind`, with its `type`) and the field its outline goes
in.

**`mixes.json`**: mix name to a species list.

Only what lies round a planting is read (`ctx.near` of each declared kind),
so its cached build reruns when something near it changes. Two plugins
declaring the same kind in one file: the earlier one's entry is used, so
the plugin that owns a kind declares it.

## Why ground stays in city

`ground` is the lot and district ground: paving, parking bays, plazas,
sand, quays, walks and water drawn as part of a block. It is laid out by
city's fill and lot code and read by roads, buildings and reports, so it
stays a city kind. Nature only meets it through city's declarations
(`keep_clear.json`, `stand_on.json`, `water.json`), and a river's water is
a city ground because city says so.
