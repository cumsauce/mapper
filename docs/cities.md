# Cities, roads and buildings

How to build with `shape_map` and `edit_map`. Everything here is an authored
entity or an operation that writes them; editing one regenerates its geometry,
in an open window too. Call `describe_op` with `road`, `road_node`, `building`,
`ground` or `instance` for every field. Tool basics are in
[the MCP reference](mcp.md).

Roads, buildings, interiors, grounds and stunts are built by the Luau
generators of the built-in `city` plugin (`builtin/city`), the same way a
plugin builds its own kinds ([generators](generators.md)). To change how they
look, edit or override those scripts; the authored data stays the same.

- [Order of work](#order-of-work)
- [Reusable blocks](#reusable-blocks)
- [Roads](#roads)
- [Intersections, ramps and routes](#intersections-ramps-and-routes)
- [Revising roads](#revising-roads)
- [Buildings](#buildings)
- [Districts](#districts)
- [Rivers and tunnels](#rivers-and-tunnels)
- [Stunt pieces](#stunt-pieces)
- [Check and export](#check-and-export)

## Order of work

1. Terrain (`terrain_create`, sculpt), then any `river`.
2. Roads, junction controls and interchanges.
3. `road_conform`, again after any road change.
4. Buildings, by `city_fill` or one at a time.
5. `plugin_report` (`roads`) for warnings, `view_map` to look, `audit_map` before export.

Or in one call: [`city_grid`](#a-whole-town-at-once) does steps 2 to 4 over a
terrain, and `road_grid` steps 2 and 3.

## Reusable blocks

Build a master once, off to the side, and `group` it. Then
`{"op":"prefab_place","id":"lamp-1","prefab":"lamp","at":[4,0,2],"yaw":0}`
places a live copy (an `instance`); editing the master changes every copy.
Brushes, meshes, models, lights, colliders and other instances are copied, and
cuts stay inside the copy.

## Roads

`shape_map` `road` adds a road through world points:

```json
{"op":"road","id":"main","preset":"avenue","points":[[-100,0,0],[0,0,0],[80,0,60]],
 "radius":40,"furniture":[{"prefab":"lamp","spacing":18,"offset":0.5}]}
```

- Presets: `alley`, `street`, `avenue`, `boulevard`, `highway`, `dirt`,
  `track` (one lane of dirt), `race`, `cobble`, `rail`, `tram`, `footpath` and `pedestrian`. `profile` overrides any field: 1 to 12 lanes of
  1 to 10 m, parking, bike lanes, median, sidewalk. Traffic keeps right.
- Road surfaces are drawn by shader, not stored as pictures: tiling materials
  with lane lines, markings and weathering computed over them. A road whose
  `asphalt` is an image file gets no markings; use a `#RRGGBB` color or a
  `mat:` library material.
- `profile.weather` (0 to 1, default 0.4) ages roads and intersections: tyre
  marks, oil, dust, cracks, repairs and faded paint, with matching relief and
  shine, and chips and shifts kerb stones. `wear` fades paint alone, `grain` mottles, `ruts` presses wheel
  tracks, `traffic_marks: false` keeps lanes unmarked (a street without traffic
  gets one polished path down its middle instead: `lib/road/wear.luau` says
  which wear tracks each leaves) and `shoulder` adds a
  gravel verge that fades into the ground (solid without the plugin; run
  `road_conform` so the ground meets it). A building's
  `facade.weather` (default 0.35) adds grime and rain streaks.
- `{"op":"weathering","amount":0.8}` sets every road's and building's weathering
  at once (or just `ids`): 0 is new, 1 badly worn, with ragged and flaking
  paint and grimy edges.
- `race`, `cobble` and `rail` presets are built entirely from the two
  extension points below, as any other kind of road can be.
- `profile.layers` lays more over the surface, later over earlier: `shape`
  (`rect`, `ellipse`, `triangle` with `points`), `across` meters measured
  `from` the `center`, `left` or `right` edge, `along` meters (negative from
  the far end), `every_along` / `every_across` `[period, length]` repeats,
  `slant`, `color`, `opacity`, `material` (a road holds four), `height` (shading
  only), `roughness`, `metallic`, `wears`. For example hatching:
  `{"across":[-2,2],"along":[10,30],"every_across":[1,0.3],"slant":1,"color":"#ffcc00"}`.
- `profile.sweeps` runs solid box sections along the road (barriers, rails,
  sleepers, kerbs): `across`, `width`, `bottom`, `height`, `material`, and
  `every` `[period, length]` to break them up.
- `profile.bus_lane`: `true` makes the outermost lane each way a bus lane; a
  number adds a bus lane that wide each way, between the parking and bike lanes
  and the traffic (the road widens by twice that). Bus lanes are painted
  red-brown with BUS lettered every 60 m, and `lanes.json` marks them
  `"bus": true`. An added bus lane may turn right too.
- `profile.tram: true` (the `tram` preset has it) lays grooved rails, as paint
  in the road's surface, in the innermost lane each way, with `tram_pole`s both
  sides every 30 m carrying a span wire and a contact wire over each track.
  `lanes.json` marks those lanes `"tram": true` (cars share them).
  At a road_node where two or more legs carry trams, the rails run on across
  the junction along the tram lanes' ways through it: straight on, and the turns
  lanes.json allows between tram legs, curved. They are painted into the
  junction's pavement like the road's own rails, and the contact wire runs on
  over the straight ways. Where only one leg has trams, the rails end at the
  junction. Rails are not laid round roundabouts: a roundabout with a tram leg
  is warned about.
- `profile.speed_bumps` (meters apart, 0 for none, at least 10) puts solid humps
  across the carriageway, 0.08 m high and 3.5 m long with white chevrons, kept
  15 m clear of the road's ends. They are geometry, solid in a game.
- `profile.rail: true` marks a railway (the `rail` preset sets it). Where it
  meets other roads at a road_node the node is a level crossing: the rails run
  on across the road in infill panels, each road approach gets a `crossbuck`
  and a raised half barrier (`rail_barrier`) on the driver's right, and a stop
  line but no crosswalk. Road lanes go on across; railway lanes, marked
  `"rail": true` in `lanes.json`, only join railway lanes and are not for road
  vehicles. Rail roads made before the marker existed are still drawn as
  plain roads at their intersections: set `profile.rail` on them.
- `profile.traffic: false` (the `footpath` and `pedestrian` presets) makes a
  way nothing drives on: its lanes only give its paved width, and it has no
  lanes in `lanes.json`, no signals, stop signs, speed signs or crosswalks.
  `footpath` is a 2.5 m path without curbs or markings and lamps every 50 m;
  `pedestrian` a 6 m paved street with flush 4 m sidewalks, trees and benches,
  and bollards across each end (any traffic-free way 4 m or wider gets them).
- A road_node's `control` may be `turnaround`: at a dead end (one road) it
  draws a round bulb of `bulb_radius` (default 10 m, to the curb) with curb and
  sidewalk like the road's, in place of the square end, and each lane arriving
  there loops round the bulb back into the other direction. On a node with more
  roads it is drawn as `none` and warned about.
- Kerb stones are the near level of detail only; the far level (export) draws
  a plain kerb strip of two quads a segment in their place.
- `road_interchange` takes `kind`: `diamond` (default) or `cloverleaf`, which
  joins two highways with eight ramps and needs a few hundred meters of each
  past the crossing (`loop_radius`, default 45). A ramp between two roads has
  `merge.leaves`, a point beside the road it leaves, and its lane reports
  `leaves` and `beside`; `merge.leave_lane` sets that end's lane length
  (default `lane`). A cloverleaf loop's lane runs on past the crossing to the
  next loop's exit, so the two share one weaving lane and that exit adds none.
- A host's sidewalk stops where a ramp comes in and runs round its slip lane.
- Roundabouts circulate as many lanes (up to three) as their widest approach.
  Each approach lane keeps to its own circle (the left lane the inner one)
  from a curve in to a curve out at its exit.
- Exit signs name where the exit goes: the ramp's `merge.sign`, else the road
  it leads to by name (`road` takes `name`), else that road's ID without the
  segment number (`hw-2` reads HW). They are lettered in a stroke font, sized
  to the name (cut at 20 characters).
- Roads dress themselves: lamps and speed signs, and on wide enough sidewalks
  hydrants, bins, trees and benches (`profile.dressing: false` leaves these
  out). Edges 1 m or more above the ground get barriers, and decks 3 m up get
  piers, kept off roads below. `profile.props.<kind>` takes `prefab` or
  `asset`, `spacing` and `off` for `lamp`, `tree`, `bench`, `bin`, `hydrant`,
  `speed_sign`, `bus_stop` (only when listed), `barrier`, `pier_column`,
  `pier_cap`, `tram_pole`, `crossbuck` and `rail_barrier`. A model stands with its origin on the ground and +Z toward the
  road; a barrier runs along X with `spacing` its length, a pier column is 1 m
  tall and stretched to fit, and a cap is 0.8 m tall.
- Lamps carry a warm point light (`profile.lamp_light` lumens, default 8000;
  0 for none). Headless views do not show it; a large map has many lights, so
  check the frame cost in the game.
- Also automatic: manhole covers and drains, dropped curbs at crossings,
  `exit_sign` and `crash_cushion` at exits, `bollard` by wide sidewalks'
  crossings, `ped_signal` at signals, `yield_sign` at roundabouts and
  `utility_pole` with wires along dirt roads. Only when listed: `parked_car`,
  `cone`, `roadwork` (and `bus_stop`). `along: [from, to]` limits a listed kind
  to a stretch of the road.
- Every kind has a built-in low-poly model (lamps, trees, benches, signs,
  exit sign, crash cushion, parked cars and the rest), so nothing needs a
  prefab. `profile.props.<kind>` swaps one for your own, or `{"off": true}`
  removes it.
- `profile.round_back_corners` rounds the back of sidewalks at corners.
- `road` with `drape: true` follows the ground however steep. Add
  `max_grade` (rise over run, such as 0.08) to cut crests and fill dips.
- `profile.bank` tilts the road into its curves by up to that many degrees.
- `profile.signal_prefab` and `sign_prefab` stand your own group at each
  approach in place of the plain signal or stop sign, facing local +Z towards
  arriving traffic.
- Roads join what they cross or end on within `snap` meters, splitting existing
  roads. Roads 3 m or more apart in height pass over each other, on piers where
  they stand over terrain. A road does not intersect itself.
- Each middle point becomes a straight, clothoid (`spiral` meters), arc
  (`radius`), clothoid, straight curve. Heights run in straight grades rounded
  by parabolas and are level through intersections.
- Intersections, curb returns, sidewalks, lane lines, stop lines and crosswalks
  are generated. Move a `road_node` to move its roads.
- `{"op":"road_conform","terrain":"ground"}` levels terrain to the roads. Run it
  again after changing them.
- `furniture` repeats a prefab or glTF along one or both sides; local +Z faces
  the road.

`plugin_report` (`roads`) reports lengths, tightest curves, steepest grades, problems,
lane count and the **blocks** the roads enclose. It also gives each road's `bus_lane`, `tram`,
`rail`, `traffic: false` and `speed_bumps` count where set, and each
intersection's `control` and `level_crossing`. A block's `corners` are world
`[x, z]` points inside the sidewalks.

## Intersections, ramps and routes

**Intersections.** `{"op":"road_junction","at":[0,0],"control":"signals"}` sets
the nearest `road_node` (or give `node`) to `none`, `signals`, `stop` or
`roundabout` (`island_radius`, default 8). Signals and stop signs are generated
as built-in models (`signal_prefab` and `sign_prefab` replace them). `profile.turn_lane` is a turn lane's length
before each intersection: left turns from a median of 2.5 m or more, else right
turns from parking. Boulevards have 30 m by default.

**Interchanges and ramps.** Cross a highway with a road at least 3 m higher or
lower (5.5 m or more for a bridge: a crossing between 3 and 5.5 m is reported,
as it is usually an intersection whose roads were left at different heights),
then `{"op":"road_interchange","id":"ic","highway":"hw-1","cross":
"over-1","reach":150,"spread":40}` adds the four ramps of a diamond. Both IDs
are single road segments that actually cross. `reach` and `spread` default to what fits: ramps long enough for a 6% grade
(at least 150 m, as far as the highway runs) meeting the cross road up to 40 m
out, and the op says how much cross road it needs when there is too little. One ramp is a `road` entity with `merge` (`at`, `exit`, `lane`,
`taper`), starting at a `road_node` and ending alongside the road at `at`.

**Routing over terrain.** `{"op":"road_route","id":"pass","terrain":"ground",
"from":[-90,0],"to":[90,0],"max_grade":0.08,"water":0}` finds a way that keeps
the grade down, goes round water and favors existing roads, then draws it. Run
`road_conform` afterwards, and check `max_grade_percent` in `plugin_report` (`roads`):
curve easing can make it slightly steeper than asked.

## Revising roads

Four ops change roads already drawn. Each keeps IDs stable and tidies up after
itself: an intersection no road uses any more is deleted, and where two roads
alike in profile, name, radius, spiral and furniture (neither a ramp) are left
meeting at an intersection, they join into one road that keeps the first one's
ID (the road running into the intersection, else the lower ID).

- **Remove.** `{"op":"road_remove","ids":["b-1","b-2"]}` (or `"at":[x,z]` for the
  road nearest a point). Ramps hanging off a removed road go with it, so
  removing a highway removes its interchange ramps and the cross road becomes
  one road again.
- **Split.** `{"op":"road_split","id":"main-1","at":[10,0],"control":"stop"}`
  adds an intersection on the road's axis, at its height, nearest `at`, and
  cuts the road there. The first piece keeps the ID; the second is named after
  it (`main-1-1`), as `road` names the pieces of a road it crosses. Ramps on the
  road move to the nearer piece.
- **Join.** `{"op":"road_join","node":"main-node-3"}` (or `"at":[x,z]`) joins the
  two roads at an intersection into one through it and removes it. It refuses
  an intersection with any other number of roads or with a ramp, and roads with
  different profiles unless `"force":true`, which keeps the first's profile.
  Split then join gives back one road with the same ends.
- **Edit.** `{"op":"road_edit","id":"main-1","preset":"avenue","profile":{"parking":2.2}}`
  changes a road in place: `preset` replaces the profile (with `profile`'s
  fields on top), `profile` alone changes only the fields it names, and `name`,
  `radius`, `spiral` and `furniture` replace theirs. New `points` redraw it the
  way `road` draws one (`snap`, `drape`, `max_grade` as there): ends snap to
  intersections and roads nearby and crossings become intersections; the first
  piece keeps the ID. Ramps cannot be redrawn this way; edit their `via`.
- Moving a `road_node` moves every road that ends at it; there is no op for that.

## Buildings

Put a `building` with a `footprint` of local `[x, z]` corners.
`facade` sets floors and heights, window bays, shopfront, parapet and materials;
`window_prefab` places a group in every upper window.

### Shapes and your own pieces

`facade.slots` places your own groups at `door`, `ground_bay`, `balcony`,
`cornice` and `roof` (`{"prefab", "every", "floors"}`, +Z out, origin at the
bottom middle). `setbacks` step upper floors in, `bands` change wall and window
sizes over a floor range, and `pilasters` adds piers. `roof_shape` `gable` and
`hip` fit any footprint, L, T and U shapes included: the roof is the
footprint's straight skeleton (`geo.skeleton`), each wall's face rising to
`roof_height` over the eaves at the highest ridge. A gable stands the end
faces of its wings up as walls (the three-cornered faces whose peak no other
end shares; failing that, the shortest wall's). Four-cornered footprints keep
the roof they had. `mansard` fits any footprint too. Setbacks and interiors
combine.

### Walkable interiors

- Give any `building` `"interior": {}` to hollow it out: an open doorway,
  see-through windows, floors, a corridor with rooms, a switchback stair and a
  light on each floor. A shopfront leaves the ground floor open. The plan is
  laid along the longest wall over the footprint's bounding rectangle in that
  direction; walls are clipped to each floor's outline (setbacks included),
  rooms with no part inside a floor are dropped, the stair goes where it fits
  inside every floor, and a room the walk cannot reach is opened into its
  neighbour. A plain rectangle without setbacks builds as before.
- `{"op":"building_interior","id":"house"}` writes that layout into
  `interior.plans` so it can be edited. A plan is `walls` (`from`, `to`,
  `doors` in meters from `from`), `stairs` (near-left corner; 2.6 m wide,
  running `+v`) and `rooms` (points that must be reachable, or `{"at": [u, v], "use": "bedroom"}`,
  where `use` is `bedroom`, `kitchen`, `living`, `office`, `bathroom`, `shop`
  or `storage`). `u` runs along the
  front wall from its left seen from outside, `v` inward. Plans are by floor
  from the ground and the last repeats.
- `"interior": {"handrails": true}` adds placeholder rails (a bar on posts, 0.9 m
  up) along the open sides of every flight and landing, and around the opening
  a stair leaves in the top floor. `"furniture": true` places a few boxes against the walls of each room: the
  set for its `use` (a bed, night stand, wardrobe and chest in a bedroom;
  counter, cupboard and table in a kitchen; desks in an office; shelves and a
  counter in a shop; ...), or by size for a room without one. The built-in
  layout gives an open ground floor `shop`, and elsewhere the largest room
  `living`, the smallest `bathroom`, the one before it `kitchen` (with three
  and four or more rooms), the rest `bedroom`, and any under 5 m2 `storage`.
  Sets are plain data in `builtin/city/lib/interior/furniture_data.luau`
  (`uses` by name, `rooms` by `min_area`; items with `size` [along, out,
  height], `wall`, `along` and `inset`).
  A box is dropped if it comes within 0.6 m of a doorway, touches a stair
  or leaves any room or stair head unreachable. Both default to off, so
  existing maps are unchanged, and both survive `building_interior`.
- Every plan is walked on a grid; unreachable rooms and stairs, stairs that do
  not fit and floors with no way up appear as warnings.
- `city_fill` buildings are solid unless given an interior.

### Garages

`"garage": {}` makes a `building` an open-deck multi-storey car park on its
footprint instead of a facade with windows:

- a deck every `garage.floor_height` (3 m; `facade.floor_height` is not used)
  for `garage.levels` storeys (default `facade.floors`) and a roof deck;
- columns on a grid between the rows of stalls, and a 1.1 m wall round each
  deck in `facade.wall`, open in the middle of the longest wall at ground level
  for the entry;
- bays `garage.bay` (2.5 m) wide and 5 m deep painted in rows along the longest
  wall, facing 6 m aisles;
- straight ramps `garage.ramp_width` (6 m) wide at 1:7, stacked in one strip
  along the back (or, failing that, along a side), each from one deck to the
  next, with level deck before and after: drive off a ramp, round the deck and
  onto the next. Walls line the strip, and one closes its foot on the roof.

A footprint with no room for the ramp plus 3 m of level deck at each end is
warned about and gets one level. A garage cannot have an interior, and its
`roof_shape` stays flat. 30 by 40 m takes the defaults comfortably.

`garage.ramps` picks how the decks are joined. Every ramp climbs 1:7, is
`garage.ramp_width` (6 m) wide, and starts and ends on level deck.

- `straight` (the default, unchanged): one strip along a side. Every ramp in
  the strip climbs the same way, so a driver goes round the deck between
  ramps.
- `switchback`: two scissor strips side by side with a wall between them.
  The ramps climb turn about, so a driver comes off one ramp at a deck's
  end and makes a U-turn onto the next. The end of each deck that no ramp
  meets is walled. This needs a strip about 12 m wide.
- `split`: a split-level park. The front and back halves of the plan sit
  half a storey apart, with a gap between them. Short ramps cross the gap
  at both ends, one climbing from the front to the back and the other from
  the back to the front. Each half needs 11 m of depth (a stall and an
  aisle) beside 10.5 m of ramp, so the footprint needs about 33 m across
  the longest wall. Its bays run along each half's outer wall, and an aisle
  stays free along the gap.
- `helix`: a square tower round a circular ramp, one turn per storey. The
  ramp winds round a solid core and is level for 30° either side of a door
  in the tower's side at every deck. The tower goes in a back corner when
  one holds it, about 16 m square plus 6 m of approach. If none does, it
  stands outside the footprint against a flat end, and that end's walls are
  left open at the door on every deck. An outside tower can overlap the
  neighbours, so check with `audit_map`.
- `auto`: tries each layout and keeps the one with the most painted bays.

If the footprint has no room for the chosen layout, a warning names it and
the garage gets one level.

## Districts

- `{"op":"city_fill","id":"old-town","district":"midtown"}` fills blocks (ground
  fully enclosed by roads) with lots, buildings and open ground. Choose
  blocks with `near: [x, z]` or `within: [x0, z0, x1, z1]`; `seed` varies the
  result and `lit` (0 to 1) lights windows. With a terrain on the map (or `terrain` named) it sinks the terrain at least 0.35 m under every ground it writes, and each building stands on the lowest ground under it, so on a slope the uphill side is buried and nothing hovers; `level: false` leaves the terrain alone. It writes ordinary `building` and
  `ground` entities in group `id`; running it again with that `id` replaces
  them, hand edits included.
- Districts are `downtown`, `midtown`, `houses`, `industrial`, `park`,
  `parking`, `plaza`, `waterfront` and `suburb`.
  - `parking` blocks of 4000 m² or more get a multi-storey car park (a
    `building` with `garage: {}`) on their longest side; the rest, and smaller
    blocks, stay surface parking. With `garages: true`, a downtown lot left for
    parking becomes a car park where it is at least 20 by 18 m.
  - `plaza` paves the block (ground surface `plaza`, square setts) round a
    fountain or monument, with benches facing it, trees in a ring or two
    avenues, a border of lamps and trees and a kiosk or two. Blocks over
    7500 m² keep buildings on their two short sides. The furniture is the
    ground's `items`.
  - `waterfront` is for blocks beside water: grounds of surface `water` (the
    `river` op's) or terrain under `water_level`. Where the water reaches into
    the block the land stops at a straight quay wall (`quay` item, dropping a
    meter below the water) with a railing and bollards; a paved promenade of
    8 to 11 m runs along the water side with benches, lamps and trees, and low
    mixed buildings (2 to 4 floors, shops, some gables) stand behind it. A
    block with no water near gets the buildings only.
  - `suburb` lays cul-de-sacs in a block of 9000 m² or more: one per 75 m of
    its longest side, branching from the road there with the `road` op
    (preset `street` without parking), curving gently and ending in a
    `road_node` with `control: "turnaround"`. Detached houses (as in
    `houses`) face every street: round the block's edge, along both sides of
    each cul-de-sac and round its bulb. The streets and their end nodes join
    the group, so filling again replaces them; the node where a cul-de-sac
    met the outer road stays. Under the new streets the terrain is levelled
    as `road_conform` does (`margin`).
- Grounds `city_fill` writes are draped (`drape: true` on the ground): they
  follow the terrain inside their outline, and the block's own ground eases
  over 3 m to the street heights at its edge. The outline itself still holds
  the street heights. With `level` on (the default) the terrain is first
  sunk under those flat outlines as before, so a draped lot follows hollows
  and downhill ground and is cut flat where the hill stands above the
  street; with `level: false` it follows the whole slope. Each building
  stands on the lowest point of the draped block under its footprint.
  `drape: false` writes flat lots as before. A suburb with streets does not
  sink the terrain: its grounds follow the levelled terrain.
- Remove a district with the core op `{"op":"delete","group":"old-town"}`:
  it deletes everything `city_fill` wrote in that group.

### Ground items and draping

A `ground` takes:
- `items`: `{kind, at: [x, z], to, facing, size}` for `fountain`,
  `monument`, `bench`, `lamp`, `kiosk`, `bollard`, `planter`, `tree`,
  `railing` and `quay`. They stand on the ground's surface; `facing` is
  degrees from +Z toward +X. `railing` and `quay` run from `at` to `to`
  with the water on their right; `size` is a fountain's radius, a
  monument's scale (3 ordinary) or a quay's drop. `props` with the kind as
  key replaces a built-in stand-in with a prefab or asset.
- `drape` (default false), `lift` (meters over the terrain, default 0.1) and
  `ease` (meters over which it meets the outline heights at its edge,
  default 3; 0 follows the terrain to the edge). A draped ground is cut at a
  3 m world grid (coarser on very large grounds) and each vertex lifted onto
  `terrain.ground`; off a terrain it is the flat outline as before.
- surface `plaza`: square setts with sunk joints.

### A whole town at once

`road_grid` lays streets in a grid whose crossing heights follow a terrain
(smoothed over a block, then eased so no street is steeper than `max_grade`):
`{"op":"road_grid","id":"town","terrain":"land","lines":[5,5],"spacing":90,
"main_x":[0],"main_z":[0],"junction":"signals","roundabouts":[[0,0]]}`.
The heights are set at the crossings, not draped, so every crossing is a level
intersection (draped roads that cross at different heights pass over each other
and make no network). `city_grid` takes the same arguments and then fills every
block: towers in the middle, midtown round them, and houses, industry, parks and
parking at the edge by `seed`.

`city_grid` takes `edge: [{"district": "suburb", "share": 0.5}, ...]` to
choose the edge blocks' mix (default houses 0.4, industrial, park and parking
0.2 each), `waterfront: true` to make every block beside water (or terrain
under `water_level`) a waterfront, and passes `drape` and `garages` on to
`city_fill`. Running it again removes its earlier `id-b<n>` groups before
looking for blocks.

## Rivers and tunnels

- `{"op":"river","id":"water","terrain":"land","points":[...],"width":20,
  "depth":3}` cuts the bed; point heights are the water surface. A road given
  heights above the water becomes a bridge. A draped road follows the bed.
- A road more than 6 m under a terrain is a tunnel. Run `road_conform` to open
  the mouths. Lining, lights and headwalls are generated. The exported
  `.heights` file flags the cells the mouths open, so a game can leave them
  out of its ground collider (format in [the MCP
  reference](mcp.md#levels-of-detail-collision-and-heights-in-a-game)).
- Water (a ground of surface `water`) is drawn as a procedural surface, a
`paint.material` sheet: a deep blue-green base, glossy (the lowest roughness
the sheet allows), two crossing sets of elliptical ripples as relief, a
little mottling, and along the banks a 3 m (or 1.5 m) band of lighter
shallows in steps with a line of foam at the edge. The band is the ground's
outline inset (`geo.inset`), its UVs running in from the bank. It is opaque:
procedural sheets blend only when feathered. No Rust was needed.

## Stunt pieces

Put a `stunt` entity with `piece.shape` of `kicker` (`width`,
`length`, `height`), `loop` (`width`, `radius`, `shift`), `corkscrew` (`width`,
`length`, `radius`, `turns`) or `half_pipe` (`length`, `radius`, `flat`). Each
starts at the entity's origin heading +Z; move and turn it to meet a road. They
get collision. Whether a car makes the loop depends on the game's physics.

## Check and export

`plugin_report` `roads` warnings must be read before shipping. Headless views show no point lights.

Export writes the generated geometry, plus `NAME.lanes.json`: lane center lines,
`next` links, each crossing path's `turn`, `beside` for turn lanes and ramp
lanes (which a game merges into or out of), and `signals` with the two phases of
road IDs at each signalled node. Signal timing is the game's. Buildings have
a far level of detail from 200 m (each tier's walls, one pane a bay, lit where
the near level is lit, and the roof; nothing inside), and roads and road nodes
from 250 m (simplified within 0.6 m); `far` in `plugin.json` sets these. Roads and
buildings and stunts are written to the collision file without authored
colliders; brushes and prefabs still need colliders.
