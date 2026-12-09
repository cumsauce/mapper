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
  `track` (one lane of dirt), `race`, `cobble` and `rail`. `profile` overrides any field: 1 to 12 lanes of
  1 to 10 m, parking, bike lanes, median, sidewalk. Traffic keeps right.
- Road surfaces are drawn by shader, not stored as pictures: tiling materials
  with lane lines, markings and weathering computed over them. A road whose
  `asphalt` is an image file gets no markings; use a `#RRGGBB` color or a
  `mat:` library material.
- `profile.weather` (0 to 1, default 0.4) ages roads and intersections: tyre
  marks, oil, dust, cracks, repairs and faded paint, with matching relief and
  shine, and chips and shifts kerb stones. `wear` fades paint alone, `grain` mottles, `ruts` presses wheel
  tracks, `traffic_marks: false` keeps lanes unmarked and `shoulder` adds a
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
  `speed_sign`, `bus_stop` (only when listed), `barrier`, `pier_column` and
  `pier_cap`. A model stands with its origin on the ground and +Z toward the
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
lane count and the **blocks** the roads enclose. A block's `corners` are world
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

## Buildings

Put a `building` with a `footprint` of local `[x, z]` corners.
`facade` sets floors and heights, window bays, shopfront, parapet and materials;
`window_prefab` places a group in every upper window.

### Shapes and your own pieces

`facade.slots` places your own groups at `door`, `ground_bay`, `balcony`,
`cornice` and `roof` (`{"prefab", "every", "floors"}`, +Z out, origin at the
bottom middle). `setbacks` step upper floors in, `bands` change wall and window
sizes over a floor range, `pilasters` adds piers, and `roof_shape: "mansard"`
fits any footprint. Setbacks and interiors do not yet combine.

### Walkable interiors

- Give a rectangular `building` `"interior": {}` to hollow it out: an open
  doorway, see-through windows, floors, a corridor with rooms, a switchback
  stair and a light on each floor. A shopfront leaves the ground floor open.
- `{"op":"building_interior","id":"house"}` writes that layout into
  `interior.plans` so it can be edited. A plan is `walls` (`from`, `to`,
  `doors` in meters from `from`), `stairs` (near-left corner; 2.6 m wide,
  running `+v`) and `rooms` (points that must be reachable). `u` runs along the
  front wall from its left seen from outside, `v` inward. Plans are by floor
  from the ground and the last repeats.
- `"interior": {"handrails": true}` adds placeholder rails (a bar on posts, 0.9 m
  up) along the open sides of every flight and landing, and around the opening
  a stair leaves in the top floor. `"furniture": true` places a few boxes
  (bed, table, shelf, counter) against the walls of each room, from a table of
  room sizes in plain data (`builtin/city/lib/interior/furniture_data.luau`: sets by
  `min_area`, items with `size` [along, out, height], `wall` and `along`).
  A box is dropped if it comes within 0.6 m of a doorway, touches a stair
  or leaves any room or stair head unreachable. Both default to off, so
  existing maps are unchanged, and both survive `building_interior`.
- Every plan is walked on a grid; unreachable rooms and stairs, stairs that do
  not fit and floors with no way up appear as warnings.
- `city_fill` buildings are solid unless given an interior.

## Districts

- `{"op":"city_fill","id":"old-town","district":"midtown"}` fills blocks (ground
  fully enclosed by roads) with lots, buildings and open ground. Districts are
  `downtown`, `midtown`, `houses`, `industrial`, `park` and `parking`. Choose
  blocks with `near: [x, z]` or `within: [x0, z0, x1, z1]`; `seed` varies the
  result and `lit` (0 to 1) lights windows. With a terrain on the map (or `terrain` named) it sinks the terrain at least 0.35 m under every ground it writes, and each building stands on the lowest ground under it, so on a slope the uphill side is buried and nothing hovers; `level: false` leaves the terrain alone. It writes ordinary `building` and
  `ground` entities in group `id`; running it again with that `id` replaces
  them, hand edits included.
- Blocks are filled from street heights; a lot's ground follows them and each building rests on the lowest point under it. On very steep ground, check the view.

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

## Rivers and tunnels

- `{"op":"river","id":"water","terrain":"land","points":[...],"width":20,
  "depth":3}` cuts the bed; point heights are the water surface. A road given
  heights above the water becomes a bridge. A draped road follows the bed.
- A road more than 6 m under a terrain is a tunnel. Run `road_conform` to open
  the mouths. Lining, lights and headwalls are generated. The exported
  `.heights` file flags the cells the mouths open, so a game can leave them
  out of its ground collider (format in [the MCP
  reference](mcp.md#levels-of-detail-collision-and-heights-in-a-game)).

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
