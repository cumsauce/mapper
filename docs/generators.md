# Generators: plugin-defined entity kinds (design and migration plan)

Status: done. Mapper's core has no city types. Roads, road nodes, buildings,
grounds, plantings and stunts are plugin kinds (`EntityKind::Custom`) of the
preinstalled plugins (`builtin/city`, `builtin/nature`, `builtin/stunt`):
`kinds/<kind>.json` declares each kind's schema, defaults, example and
solidity, `kinds/<kind>.luau` checks what a schema cannot,
its Luau generators build them and its Luau ops (`road`, `city_fill` and the
rest) author them, using the same API a third-party plugin gets. The Rust
they call for heavy loops is generic and lives in `src/geom/`.

## Model

- A **generator kind** is an entity kind a plugin declares in `plugin.json`:
  `generators: [{script, kinds, per_entity, shards, kind_docs, validate, exports}]`. Its
  entities are stored as `{"type": "<id>", ...fields}`, the JSON the typed
  city kinds used, so old maps keep loading.
- `kind_docs.<kind>` is `{about, schema, example, solid, far, links, validate}`,
  or the files `kinds/<kind>.json`, `.md` (about) and `.luau` (validate,
  `function(data, kind)`, which replaces the generator-wide `validate`). `about`, `schema`
  and `example` are what `describe_op` says about the kind (its
  `entity_kinds` list includes the kinds of the plugins in use). `schema` is a
  JSON Schema object for the fields, in the subset `src/plugin/schema.rs`
  checks (`type`, `properties`, `required`, `additionalProperties`,
  `propertyNames`, `items`, `minItems`, `maxItems`, `enum`, `minimum`,
  `maximum`, `exclusiveMinimum`, `exclusiveMaximum`, `oneOf`). Every entity
  written (edits, loads, collaboration, `map.put`) is checked against it; when
  an entity is read, every field it leaves out takes its `default`, all the way
  down, so stored data is complete. `solid: true` puts what the kind builds in
  the exported collision mesh. `far: {from_m, error_m, smallest_m}` gives it a
  distant level of detail in export, drawn from `from_m` meters: the patches
  the generator emits with detail `far` (`d:emit(id, name, group, "far")`)
  and the rest but `near` patches, simplified within `error_m` and without
  pieces smaller than `smallest_m` (see [the MCP
  reference](mcp.md#levels-of-detail-collision-and-heights-in-a-game)).
  `links` names fields that hold other entities' IDs (a string or a list),
  such as a road's `from` and `to` nodes: their positions count in where the
  entity lies for `ctx.near`, and a cached `ctx.near` read goes stale when one
  of them changes.
- Results with the same `ctx.out.data` name from several entities or
  generators are joined: lists concatenated, objects merged (lists inside
  them joined), anything else the later value. So a per-entity generator
  publishes its own part of a shared list.
- `exports` is `[{file, data: [names]}]`: export writes `<map>.<file>` as a
  JSON object of those `ctx.out.data` results (a missing one is `[]`), unless
  the first is empty.
- `validate` names a `.luau` file returning `function(kind, data)` that
  returns what is wrong with an entity's fields, or nil. It runs after the
  schema, sandboxed, with no map access, and its results are cached by the
  data. The city plugin's checks lane counts, repeats, sweeps, furniture,
  trees and corkscrew turns.
- Core has one extra variant, `EntityKind::Custom { kind, data }`. Reading
  falls back to it for any `type` the core does not know. Writing flattens
  `data` next to `type`. Unknown kinds with no enabled plugin lower to nothing
  and add a warning ("kind `road` needs plugin `city`").
- `generate::lower`: for each enabled generator kind it calls the
  plugin's `generate(ctx)` once per kind (a *group* generator, so roads see the
  whole network). The result replaces the old built-in expansion:
  meshes, models, lights, prefab placements, warnings, and named **outputs**.
- Generators are pure: same project in, same entities out; seeded from IDs.
  Results are cached process-wide (`src/generate/cache.rs`), keyed by the
  script, the Terrain entities and the generator's own entities. A generator
  declared `"per_entity": true` (its entities do not depend on each other, as
  with buildings, grounds and stunts) runs and is cached once per entity, and
  `ctx.entities` of its own kinds then yields only that entity. The entities
  to build are split into batches over every core, a Luau VM per batch, so a
  module-level table lasts only for its batch: use it as a cache of pure
  results, never to pass anything from one entity to the next. Other reads
  (`ctx.get`, `ctx.entities` of other kinds, `ctx.near`) are recorded and checked before a
  cached result is reused, so a repeat lowering costs a hash of the inputs.
  Stale entities of one generator share one Luau state, so modules load once.
- A whole-map generator declared `"shards": true` runs as 8 parts side by
  side (`SHARDS`, fixed so the output is the same on any machine), each in its
  own Luau VM, and `ctx.shard()` gives a part its `index, count`. Every part
  runs the whole script: it works out what all of them need (the city's road
  network, solved in about 2% of the build) and then draws its share. Their
  outputs are joined in shard order and cached as one result. Whatever goes
  out once (warnings, named data) comes from one part only, by convention
  the first. The city's `roads.luau` draws every eighth road and node per part;
  each part still dresses every road in order with a placer that draws
  nothing (`Placer.dry`), since a road's props make room for those before it.

## Luau API for generators

Everything is plain data in and out. Vectors are `[x, y, z]` / `[x, z]`
arrays; the host copies, never aliases. A generator's function gets `ctx`:
it reads the map with `ctx.entities(kind)`, `ctx.get(id)` and
`ctx.near(kind, {min x, min z, max x, max z})` (the entities of a kind, its
own too, whose points come within a plan area: a per-entity generator's
neighbours, as buildings use to find the walls they share), and adds what
it makes through `ctx.out` (`entity`, `place`, `piece`, `warn`, `stand_in`,
`data`) and `draw.new()` meshes (`d:quad`, `d:wall`, `d:floor`, … then
`d:emit`).

**Pieces** are what a generator builds once and places many times: a lamp,
a bench, a parked car. Draw it at the origin and call `d:piece(name)` (or
`ctx.out.piece(name, entities)` for any entities, lights included), then
`ctx.out.place { id = ..., piece = name, transform = ... }` for each one.
Lowering places a copy as `id/member` entities, as for a prefab group, so the
editor, views and collision see them as usual; export stores the piece once
(see [export](mcp.md#levels-of-detail-collision-and-heights-in-a-game)). A
piece's entities are added by ID, so building it again in another run (every
entity's run builds the pieces it places, so a cached run is whole) changes
nothing; build a different one under another name.
Every function, with its Luau type, is in the
[Luau reference](reference/luau.md#generators), generated from the source;
[`types/generator.d.luau`](../types/generator.d.luau) is the same for
editors and type checkers.

Heavy loops (curve sampling, offsetting, triangulation, ground height queries,
the walk-grid flood) are Rust functions. Decisions are Luau.

## Consumers of semantic outputs

Export writes the files a generator declares in `exports` (the city's
`lanes.json`, from `lanes` and `signals`) from `generate::lower_data`, and the
`roads` report's lane count reads `["lanes"]`. The report is Luau
(`builtin/city/reports/roads.luau`, declared in `reports`): it reads the road
network with the same `road/network` module the generator draws with, through
`lib/ops/mapctx.luau`, which presents the live map as a generator's `ctx`.
`road_conform`, `road_route` and the report share it; none has a Rust copy of
the network.

## Plugin ops

A plugin declares shaping ops in `plugin.json` (`ops: [{id, script, about,
params_schema}]`). `ShapeOp` reads any `op` the core does not know as
`ShapeOp::Custom {op, args}`; applying it finds the op among the plugins the
project uses (preinstalled ones first), checks `args` against
`params_schema`, and runs the script (which returns `function(args)`) in the
script sandbox with `map`, the op's `seed` and the natives below. What it
changes through `map` becomes the op's edit. `describe_op` and the
`shape_map` schema list the ops of the plugins in use from their declarations.

The city ops live in `builtin/city/ops/` (`road`, `road_junction`,
`road_interchange`, `road_route`, `road_conform`, `city_fill`, `river`,
`building_interior`, `weathering`), sharing `lib/ops/net.luau` (drawing roads
into the network, splitting, intersections). Natives every script gets are generic (`src/geom/`): `geo.*` (rings, paths,
`geo.faces`), `curve.*` (alignments), `terrain.*` (`ground`,
`route`, `level`, `carve`) and `grid.flood`; generators also get
`stone.course`. The city plugin turns roads into their inputs: `road_conform`
lists capsules under every road for `terrain.level`, `city_fill` the road edges
for `geo.faces`.

## Migration order (each step built and kept old maps working)

1. Done. Host: `Custom` kind, manifest `kinds`, generator runtime,
   `draw`/`geo` API, built-in `city` plugin embedded in the binary and always
   enabled.
2. Done. Port stunts, props, font, paint users.
3. Done. Port buildings, facades, interiors, lots, ground fill.
4. Done. Port roads: axis/curve, cross sections, junctions, kerbs, marks,
   dress, lanes. Lanes and signals are outputs. The Rust lowering is deleted.
5. Done. The authoring ops are Luau ops of the `city` plugin. The typed kinds
   (`Road`, `RoadNode`, `Building`, `Ground`, `Stunt`, `GroundSurface`) and
   `src/city` are gone: every city entity is `Custom`, validated by the
   plugin's schemas and validators, described by its `kind_docs`, and
   picked in the editor and made solid in export through the generator
   declarations. Prefab placement is core (`src/instance.rs`), as are
   `lower` (`src/generate/lower.rs`), the `draw` builder
   (`src/generate/draw.rs`) and procedural surfaces (`src/procedural.rs`).
6. Done for the lead's checks: `cargo test --lib`, `--test docs`, the
   desktop build and the stdio smoke. Open: the desktop inspector reading the
   plugin's declared fields.

## Risks

- Luau speed on big networks: cache, and keep heavy loops in Rust.
- Two renderers must still compute the same road surface (`surface.rs` and
  `road.wesl`): the shader inputs ride along as per-material `Sheet` names.
- Desktop code reads plugin kinds generically (`generate::handles`); an
  inspector for their fields would read the declared schema.
