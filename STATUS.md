# Mapper handoff

Last verified December 12, 2026. Read [AGENTS.md](AGENTS.md) before editing a
map. [The MCP reference](docs/mcp.md) describes the tool and operation contracts, and
[the history](docs/history.md) records what was checked and how.

## Colliders from models (2026-12-16)

- A linked model that declares `KHR_physics_rigid_bodies` colliders exports
  those as its collision (triggers left out), whoever placed it; a model
  without still gets derived collision. Modeler writes them since its
  `f9c60898`.
- rampup-bevy's 40 props have authored proxies (drawn geometry unchanged).
  Steep Grade with them: 1.62M collision triangles (was 2.34M), all 420
  checked lot props still have ground under them. `car-sedan` has none: its
  prefab no longer parses in Modeler, so it keeps the derived hull.
- Open: a game still gets one triangle soup; shapes per instance would need
  the game's bake to read them.

## Current checkpoint

- Performance pass, measured (Dec 19, 2026): on a generated town (1,455
  entities, 6.6 M triangles, 4 cores) the draws after one building moved
  take 1.2 s (was 5.1 s) and the document edit 0.55 s (was 3.3 s); save 0.8 s
  (was 4.0 s), open 1.7 s (was 3.7 s), first lowering 4.7 s (was 15.5 s),
  peak memory 3.4 GB (was 4.05 GB). `export::draws` was not deterministic
  (the simplifier walked a hash map) and is now. Numbers, causes and how to
  run them: [the performance review](docs/performance-review.md#5-measured-and-done-2026-12-19).
  Evidence: `cargo test --release --workspace`; the two ignored
  `budget_tests` give the same draws fingerprint before and after. Not
  checked: the editor window (no GPU here), macOS install. Open, largest
  first: a disk cache for generator results and levels (a first `levels`
  is 6 s, a first lowering 4.7 s), the scene rebuild on the main thread per
  drag frame. Draped grounds are drawn through `terrain.mesh`,
  `geo.near_ring` and `Draw:mesh` now; they no longer draw slivers under a
  millimetre.
- Building placeholders are reported (Dec 17, 2026): generic art drawn on
  buildings, and interior furniture and handrails, join the `placeholder
  models in use` warning. Road and lot props stay unreported. Plugin suite
  passes, and the app is installed with this and the road pits.
- Steep Grade playtest fixes (Dec 16, 2026): hedge sections turn so their X
  runs along the line (Modeler's hedge is long in X). Street trees default
  only to sidewalks of 4.5 m or more, every 18 m, turned at random, each in a
  `tree_planter`. city_fill seats a house over the highest ground along its
  front and gives its porch a foundation and steps (a stoop where it has
  none); existing maps need their fills run again. Linked models have `body`
  `static`/`dynamic` (cone, roadwork and bin slots default to dynamic);
  dynamic ones are left out of the collision file and marked in `map.json`.
  The editor gives linked models their `extras.lod` ranges and culls them by
  size; before, it drew every level of every model at any distance. Checked
  by tests and headless renders of a 15% street. Open: the editor's frame
  rate on Steep Grade is unmeasured; rampup-bevy does not read `body` yet;
  Steep Grade's 46 cones are authored and still static.

- Colliders and rails on slopes (Dec 16, 2026): `ground` is solid except
  water (`solid_unless` in a kind's doc); before, a game stood on the terrain
  `city_fill` sinks 35 cm under lawns. Brushes, mesh patches and linked models
  collide too (`export/collision.rs`: nearest LOD without small parts,
  simplified, a car as its hull, a plant as its trunk). Model guardrails tip
  to their run, and fence and railing bars slope between their posts. On
  Steep Grade: 419 of 420 lot props had no collider under them, now all 420
  are within 8 cm; collision 621k to 2.34M triangles. rampup-bevy's copy is re-exported. Open: a bake with the
  larger mesh has not been timed.
- KTX2 textures (Dec 16, 2026): exports write baked textures as BC7 KTX2 files
  with mips in `textures/mapper/` under the asset root, named by their pixels
  and shared between maps. Steep Grade: glb 57 to 39 MB plus 12 MB of
  textures; the snapshot view matches the PNG export; loading takes the same
  time headless. Only Steep Grade uses the hill materials today, so sharing
  saves nothing until a second map does.
- Export size and load time (Dec 16, 2026): a painted terrain's glb mesh is
  simplified to 3 cm (games draw it from its heights), its fallback material
  is a 512-texel color picture with no normal map (so no tangents are made
  for it at load), one-color baked maps are 4 texels, and `.heights` files
  are deflated (`MHT2`; `mapper_terrain::heights::unpack` reads both). On
  Steep Grade: the export folder 235 to 91 MB (glb 95 to 57, heights 123 to
  11), the glb's `Gltf` load 3.7 to 0.45 s, heights read 0.03 to 0.14 s,
  decoded heights bit-identical. A game must be rebuilt against this
  `mapper_terrain` before it opens an `MHT2` file. rampup-bevy's copy is re-exported and opens in its live window. Open: the
  installed app is unchanged and still exports the old way.
- Large maps (Dec 12, 2026): the viewport and `view_map` draw what
  `export::draws` lists (`src/export/draws.rs`): generated meshes cleaned,
  near and far levels by distance (Bevy `VisibilityRange` in the editor; by
  eye distance or meters a pixel in `view_map`, `detail` `auto`/`full`), the
  copies of a repeated piece as one shared mesh, and one material asset per
  material instead of one per draw. Reduced levels are kept between calls
  (`export/levels.rs`, by content). `ground` has a `far` level. `view_map`
  takes `groups` and `kinds`, coarsens terrain for small pictures, and goes
  to 12 million triangles. Measured on a 2.4 km city of 2,972 authored
  entities (release): 9.4 M triangles as generated; a viewer draws 7.4 M with
  everything near and 4.2 M with everything far, 3.3 M of either being the
  terrain's own mesh (the editor draws terrain by CDLOD instead); a top view
  of the whole map is 1.6 M triangles in 5.5 s, where it was refused before.
  Listing the draws takes 4.7 s against 2.9 s for `geometry::evaluate`, on
  every edit. Open: the editor was not run on that map after the change, so
  its frame rate there is unmeasured; the terrain's pick mesh is still the
  full 3.3 M triangles; `generate::lower` and evaluation still redo the whole
  map per edit.
- Loading a big export in a game (Dec 12, 2026): `mapper_terrain`'s
  `*.mapper.glb` loader keeps every texture of a loaded file alive
  (`loader.rs`, `KeptTextures`) until the file's `Gltf` goes. Layer textures
  are named only by material extras, so Bevy dropped them at once and each
  `load` of one by label read the whole file again: that city's 118 MB glb
  was read dozens of times and took the machine down. Measured in
  rampup-bevy after this and its own two fixes (one load a file in its map
  loader, terrain as a height field in its bake): that city bakes in 1.9 s
  at 0.9 GB and renders 600 frames at 2560x1440 in 21 s at 5.2 GB. Open: a
  plain (uncompressed) Mapper glb goes through Bevy's loader and still
  reloads for its layer textures; the game holds 5 GB for a map whose meshes
  are 334 MB.
- Road additions (Dec 11, 2026): `profile.speed_limit` (published on lanes,
  shown on signs, warned about at big uncontrolled jumps), tunnel portals
  (`profile.portals`), retaining walls (`profile.retaining`, off by default),
  pedestrian refuge islands (`profile.refuge`, on), lay-bys
  (`profile.laybys`, off by default) and the `road_footbridge` op. Manholes,
  drains and guardrails already existed. Mid-block crosswalks
  (`profile.midblock`, off by default) carry refuge islands and walks;
  footbridges publish a `walkway` entity's `walks`. Fixed: pier columns and
  barriers along raised roads were never placed (`placer.dry` found the
  constructor); they are now. Rendered in the installed app: portals,
  footbridge, mid-block crossings, refuge islands, lay-bys (tapered flat
  bay, white edge). A followed stunt chain of straight pieces fans out on
  a bend (wedge gaps), hence `stunt_chain` `max_turn`. `race_course` moves
  gates off stunt pieces already on the road. Fire-escape posts stop 1 cm
  under the next slab on purpose: at 3.2 m 13 faces coincide. Mid-block crosswalks get stop lines either way and lane
  lines break around them.
- Plugin rough edges closed (Dec 11, 2026): std art is box placeholders
  (no `.glb`); op tools show the op's real defaults and settings tooltips
  (slopkit `tip`); a tool may run another plugin's op; pending proposals
  migrate with the map (`migrate::commands`); `@own/x` and `x` are one
  loaded module; per-plugin `generators()`/`ops()` removed for
  `registry::every_preinstalled()`. Water and sand surfaces and the ground tree scatter live in `nature` (`@nature/surface_water`, `surface_sand`, `trees`); `shore` stays in city (quay geometry).
- Plugin system review, all items (Dec 11, 2026).
  - Four preinstalled plugins: `std` (vec, spacing, drape, font, art: box
    placeholders), `city` (roads, buildings, grounds; depends on std
    and nature), `nature` (plantings, rivers, mixes) and `stunt`.
  - Per-kind layout: `kinds/<kind>.json|.md|.luau`, `ops/<id>.json|.md|.luau`,
    `schemas/` shared through `$ref` (`src/plugin/layout.rs`). City's
    plugin.json went from 5,155 lines to about 200; `validate.luau` became one
    validator per kind.
  - `depends` and `require("@id/...")`; one shared `require`
    (`script::install_require`). Missing dependencies leave a plugin out.
  - Kind, op and report clashes are problems (`Active::problems`): shown in
    `list_plugins`, logged, and refused by `enable`; `plugin/op` reaches
    either. Data files merge last-wins (installed over preinstalled), and a
    bad one is a problem, as is an installed plugin that fails to read.
  - Nature learns what to keep clear of from data (`keep_clear.json`,
    `stand_on.json`, `water.json`, `mixes.json`), never city's code; ground
    stays in city (docs/nature.md).
  - Tools can point at an op (`fill_blocks` runs `city_fill`).
  - `assets.mesh` reads a plugin's `.glb` (`src/plugin/assets.rs`);
    `scripts/art-to-luau.py` and the Luau art data are gone, and installs
    copy `.md` and `.glb` (16 MB).
  - The generator cache keys on the modules a generator reaches
    (`generate/reach.rs`) and the data files.
  - Kerb stones are drawn only by `stone.course`.
  - `mapper --test-plugin <folder> [filter]` runs any plugin's tests.
  - Plugin `schema` and `hooks.migrate`: maps record the schemas they were
    saved with (`Project.schemas`) and migrate on open, as one undoable edit.

  Checked: all workspace tests (212 plugin tests across the four plugins),
  clippy (three earlier warnings), `scripts/check-luau.sh`, and
  `mapper --test-plugin` on each plugin. The installed app built a 360 m
  `city/city_grid` town headless with no plugin problems.
  - Fence posts no longer z-fight: block-back yard outlines have edges of a
    few millimetres or centimetres, which stood a second post in the first
    or a post against a rail's side. The fence now drops corners within
    12 cm of the one before (`lot.luau`; two `coincident` tests).
  - Overlaps from that town's audit, fixed (the 360 m town now audits
    clean):
    - Lots 3 cm over each other: `near.yield` kept a lot whole when the
      cut left a millimetre sliver; it now drops slivers.
    - A no-garage house on a narrow lot reached into its driveway lane;
      the drive now starts at the house wall.
    - Planters were given 0.7 m of room but a rotated 1.4 m block reaches
      1.0 m, so neighbours overlapped; and yard trees take a random yaw so
      their canopy facets do not line up with fire escapes.
  - Balconies and fire escapes are as wide as a bay, but only the bay's
    middle was checked against a neighbour's wall, so one beside the end of
    a taller party wall put its slabs on that wall (midtown `city_fill`
    seed 4). Both now need the whole span clear; `filled_blocks_do_not_z_fight`
    covers six draws of each district.

- Towers, house types and block interiors (Dec 11, 2026).
  - Downtown towers are composed as base, shaft and top: masonry with
    piers, glass curtain walls, or stepped setbacks, with a mechanical floor
    on tall towers (`plan.tower`).
  - Houses pick ranch, cape, colonial, foursquare or bungalow
    (`lib/lot/house`), with porches (plain geometry), attached garages with
    garage doors, and chimneys.
  - Midtown and downtown block interiors get yards, gardens, courts and
    parking (`lib/lot/backs`).
  - Fire escapes go on back walls.
  - Street name signs stand at intersections, as a road prop slot.
  - Seven more Modeler stand-ins: fire_escape, chimney, garage_door,
    bin_store, bike_rack, clothesline and street_name_sign.

  Supporting changes:
  - `facade.front` picks the door wall; `city_fill` sets it to the street
    edge.
  - `shell.luau` was split into `building/near` and `building/far`.
  - The art converter drops hidden base faces and keeps coplanar faces
    4 mm apart.

  `tests/art.luau` covers all of it, and all 198 plugin tests pass.

- Generic art dresses the city (Dec 11, 2026). Fourteen stand-in models were
  made in Modeler: rooftop, facade and lot pieces, flat colours, under 600
  triangles each, now in `builtin/std/art/`, read by `assets.mesh`; `@std/art` places them
  as pieces.
  - Flat roofs with `clutter` get stair huts, water tanks, condensers,
    vents and dishes instead of grey boxes.
  - The new `facade.fittings` adds balconies, window units, a shop sign and
    a door lamp.
  - The new ground items `shed`, `mailbox`, `picnic_table` and `dumpster`
    are placed in house yards and behind midtown and downtown buildings.

  Slots and `props` still replace all of it. `tests/art.luau` covers it,
  and the coincidence tests pass: the converter moves coplanar faces apart,
  and fittings keep off wall ends and neighbours. `street_name_sign` is
  modelled but not placed yet.

- Streets that bend (Dec 11, 2026). The new generic native
  `geo.streamlines` (`src/geom/streets.rs`) traces evenly spaced lines
  through a blended tensor field, after Chen et al. 2008. The field's
  elements are `grid`, `radial` and `along`, plus a heightfield's contours and
  noise; finer levels are traced after coarser ones. Then it tidies:
  - Dead ends reach on to the next line.
  - Near-miss ends snap onto the line.
  - At two crossings nearer than `min_gap`, the finer line goes.
  - Short stubs are cut.

  The city plugin adds two ops on top of it:
  - `road_streets` grades the lines at their crossings, as `road_grid`
    does, and draws them.
  - `city_streets` also cuts dead ends back, crosses big blocks with a
    street (`max_block`) and fills the blocks through `ops/town`, now shared
    with `city_grid`.

  Fixed on the way:
  - Pieces that `net.draw` and `net.cut` make drop bends within 0.4 of the
    radius of a new end. Each piece now takes the radius that fits,
    checked with `curve.new`.
  - Suburb cul-de-sacs keep 26 m from intersections.
  - Ops run inside a plugin test share the test's 300 s instead of 20 s
    each.

  Checked: 4 Rust tests and 4 plugin tests for streets, the whole plugin
  suite (191), check-luau, docs, reference, agents_md and format tests, and
  clippy (no new warnings). Installed app: a 560 m `city_streets` town on 22 m
  hills built in 2.5 s with 479 entities and no roads-report warnings, every
  block filled. The `city_grid` smoke test still takes 1.7 s.

- Tiled terrain, phase 1 (Dec 11, 2026; `src/heightfield.rs`, design in
  [terrain research](docs/terrain-research.md)). Terrain keeps its base grid
  and gains sparse finer `tiles` (32 cells, half to a sixteenth of its
  spacing, down to 0.25 m) where edits ask for detail: a brush at an eighth
  of its radius, road levelling at 0.5 m (only tiles a road's reach meets),
  a carved channel at an eighth of its width. Tile heights sit on a 2 mm
  lattice, predicted, varint- and zstd-coded, one string field per tile.
  Holes are per tile cell, so tunnel mouths open at tile resolution. The mesh
  pins fine border vertices to the coarse surface (unit test samples the
  seam: no cracks), has per-vertex normals, and `terrain.ground` reads it
  exactly. New native `terrain.pieces` cuts a ring along the drawn triangles
  at every level, skipping refined cells nobody edited; draped grounds use
  it (the old MOST-capped cut is gone). `terrain.grid` takes a `reach`.
  `.heights` export resamples at the finest spacing. Fixed on the way:
  `terrain.under` fanned non-convex outlines (now ear-clipped; at 0.5 m
  samples landed in the spilled fan and raised terrain through grounds),
  and scatter read indexed meshes as triangle soup. Levelling walks samples
  once with bucketed road pieces; generators find terrains lazily. Checked:
  all 158 lib tests and plugin suite, workspace tests, check-luau, docs and
  agents_md tests; the format test fails only on `../slopkit`. On a copy of
  `~/Documents/city.map`, `road_conform` refined every road at 0.5 m for
  +423 KB (1.90 to 2.32 MB) and the city renders cleanly. Debug-build plugin
  tests are slower (hilly town about 10 s, draped lot about 4 s, against
  20 s limits) and can time out on a loaded machine. The editor viewport
  draws the same evaluated mesh, so it shows the tiles.
- Terrain phase 2 (Dec 11, 2026): `terrain_simplify` folds tiles back,
  brushes refine bicubically, `terrain_heights` and `terrain.samples` write
  and read world grids, and `mapper_terrain::TerrainLod` draws exported
  heights with CDLOD (`heights.rs` selection, `cdlod.rs`, `cdlod.wesl`).
  The snapshot example drew a 513² test field with a hole: no cracks once
  morphing starts past the farthest finer patch, 2 ms a frame at
  2560x1440. `src/heightfield/` and `src/geom/terrain/` were split by job.
  `.heights` export resamples tiles to one grid.
- The editor viewport draws terrains with CDLOD (Dec 11, 2026):
  `crates/mapper_desktop/src/terrain_draw.rs` resamples each terrain (4096 a
  side at most, cached by its content) and spawns a `TerrainLod` in its
  frame, with painted layers blended in `cdlod.wesl`; the evaluated mesh
  stays as an undrawn pick child and viewport ray casts skip `LodPatch`
  entities. Checked in the installed app on a copy of the city map: the
  terrain, roads and grounds draw as with the old mesh, colour unchanged.
  Clicking the terrain selects nothing in the old build or the new one.
  Wireframe and procedural terrain surfaces still draw the mesh.
- City plugin slope awareness (Dec 10, 2026), verified on `~/Documents/city.map`
  (all six districts refilled, audit clean). Buildings sit at the ground in
  the middle of their front, not the lowest ground, so doors meet the
  sidewalk; a new building `plinth` (meters, drawn in `lib/building/plinth`,
  garages too) walls them down to the lowest ground so nothing floats; where
  a street climbs more than 1 m across a lot, `plan.lots` narrows lots (to
  8 m) so buildings step up the hill. Parked cars (road and lot models)
  pitch along the grade (`props.rotation`). Tests:
  `city_fill/buildings_step_up_a_steep_street_on_plinths` (old code: 18.6 m
  lots), `road_props/parked_cars_sit_along_a_climbing_street` (old: ends
  0.22 m apart). Backs cut into a hill: city_fill writes a building
  `grade` (ground over the floor at each corner) and the shell leaves out
  windows and service doors the ground covers, near and far
  (`buildings/a_wall_the_ground_rises_against_is_blind_under_it`; old shell:
  24 buried glass corners). Terrain no longer shows through draped grounds
  on bumpy slopes (the park on the city map had pale blotches): core
  `terrain.ground` now reads the triangles the terrain is drawn as (it was
  bilinear), new `terrain.grid` gives a terrain's cells, and draped grounds
  are cut along those cells and their diagonals (`drape.pieces`), so they
  lie their lift over the terrain everywhere
  (`city_fill/a_draped_park_never_dips_under_a_bumpy_terrain`, new helper
  `worst_drawn_poke` checks drawn triangles, not just outlines; old code:
  terrain 0.43 m over the grass). Ground items on a slope: fountains,
  monuments and kiosks stand on a level stone pad a step over the highest
  ground under them (the plaza fountain's uphill rim was buried), benches,
  planters, lamps and bollards on the lowest ground under them; street
  benches and bus stops stand on their lower end; a lot's built-in box cars
  keep each axle on the ground
  (`lots/items_on_a_slope_stand_on_pads_or_their_lowest_ground`; old code:
  rim 0.38 m under the paving). Walks steeper than 25% (the park paths
  climbed the 6 m road banks at 110%) are drawn as stone steps
  (`lib/lot/steps`, `lots/a_walk_too_steep_to_walk_climbs_in_steps`); a
  bank too steep for comfortable stairs gets a flight built out from its
  foot, no riser over 0.19 m
  (`lots/a_flight_up_a_steep_bank_is_built_out_from_its_foot`; before, the
  park's bank stairs had 0.33 m risers). `tests/format.rs` currently
  flags `../modeler/tests/dent_probe.rs`, outside this repo.
- Hilly city fixes (Dec 10, 2026), verified on `~/Documents/city.map` in the
  installed app (audit clean, `view_map` renders of the plaza and a
  boulevard corner):
  - Lots meet their sidewalks over crests and sags: `city_fill` outlines
    take the drawn street heights (the `lanes` data) every 6 m, and an
    undraped ground spans its outline from every edge (`drape.spanned`);
    items and plants stand on it.
  - Textured `view_map` draws the linked models a generator places under
    its owner (a plaza's lamps, benches, kiosks, trees).
  - `road_conform`/`road_grid`/`city_grid` take `bridge` (fill hollows into
    embankments) and `tunnel` (cut through hills instead of tunnelling).
  - A pond off a block's middle keeps its quay.
  - Generated lights (street lamps, tunnels, prefab copies) cast no
    shadows: 99 shadow-casting lamps plus an atmosphere lost the GPU
    (DeviceLost) on the city map; it now stays up with the atmosphere.
  - Roads meet their intersection plates at its height (a vertical curve
    at the setback left a ~9 cm step showing terrain across the mouth);
    st-z70-2 ends at 7.292 by a plate at 7.288.
  - The cloverleaf test no longer times out under load: plugin tests run
    under their own 300 s limit (`script::run_test`), not one op's 20 s,
    and the runner names any test over 5 s (cloverleaf 8.9 s, a draped
    lot 9.2 s in a parallel release run).
- KTX2 textures (Dec 10, 2026): linked models may use KTX2 textures as
  Modeler's `game` export writes them (BC7/BC5/BC4, zstd). The window's
  Bevy build has `ktx2`, `zstd_rust` and `jpeg`; `view_map` decodes KTX2
  (`src/texture.rs`: BC1/BC3/BC4/BC5/BC7 or RGBA8, zstd or none) and its
  tests read real Modeler exports. Basis Universal (`KHR_texture_basisu`)
  is not read.

- Parallel generators (Dec 10, 2026): per-entity generators build their
  entities on every core; a 381-building city builds in 1.7 s (was 3.5 s).

- Audit speed, street spacing, road links (Dec 10, 2026): the coincident
  check is about 18 times faster (see Speed below). Street furniture keeps
  apart across a road network (`lib/spacing`, shared with lots; test
  `spacing/street_furniture_keeps_apart`, which fails without it). Kinds may
  declare `links` (fields naming other entities): a road's `from`/`to`
  nodes count in its bounds, so plantings find roads with `ctx.near` and
  rebuild only for roads near them (`a_planting_reruns_for_a_road_near_it_not_one_far_off`).
- Neighbours and spacing (Dec 10, 2026): building walls a neighbour stands
  against (within 0.3 m) are blind stretch by stretch, cornices run only on
  free spans, a front against a neighbour moves to a free wall, and of two
  slightly overlapping footprints the later ID gives way. Plaza and
  waterfront fills keep items apart (`lib/lot/spacing`). Plantings read only
  what is near them (`ctx.near`), so far edits leave them cached. Evidence:
  `tests/party_walls.luau`, `tests/spacing.luau`, three more
  `tests/coincident.luau` cases, and a 36-block, 381-building city with no
  `coincident_faces` (it had 14). Its full build takes about 11 s, a cached
  one 0.7 s, and one building's change rebuilds in 0.5 s; the overlap check
  takes about 2.4 s of an audit. A jetty is walkable end to end
  (`shores/a_jetty_can_be_walked_end_to_end`). A separate grade native was
  not needed: `terrain.under` with drop 0 sets a terrain to a sloped polygon.
- No z-fighting (Dec 10, 2026): `audit_map` warns `coincident_faces` (faces
  facing the same way within 2 mm of one plane that overlap;
  `src/diagnostics/coincident.rs`, also `generated.coincident()` for plugin
  tests). Fixed what it found: placed pieces under uneven scale were
  composed with the X scale on every axis (`src/instance.rs`: jetty decks
  2.4 times too thick, piles 1 m long, in senses and export alike);
  `Draw:floor` fills a self-crossing ring once (sidewalk corners); new
  generic `ctx.near` (`src/generate/bounds.rs`, cached by area) lets a
  building see its neighbours: parapets are 0.2 m thick with a coping,
  cornices stop square at a neighbour and none run along a shared wall,
  doors have a 3 cm threshold; lamp arms sit under the pole top; crossing
  park paths are cut back; the fountain rim is mitred; car park decks are
  one solid inset from the outline, open over ramps and their walls, cores
  inset, and the surface lot has a hole for the car park. Evidence:
  `tests/coincident.luau` (every district, two building pairs, a beach
  marina), the test town audits with no `coincident_faces`. The Rampup
  integration was removed: it read an export format that no longer exists.
- Smaller export, vegetation, shores (Dec 10, 2026): the glb is
  `EXT_meshopt_compression` by default (`src/export/compact.rs`; `export_map`
  `compact: false` for plain buffers), read in Bevy through a `.mapper.glb`
  loader in `mapper_terrain` (`loader.rs`, `compact.rs`); collision is `MCL2`
  (meshopt vertices and indices). Hilly city glb 38.6 → 13.4 MB, collision
  7.55 → 1.95 MB, town glb 9.8 → 3.9 MB; a snapshot of the compact BSN
  differs from the plain one in 0.056% of pixels by more than 8/255.
  Simplification now groups triangles by UV map (`src/export/uv_map.rs`),
  about 1% fewer triangles. BSN writing moved to `src/export/bsn.rs`.
  Vegetation: a `planting` kind and generator (species, scatter, site in
  `lib/plants/`), a `plant` op, `plants` on `city_fill`/`city_grid`, a
  `plant` field on prop slots; placeholder trees and shrubs until Modeler's
  L-system plants are prefabs; plants also export to `NAME.plants.json`.
  Shores: `city_fill` `shore` (quay, beach, natural), `jetties`,
  `jetty_length`, `marina`; a solid `jetty` kind on piles; ground `surface:
  "sand"` and `shore`. Jetties take at most 40% of the open water ahead and
  keep 4 m from other decks, so a pond's do not cross
  (`shores/jetties_round_a_pond_stay_apart_and_short_of_the_middle`).
  Evidence: workspace tests, plugin Luau suite (vegetation 10, shores 8,
  quays 10), Luau check, clippy; renders of a beach marina pond, a park and
  a houses block. Since: generators read by area with `ctx.near`, plants
  share the ground generator's surface (`lot/drape`), and beaches and banks
  grade the terrain onto their own sloping outlines with the generic
  `terrain.grade(id, surfaces, margin)` (was capsules through `terrain.level`).
- Plugin kinds in the Inspector (Dec 10, 2026): selecting an entity of a
  plugin kind shows a section titled with the kind and its plugin, a field
  per property of its `kind_docs` schema (`crates/mapper_desktop/src/kind_fields.rs`,
  drawn by `ui/inspector.luau`); edits go through `selected.kind.<path>` and
  the plugin's schema, and a field left out is added when set. Designed first
  in the mapper HTML design (`plugins.js` `kind` slot). `src/collab.rs` and
  the desktop `tests.rs` were split by job. Evidence: 202 workspace tests,
  plugin Luau suite, Luau check and clippy clean; release smoke passed on the
  installed app. Not yet looked at in the window (screen access was not
  available); a building put over MCP into the open window is there to select.
- City gaps closed (Dec 10, 2026, round 3): bus stops come from where dress
  stands each prop; dead ends, ramp sidewalks and slip-lane pushes join the
  walk graph; interior walks never cut a wall (generic `geo.flood_trace`),
  room outlines are traced polygons, buildings with interiors get a
  `service` door (`service_door`), garages a stair core with stair walks,
  helix towers are checked against roads and grounds too, interior floors
  wear along their walks; quays are closed, mitred walls and promenades keep
  their width; wear paths combine as a union (no dark joints); a generic
  plugin `hooks.deleted` runs after `delete`, and the city's rejoins the road
  a deleted suburb split. Open: a ramp sidewalk joins its host by a straight
  segment; the garage stair core does not serve a split level's back half
  and is silently left out where it does not fit; road overlap uses the
  polyline, not the curve; floors age slightly overall with weather; very
  sharp quay bends (>120°) don't keep the promenade's width.
  Round 4 closed those: ramp sidewalk joins keep off carriageway paving;
  split-level garages get a gap stair core serving both halves, cores try
  every corner and mid-side and warn when none fits; helix overlap follows
  roads' curved centre lines; wear paths no longer scale with the recipe's
  age (floors stay their plain colour, plazas unchanged); promenades keep
  their width round any bend (`shore.offset`: round outer joins, inner
  crossings cut). Open: the host sidewalk still steps straight across a
  ramp's end; cores off the outline have no street door; a quay that
  doubles back across a block cannot be followed. Round 5 closed those:
  host sidewalks stop at the ramp's paving and follow the pushed kerb
  (`walks.edge_gap`); every stair core is reachable on foot from a door
  outside (`garage.stair_core` picks where cores go first); quays beside
  water grounds follow any shore through new generic natives `geo.boolean`
  and `geo.offset` (src/geom/rings.rs, Clipper2 via manifold_csg). Open: the
  drawn sidewalk still cuts where network.openings says, slightly apart from
  the walk; a `water_level`-only shore still uses the sampled edge (no
  contour native); a pond wholly inside a block leaves a hole the paved
  grounds ignore.
  Round 6 closed those: one ramp cut for drawing and walks
  (`road/ramp_gap`); all waterfront water goes one way, terrain shores via
  new generic `terrain.contour`, ponds via ground `holes` and new generic
  `geo.fill`. Open: islands in a terrain lake count as water; a closed walk
  round a pond leaves a small gap; `terrain.under` sinks under a ground's
  holes too.
  Since: `terrain.under` takes `{outline, holes}` surfaces and leaves the
  terrain in holes alone (city_fill passes grounds' holes); the automatic
  road join after remove/edit/refill joins roads that build alike as one
  (profile read along the join, furniture, name, group, hidden; radius and
  spiral only where they round something), so a suburb refill rejoins
  halves edited since. Tests: `quays/the_terrain_under_a_grounds_holes_is_not_sunk`,
  `road_edits/removing_a_crossing_road_joins_roads_that_build_alike`,
  `lots/refilling_a_suburb_rejoins_halves_that_differ_only_in_radius`.
  Islands in a terrain lake and the walk round a pond were fixed in
  a36d936 (both `quays/` tests pass).
- Plugin tests (Dec 10, 2026): new generic runner `src/testing.rs` runs each
  built-in plugin's `tests/*.luau` (named functions, each on a fresh map in
  the op sandbox; helpers in `tests/lib/` as `require("test/x")`;
  `MAPPER_TEST=text` filters). New generic natives for tests and scripts:
  `generated.meshes(spec)`, `generated.entities(kind)`,
  `generated.surfaces(spec, uv)`, `generated.export_error()`,
  `plugin.report(id, args)` and `plugin.check(kind)`. All of the city's Rust
  tests (105, ~4,500 lines in `src/generate/city_*_tests.rs` and
  `interior_tests.rs`) are now 107 Luau tests in `builtin/city/tests/`, plus
  the five city unit suites moved from `tests/luau/` (25); core keeps
  `tests/luau/` for `geo`, `curve` and `grid`, a generic export LOD test
  (`src/export/plugin_lod_tests.rs`, a throwaway plugin kind) and a generic
  script-op test. Each port was run and broken on purpose to see it fail.
  Evidence: `cargo test --workspace` (192 Rust tests; the plugin suite runs
  132 Luau tests in ~10 s, files in parallel), `scripts/check-luau.sh`.
- One plugin registry (Dec 10, 2026): `src/plugin/registry.rs` makes
  preinstalled (embedded) and installed plugins one `Plugin` type; the
  project's plugins in use (`registry::active`, set by `Workspace` on open
  and save, scoped per `shaping::apply_in`) give every op, hook, report,
  generator, kind, export and data file. The `builtin_*` functions and the
  separate listing paths are gone. Preinstalled plugins can be turned off
  per project (`disabled` in the project file; Settings and
  `manage_plugins`). Fixed on the way: installed plugins' generators never
  ran in the app, their reports and op checks were ignored, and their `lib`
  modules could not nest. Tests: `a_project_can_turn_a_preinstalled_plugin_off_and_on`,
  `an_installed_plugin_builds_its_kinds_with_nested_modules`.
- Export stores things once (Dec 10, 2026): generators build **pieces**
  (`Draw:piece`, `Out.piece`, `out.place { piece = ... }`), placed like
  prefab copies and stored once by export; the city's own props are pieces
  `city/<kind>`. Copies from 12 triangles up are shared (was 48). The glb
  merges corners within 20° (mean normal), stores each image once and writes
  numbers as their `f32`. Scene 0 is the whole map; each part and piece is a
  scene of its own, and the BSN has an entity per part and per copy with its
  `Transform` and a `WorldAssetRoot("NAME.mapper.glb#SceneN")` (Bevy 0.20's
  name; was one `GltfSource` for the whole glb). The 4x4 test town
  (`scratchpad render.py`): glb 14.73 → 9.81 MB, 370,322 → 235,659
  vertices, 21 → 13 images, 433 BSN entities. The snapshot example loads a
  `.bsn` through `jackdaw_bsn` like a game: 532 entities, and the picture
  matches the glb's (mean difference 0.004/255). Recipes gain `clear`
  (shows what is behind; blended in shader, views and glb): water is clear.
  Leftovers fixed: lake islands stay land with a quay; the walk round a pond
  closes; `terrain.under` keeps a ground's holes; roads that build alike
  rejoin after remove/edit (`road_remove` docs); a refilled suburb leaves no
  junction node. Not checked: a game loading the BSN with jackdaw's own
  `SceneNodeId` registered (a plain Bevy app warns it is unknown and goes
  on), or frame time on a quiet machine.
- Clean-up after the plugin and test rounds (Dec 10, 2026): an outside
  review's findings fixed: a map's project plugins are active before the map
  is read; the editor redraws when plugins change (`registry::changes`);
  a kind two plugins build is built once, the earlier plugin's; installed
  plugins cannot take a preinstalled id; plugin data lives on the active set
  (earlier wins, as everywhere); MCP reports run with the project's plugins
  and data; `plugin.report` nests at most 8 deep; `generated.export_error`
  checks a saved map in its own folder; plugin tests run with only their
  plugin in use; scoped overrides restore on panic; the `shape_map` schema
  says it lists only preinstalled ops. New generic `json.decode` and
  `json.encode`; the test helpers share `tests/lib/common.luau` (two
  hand-written JSON decoders gone). `surface.rs` and `export.rs` split under
  800 lines; clippy down from ~150 warnings to a handful of deliberate ones. Evidence: 216
  lib tests, workspace, Luau suite, export of a 3x3 town (walks one graph with
  garages and stair cores; dead-end avenue one piece), GPU plaza render, smoke
  on the release and installed app.
- City game data and loose ends (Dec 10, 2026, five parallel agents, merged):
  core joins same-named generator results across entities (lists
  concatenated, objects merged; `generate/cache.rs`), so every road, ground
  and building publishes its part. Exports: `lanes.json` (+ `crossings`),
  `walks.json`, `parking.json`, `transit.json` (`stops`, `routes`),
  `buildings.json`. Roads: walks (sidewalks, crossings, corners, footpaths),
  street bays, bus and tram stops with shelters (`bus_stops`, `tram_stops`),
  routes, signal timings and walk phases, level-crossing booms as their own
  meshes with pivots. Buildings: doors, rooms, interior walk graphs with
  stairs, garage bays and deck/ramp walks for every layout, `address`, helix
  overlap warning. Grounds: lot bays, plaza/park/promenade walks worn into
  the paving (surface recipe `paths`, generic area wear in the engine),
  addresses from `city_fill`, quays following the water's edge, suburb
  refills rejoining the outer road. Trams round roundabouts, poles and span
  wires at junction corners; sign font with lower case, punctuation and
  accents. Kerbs already had a far level (the note below was stale).
  Evidence: full workspace tests (201 lib), Luau suite, GPU renders (tram
  roundabout, plaza wear), an exported 3x3 town whose walks form one graph
  with its garages, stdio smoke on the release and installed app.
  (Its open items are closed in round 3 above.)
- City plugin gaps filled (Dec 10, 2026), built by five parallel agents and
  merged; generic pieces are Rust, city pieces Luau:
  - Core (Rust): the `delete` shaping op (ids, group or kind, with their cuts),
    `geo.skeleton` (straight skeleton of any simple polygon), and export
    instancing (`src/export/instancing.rs`: prefab copies of 48+ triangles
    written once as a shared mesh with a node per copy; core glTF, since
    bevy_gltf 0.20 lacks `EXT_mesh_gpu_instancing`).
  - Road revision ops `road_remove`, `road_split`, `road_join`, `road_edit`
    (`lib/ops/edit.luau`); `net.cut` and ramp re-hosting; `query.path` no
    longer treats ramps as roads.
  - Roads: `profile.bus_lane`, `tram` (and `tram` preset), `speed_bumps`,
    `rail` (level crossings), `traffic: false` (`footpath`, `pedestrian`),
    road_node `turnaround` with `bulb_radius`, kerb far level.
  - Districts `plaza`, `waterfront`, `suburb` (cul-de-sacs), parking garages;
    ground `items`, `drape` (lots follow the terrain), surface `plaza`;
    rippled procedural water.
  - Buildings: gable and hip roofs on any footprint, interiors on any
    footprint and with setbacks, room `use` with furniture sets, `garage`
    car parks with ramps (route-checked from entry to roof).
  Evidence: the full workspace suite (see the commit), Luau unit tests,
  `tests/stdio_smoke.py`. Not checked: renders of the new features, the
  hilly-city export measured with instancing, the editor window.
  Since: tram rails cross junctions between tram roads (not roundabouts:
  warned), and `garage.ramps` adds switchback, split, helix and auto layouts
  (straight stays the default, unchanged), each route-checked to the roof.
  Since: surface wear is generic. A recipe's `tracks` (bands along the
  surface: at, half, grime, polish, sink, rut, scuff, mottle) replace the
  engine's lanes and rut; `lib/road/wear.luau` says what a car lane (two tyre
  tracks and a drip) or a street without traffic (one polished path) leaves.
  Old `lanes`/`rut` recipes load as lane tracks. A unit test checks lane
  tracks against the old formula; a GPU render of a weathered avenue differs
  from the previous build by at most 9/255 in 4 pixels.
  (Water is clear since Dec 10, 2026; the automatic join and suburb
  refills: see round 6.)

- Scripts reach what MCP agents do (Dec 10, 2026): `map.find`, `map.patch`
  and `map.unset`, `map.world`/`set_world` (landing with the script's edits
  as one step through `Workspace::change_world`; not suggestable),
  `map.space` snapshots of evaluated geometry (`bounds`, `raycast`,
  `closest`, `ground`), `map.measure`, `section`, `route`, `spawns`,
  `assets` and `materials`, `drop` inside `map.shape`, `geo.untransform`,
  `terrain.height`, and a `selection` global (the editor passes its
  selection to tool runs; `script`/`plugin` ops take `selection`). MCP's
  patch and inspect filter now share `src/patch.rs` and `src/filter.rs`.
  Checked by `script::tests`, the API declaration tests, the full workspace
  suite and `tests/stdio_smoke.py` (a `shape_map` script that raycasts,
  patches and sets the world). Not checked by hand: an Inspector tool
  reading `selection` in the window.

- Modes are gone (Dec 2026): the viewport bar sits at the top right with
  Snap and Shading tool flyouts, and the tool column always holds the move,
  brush and entity tools, then each plugin's strips. A plugin strip with
  `"pick": true` (or a `pick:<tool>` action) makes its tool the active tool.

- The editor has Transform, Draw Brush, and Add Entity tools, with no modes:
  the active tool (a plugin's picked tool too) decides what the view does. Mapper
  supports shared editing through Iroh, Automerge snapshots, direct and
  suggested edits, participant presence, and Bevy BSN export.
- The sibling Modeler workspace supplies `scene_queries`, `scene_solids`,
  and `scene_raster`; the sibling `slopkit` repo supplies the UI kit
  (formerly `modeler_ui`), built on Bevy's headless widgets with no Feathers. Keep reusable geometry and rendering
  primitives there. Keep map collaboration, authored entities, and export
  policy in Mapper.
- MCP covers map edits, operation discovery, selection and history, readiness
  audit, geometry and solid measurements, cross-sections, spawns, routes,
  diagnostic views, file save, and export. On this Mac, Codex Desktop has a
  user-level `mapper` entry pointing at the installed app's headless service.

## Described UI (December 9, 2026)

Plugin and editor UI are moving to one vocabulary, slopkit's `element`: a UI
is an `Element` tree of plain data (popover, section, row, strip, button,
tool, number, text, toggle, choice, note, hint), drawn by slopkit and redrawn
only where it changes; buttons and fields report `ElementEvent`s.

Step 2 is done: Luau describes the same trees with `ui.<kind>{...}` (slopkit
`lua` feature), and a plugin's optional `ui` script returns a function per
place (toolbar, inspector, world, menus; see the plugins guide). A
plugin without one has its `contributes` turned into the same elements
(`desktop/plugin_view.rs`), so the toolbar, flyouts, strips (pick strips too) and the
Inspector and World sections all draw through one path, with actions
`run:`/`open:`/`pick:` and binds `<tool>.<param>`/`entity.<path>`.
Tools have icons (`icon`: an editor icon name or a plugin image). The houses
example is ported to `ui.luau`. Checked by unit tests (each place of the
houses script, script errors and the time limit in place, contributes and an
equivalent script giving the same tree) and, in the installed app on a
scratch courtyard project, the toolbar strips with tool icons and the
built-in Town flyout. Not yet checked by hand: the houses flyout, Inspector
section and picked tools in the window. A choice still steps on click (no
dropdown).

Step 3 (December 9): the World tab is a built-in Luau `ui` script
(`src/desktop/ui/world.luau`) over the same element path, with no Rust
panel code left for it. slopkit gained `slider` and `color` kinds (a drag
sends `Preview`, letting go `Change`), real dropdowns for `choice` and for
a `button` with `menu = true` (closed by Escape or a press outside), and
buttons with an icon and an `on` state, and a `divider` kind; roots stack
their tree at the panel's width, and numbers show six significant digits. Mapper gained `world.<path>` binds
(a preset group is filled in when one of its values is edited), the
`world:` and `toggle:` actions, `ctx.world`/`sunlit`/`flags`, and redrawing
described UI in place, so a drag goes on while readouts and the sun follow
it. Checked by unit tests (the script's binds per state, preset filling,
preview then keep, dropdowns, slider and colour events), `luau-lsp` on the
script, and by hand in a dev build: colour sliders, the Add atmosphere and
Rendering dropdowns, closing popups by clicking outside. Next: step 4, the
other panels.

Step 4: the Inspector and the Assets tab are built-in Luau ui
scripts (`crates/mapper_desktop/src/ui/inspector.luau`, `assets.luau`, required by
`editor.luau`). Rust gives them plain data (`ctx.inspector`, `ctx.assets`)
and takes back generic binds (`selected.<path>` with carried children,
`component.`, `skin.`, `cut_target.`, `run.`, `assets.search`) and
`editor:` actions (`crates/mapper_desktop/src/editor_ui.rs`); the old Rust field widgets
are gone. slopkit gained a `vector` kind. `Place::Assets` lets plugins add
sections to the Assets tab. ⌘S/⌘O and described-UI actions now run on the
main thread: a native file dialog from a worker thread deadlocked on macOS.
Checked by unit tests and `luau-lsp`; seen in a dev build: the Inspector
for a brush.

Step 5 (December 9): the rest of the window is described UI. The Scene
outline (`ui/scene.luau`, data in `scene_ui.rs`), the Settings dialog
(`ui/settings.luau`; `dialog.rs` is gone), the title bar (`ui/header.luau`,
`header_ui.rs`) and the status bar (`ui/footer.luau`, `footer_ui.rs`) are
editor-only places (`Where::Scene|Settings|Header|Footer`, each script given
only its own `ctx` field). slopkit gained `label`, `spacer`, `list`, `item`
(fold, check, end button, drag and drop), `dialog` and `ElementEvent::Drop`.
Redrawing is one path: a change sets `View::redescribe`, every drawn tree is
described again in place, `UiScript::place` keeps results by script, place
and inputs (a script runs only when they changed) and keeps each script's
sandbox loaded; selection, folds, visibility and edits no longer rebuild the
window (`SidebarKey` is only tab, plugins and an epoch bumped when trees come
or go). Measured on hilly-city, selecting from the outline: about 9 ms
release (was a full rebuild of 60-75 ms in debug; probe
`time_selecting_from_the_outline_on_hilly_city`). Checked by unit tests
(slopkit 34, desktop 37), `luau-lsp`; not yet seen in a window. The window is
built once: the viewport bar, tool strips, sidebar tabs, people and
suggestions are described places too (`ui/viewbar.luau`, `tools.luau`,
`tabs.luau`, `people.luau`), every place draws into its own holder, and a
change redraws in place, so nothing flashes. Brought back
in slopkit: key symbols drawn as icons in any text, menu entries with
`shortcut` and `checked`, `avatar` (colour from a seed), the `tab` button
variant, `label` icons, `list` without a frame and `item` rows lined up as
a tree.

Workspace split: the `mapper` binary is `crates/mapper_app`, the editor
window `crates/mapper_desktop` (with the bridge), and collaboration
`crates/mapper_network`; the core library stays the root package and depends
on none of them. A UI-only edit rebuilds `mapper_desktop` and relinks the
binary, instead of rebuilding MCP and network with it. `src/geom/` stays in
core: it uses `Project`, `EntityKind`, the script state and `generate::draw`,
so it needs those split out first.

## Cities and buildings (December 8, 2026)

Roads, districts, buildings with walkable interiors, rivers, tunnels, facade
slots and Luau scripts are driven through MCP. See [the city
guide](docs/cities.md) and [scripting](docs/scripting.md). Checked by unit
tests and headless renders only.

Plugins ([format](docs/plugins.md)) install per user and are enabled per
project. Settings (Project and Plugins pages, staged edits, close warning,
undoable removal) and tool placements (`place`: toolbar, inspector, world,
menu) are built and were checked by hand in a scratch window: the dialog flow,
Done writing `mapper.project.json`, and the toolbar button running Terrace.
Plugin icons (`icon`, PNG or SVG, shown in Settings) and `contributes`
(several toolbar buttons with subtool flyouts, strips, Inspector and World
sections, File entries; see [plugins](docs/plugins.md)) compile and pass the
manifest tests (`cargo test --lib plugin::`), but **were not looked at in a
running window**: check the Settings icon and fallback, the flyout, strips and
the Inspector section and its fields by hand (sections now have `fields`:
toggle, choice step and text controls whose values every run of the tool uses;
the values and their parsing are unit-tested), then run
`scripts/install-macos.sh`. The Bevy parts of this (flyouts, strips, section
fields) were laid out from a mock, and `../modeler/design/mapper` has no
flyout or strip yet: update the design to match. Also built on top, not yet seen in a window: toolbar flyout `fields`, Inspector
`bound` fields (edit the selected entity), `view` menu entries, the Run section (Update, Detach,
Remove) in `src/desktop/runs.rs`, and the built-in `city` plugin in the same
registry (Town and Fill all blocks tools, icon, listed as built in). Since then: picked plugin tools run on a
viewport click or drag, setting text fields keep values as you type (bound ones
on Enter or leaving the field), selecting an object a run made shows its Run
section, and `list_plugins` lists built-in plugins (`builtin: true`). None of
this was seen in a window yet (tools run with defaults; use `shape_map`
for settings), a run's Update/Detach/Remove in the Inspector, project name in
the title bar, zip import. Runs are recorded in the map (hidden from the
outline) and can be updated, removed or detached over MCP.

**Checked:** a four-block midtown (avenue, streets, `city_fill`) drawn by the
GPU snapshot, street level and aerial: kerbs, lane marks, crosswalks and
facades look right; some marks near the camera show stepped edges. **Not yet
checked:** the city in the editor window, or in a game, including stair
climbing, lamp brightness and large-map frame rate in play.

**Open limits**

- No editor UI for any of it. **Wanted later:** drawing
  and editing roads by hand, designed in the HTML first
  (`../modeler/design/mapper/index.html`).
- Props are built-in low-poly models, not warned about; replace them with
  real ones from Modeler through `profile.props`.
- Interiors: handrails and furniture are opt-in placeholders; separate step
  boxes (0.17 m).
- Export is lighter and has levels of detail (2026-12-09; [format and
  levels](docs/mcp.md#levels-of-detail-collision-and-heights-in-a-game)).
  Collision is welded and simplified within 3 cm per entity; drawn meshes lose
  flat-run corners (2 mm) and share vertices; kinds may declare `far` (city:
  buildings from 200 m, a stand-in of tiers, panes and roof the generator
  emits with detail `far`; roads and road nodes from 250 m, simplified), one
  pair of nodes an entity with `mapper_lod` extras that `MapperTerrainPlugin`
  turns into `VisibilityRange`s; `.heights` flags terrain `holes` cells (one
  byte a sample, which old files already had as zeros). Mesh patches have
  `detail` and `d:emit` a fourth argument. `src/export.rs` split into
  `src/export/`; generic `src/geom/simplify.rs`. `examples/hilly-city` (4x4
  blocks) measured with the same release-binary MCP export: glb 77.8 MB to
  56.8 MB (near 36.8 MB, far 7.5 MB, terrain and the rest 8.5 MB), collision
  38.5 MB to 7.55 MB, 376 hole cells flagged; snapshot renders against the old
  export differ in 0.00 to 0.31% of pixels close up and 2.4% at 640 m. Frame
  time (snapshot example, 2560x1440, M3 Pro) was not measurable: other
  processes held 4+ cores, and before and after alternated between 11 and
  26 ms. Open: retime on a quiet machine (`SNAPSHOT_TIME=1`); a 4x4 city has
  ~500 glb nodes and ~3,800 primitives now (was 1 and 1,388), which may cost
  CPU per frame; repeated pieces are not instanced (only
  17% of triangles repeat by translation, at ~59k nodes); terrain normals are
  flat, so its vertices are barely shared (8.5 MB). Evidence: `cargo test
  --release --lib` (137), `--test docs`, `--test mcp_contract`,
  `stdio_smoke.py`, `cargo test -p mapper_terrain`; `export::budget_tests`
  (ignored) measure the city. Not run: `scripts/install-macos.sh`, the editor
  window.
- Interchanges: a sidewalk meeting a sidewalk-less ramp now tapers away round
  the curb (the paving wedges are gone, checked in a GPU render). Two-lane
  roundabouts let an inner-circle exit cut across the outer circle at the
  exit, as real ones do, with no spiral markings to show it.
- Interchange rough edges fixed (2026-12-09): roundabout lanes keep their own
  circle from a curve in to a curve out (`lanes.circulate`); a cloverleaf
  loop's lane now runs the whole weave to the next loop's exit (it was 45 m
  plus a 20 m taper of a 118 m weave, so the lane pinched to 0.59 of its width
  mid-weave), with `merge.leave_lane: 0` on that exit; exit signs name their
  destination (`merge.sign`, else the road's `name`, else its ID) in a stroke
  font, now reading the right way round (the pixel EXIT was mirrored).
  Evidence: `cargo test --release --lib` (129 pass; the cache timing test
  failed once at load 42 and passes alone), the Luau suite (`font.luau` new),
  new tests for the roundabout circles, the weave (length, one full-width lane,
  equal offsets, no lane crossings) and sign destinations; `view_map` renders
  of a roundabout (with its exported lanes plotted), a cloverleaf weave and
  both interchanges' signs. Not installed: the shared checkout held other
  sessions' unfinished work.
- Generators are the only lowering (2026-12-09): roads, buildings, interiors,
  grounds and stunts are built by the Luau generators in `builtin/city`; the
  Rust lowering (building, interior, lot, stunt, props, font, road cross/kerb/
  marks/dress/junction/lanes, `Network::build`) and the parity checks are
  deleted. `cargo test --lib city` (34) and `--lib generate` (7) pass, and
  `cargo build --release --features desktop` builds. The full suite and smokes
  are not yet rerun on this change. Open: the typed kinds out of core
  (`docs/generators.md` steps 5 and 6).
- City authoring ops are Luau ops of the `city` plugin (2026-12-09): `road`,
  `road_junction`, `road_interchange` (diamond, cloverleaf), `road_route`,
  `road_conform`, `city_fill`, `river`, `building_interior` and `weathering`
  live in `builtin/city/ops/` with the same names and arguments; plugins may
  declare `ops` in `plugin.json`. Route search, conform, river beds and blocks
  are generic Rust natives in `src/geom/` (`terrain.route`, `terrain.level`, `terrain.carve`, `geo.faces`). Evidence: `cargo test --lib`
  (112), `--test docs`, `stdio_smoke.py` on a release desktop build, and the
  old and new release binaries give identical maps (to 1e-3) for 12 scenarios
  (crossings, roundabouts, both interchanges, route, drape, river and tunnel,
  grid with weathering, interiors). Differences: `city_fill` layouts differ
  for the same seed (seeded `math.random` replaces the Rust generator); bad
  arguments to city ops fail when applied (`op N: ...`) rather than when the
  request is read. Not run: the full `cargo test --features desktop`.
  Open: the typed kinds out of core (`docs/generators.md` step 5).
- City plugin no longer needs build scripts (2026-12-09): `city_fill` sinks terrain (`terrain.under`) and seats buildings, `road_grid` and `city_grid` build graded grids and whole towns, `road_interchange` fits itself, `plugin_report` warns about 3 to 5.5 m crossings, built-in props are the defaults. Evidence: `cargo test` (116 lib, 30, 1, 1), three smokes on a release build, one `city_grid` op builds the hilly vignette (60 roads, 16 blocks, 7.1% steepest, no warnings), installed. The running window keeps the old plugin until reopened.
- Rust is road-free (2026-12-09): `src/roads` and `src/native.rs` are gone. Generic natives live in `src/geom/` (`geo`, `curve`, `terrain`, `grid`, `stone`); `conform`, `route`, blocks and the `roads` report are Luau over the shared `road/network`. f32 emulation is dropped from the Luau, stale Rust comments removed, `dress`, `cross` and `net` split, and Luau unit tests run from `tests/luau/`. Evidence: `cargo test` (111 lib, 30, 1, 1), the three smokes on a release build, installed app. Kerb native measured: cold 2.1 s with it, 4.1 s without, so it stays as `stone.course`.
- Core no longer names roads in tools, export or presets (2026-12-09):
  `plugin_report` replaces
  `inspect_roads`, `exports` in a generator declaration replaces the hard-coded
  `lanes.json`, and plugin `*.json` data files replace `road_presets`.
  `map.blocks()` is now `roads.blocks()`. The `road:` material prefix and
  `mapper_road` glTF extra stay: they are saved and exported formats.
- Road presets are data (`builtin/city/lib/road/presets.luau`, and `roads.json`
  in a plugin).
- `src/desktop.rs` is far too large. Road drawing is Luau in
  `builtin/city/lib/road/` (`network`, `axis`, `junction`, `cross`, `kerb`,
  `marks`, `dress`, `lanes`); the ops and the `roads` report read the network through the same Luau module.
- Core is city-agnostic (2026-12-09): `src/city` and the typed kinds `Road`,
  `RoadNode`, `Building`, `Ground`, `Stunt` and `GroundSurface` are gone.
  City entities are `EntityKind::Custom` (same JSON). `builtin/city/plugin.json`
  declares per kind a schema (checked on every write; its defaults filled in
  on read), `about` and an example (what `describe_op` shows) and `solid`
  (export collision); `builtin/city/validate.luau` checks cross-field rules.
  Prefabs are `src/instance.rs`, lowering `src/generate/lower.rs`, procedural
  surfaces `src/procedural.rs`; the plugin's Rust natives and `plugin_report` (`roads`)
  are the generic natives in `src/geom/`. Evidence: `cargo test --lib` (113, with a new test of the
  rejected values and defaults), `--test docs`, the MCP discovery tests,
  `cargo check --features desktop --tests`, the release desktop build and
  `stdio_smoke.py`. Not run: the full `cargo test --features desktop`.
  Changed: error texts name the field (`profile.lane_width is out of range`);
  unknown top-level fields of a city entity are kept rather than dropped.
  Open: the desktop inspector reading a plugin kind's schema.
- The headless views need `../modeler` at the commit "Let a shade result leave
  a pixel clear" or later.

## Open friction from that trial

- Done: a Cuts section in the Inspector (tick the solids a cut carves; compiled,
  not yet clicked in the window) and `view_map` `cut` (a section plane that
  takes roofs off or opens a wall; checked with a unit test and one render).
  `view_map` already had a free `camera`.
- Route failures now name the obstacle that cuts the route first (`blocks the
  route: ...`), then the rest (`also stopped: ...`). The change is in the
  sibling Modeler's `scene_queries::walk::leg`, committed there as 91bc8c1e.

## Speed: where Rust would help (Dec 10, 2026)

Measured on a 36-block city with 381 buildings (release build):

- Audit: the coincident-face check took 5–6 s of every audit. It now
  rejects pairs by box before clipping, spreads plane buckets over every
  core (`src/parallel.rs`) and remembers the last scene: 0.3 s, 30 ms
  unchanged. A whole audit is 0.3–0.6 s (was 6–22 s).
- Generation, cold: buildings about 3.5 s, roads about 1.7 s, the rest
  negligible. Cached rebuilds are under a second.
- Done: per-entity generators run their stale entities in batches over
  every core, a Luau VM per batch (`generate::run_spread`, with the
  caller's plugins in use on each worker): the city's full build went from
  3.5 s to 1.7 s, the same output as a serial run (cache test).
- Done (Dec 11): roads run as 8 shards side by side (`"shards": true` on a
  generator, `ctx.shard()`; `docs/generators.md`). Each shard solves the
  network (~2% of the build) and draws every eighth road and node; it
  dry-dresses only the earlier roads that chain to its own, so props make
  room exactly as in a serial run. `spacing.keep` now files kept props in
  5 m cells (it scanned every prop kept on the network, quadratic). The
  `speed` benchmark (5,932 entities, same count): cold 2.13 s before, 1.83 s
  serial with the cells, 0.75 s sharded. `city_grid` reads the blocks and
  streets once and clears once for all its blocks (5x5 hilly town op 1.69 s
  to 1.56 s; each block's layout, about 30 ms, is most of what is left).
  Installed; the installed app builds
  a hilly 5x5 `city_grid` headless (372 entities, roads report no warnings).
- Luau-spawned tasks are not needed: a VM is single-threaded, a task would
  copy its inputs into another VM, and results would arrive in any order.
  Parallelism belongs where jobs are already independent (per-entity runs,
  export levels, checks). Heavy geometry is already Rust natives
  (`geo.boolean`, `geo.fill`, `geo.skeleton`, `curve`); where a script calls
  one many times in a loop, a native taking the whole list is the cheaper
  fix.

## Boundaries for follow-up work

- Mapper detects unsupported rotated brush cuts. The Object-mode milestone
  deferred Terrain, Texturing, Mesh Edit, and additional brush drawing shapes.
- Linked-model senses evaluate supported static geometry. Route checks use
  sampled authored collision. Ownerless mesh colliders lack a geometry
  source, and open meshes provide surface measurements without solid volume.

Re-check the current workspace, active map, and registered MCP tools before
resuming. Record the next verified outcome and any specific blockers here.

## Map file size (history)

- Cause of a 31 MB `.map`: each terrain edit rewrote the whole heights list as
  one field, and Automerge kept every copy. Lists over 512 numbers are now
  stored in 512-number chunks (floats as their shortest `f32` text), so an edit
  keeps only the chunks it touched. Old files read fine and convert on edit.
- `save_map { compact: true }` squashes history, keeping 50 edits for undo.
- Tests in `src/collab.rs` cover growth per edit, old-format reads and squashing.
- Measured (Dec 11, release, headless): 800 m terrain 375 KB; plus a 5x5
  hilly `city_grid` 1.53 MB; each `terrain_sculpt` then adds about 14 KB
  (100 sculpts: 3.10 MB); `save_map {compact: true}` gives 1.42 MB.

## Racing and placing stunt pieces

- `stunt` now depends on `city`. `stunt_place` and `stunt_chain` align a piece to a road's heading, grade, banking and width; `start_grid`, `checkpoint` and `race_course` kinds and the `race_course` op lay out a course and publish one `race` data list (docs/stunt.md, docs/race.md).
- Checked: stunt tests (18), workspace, Luau check, installed-app run of a race road with a placed kicker, a chain and a six-gate course (audit clean apart from a half pipe deliberately placed over the finish gate).
- Also: a piece put at a distance lifts 6 mm off the road; `stunt_chain` with `follow` curves with the road; `race_course` lays a start line (`<id>-cp-0`, index 0, `start`) unless `start_line` is false.
- Open: nothing here has been looked at in a render; a followed chain is still made of straight pieces.
- Render review (race road, kicker, start line, tunnel portal, footbridge, mid-block crossings and refuge islands, rendered headless): they read as intended. One fix: a placed half pipe is now as wide as the road (its `flat` is the road width less its two walls) instead of overhanging both edges. Lay-bys and the red/white kerb of a banked race road at speed were not checked close up.
