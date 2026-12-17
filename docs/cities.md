# Cities, roads and buildings

How to build with `shape_map` and `edit_map`. Everything here is an authored
entity or an operation that writes them; editing one regenerates its geometry,
in an open window too. Call `describe_op` with `road`, `road_node`, `building`,
`ground`, `planting` or `instance` for every field (`planting` and the
`plant` and `river` ops are the [nature](nature.md) plugin's). Tool basics are in
[the MCP reference](mcp.md).

Roads, buildings, interiors, grounds, jetties and stunts are built by the Luau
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
- [Vegetation](#vegetation)
- [Rivers and tunnels](#rivers-and-tunnels)
- [Stunt pieces](#stunt-pieces)
- [Game data](#game-data)
- [Check and export](#check-and-export)

## Order of work

1. Terrain (`terrain_create`, sculpt), then any `river`.
2. Roads, junction controls and interchanges.
3. `road_conform`, again after any road change.
4. Buildings, by `city_fill` or one at a time.
5. Plantings beyond what `city_fill` plants, with `plant`.
6. `plugin_report` (`roads`) for warnings, `view_map` to look, `audit_map` before export.

Or in one call: [`city_grid`](#a-whole-town-at-once) does steps 2 to 4 over a
terrain, and `road_grid` steps 2 and 3; [`city_streets` and
`road_streets`](#streets-that-bend) do the same with streets that curve, ring a
centre and follow the land.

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
  `track` (one lane of dirt), `cobble`, `rail`, `tram`, `footpath` and `pedestrian`. `profile` overrides any field: 1 to 12 lanes of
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
- `cobble` and `rail` presets are built entirely from the two
  extension points below, as any other kind of road can be; so is `race`,
  which the `stunt` plugin adds through its `roads.json` (a plugin's
  `roads.json` adds presets).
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
  At a road_node where two or more legs carry trams"
  to "is warned about." with:

  At a road_node where two or more legs carry trams, the rails run on across
  the junction along the tram lanes' ways through it: straight on, and the turns
  lanes.json allows between tram legs, curved. They are painted into the
  junction's pavement like the road's own rails, and a contact wire follows
  each way. A `tram_pole` stands on each corner next to a tram leg, on the
  sidewalk 0.45 m back from the kerb at the middle of the corner (0.6 m past
  the curb where there is no sidewalk), clear of the crossings; a span wire
  runs between the two poles either side of each tram leg's mouth, over its
  tracks, with droppers to the contact wires, and a pull-off holds each
  turning wire to its nearest pole. Where only one leg has trams, the rails
  end at the junction.
  At a roundabout the rails keep to the tram lanes' circle (the innermost)
  rather than cutting across the island: a curve in from each tram leg, round
  the circle, and a curve out to each tram leg, each piece laid once, the way
  `lanes.json` sends trams. A roundabout carrying rails paints its lane lines
  with them, in world meters, without the circulating wear tracks. A pair of
  poles stands across each tram leg just past its crossing, and poles on the
  island (about every 20 m of circle) hold the wire round it with pull-offs.
  Junction poles follow the tram roads' `profile.props.tram_pole` (off: no
  poles and no wires).
- `profile.tram_stops`: meters between tram stops on a tram road (default 400,
  0 none). `profile.bus_stops`: meters between bus stops on a bus_lane road
  that has no `bus_stop` props (default 400, 0 none).
- `profile.speed_limit` (km/h, integer 5 to 130, unset for none) is the posted
  limit. Presets set it: alley 20, street 30, avenue and boulevard 50, dirt 40,
  highway 100; footpath, pedestrian, track, `race` (stunt) and rail leave it unset. Every
  lane in `lanes.json` of a limited road carries `speed_limit`, and its
  `speed_sign` props read the number. A road_node with control `none` joining
  roads whose limits differ by more than 40 km/h warns.
- `profile.speed_bumps` (meters apart, 0 for none, at least 10) puts solid humps
  across the carriageway, 0.08 m high and 3.5 m long with white chevrons, kept
  15 m clear of the road's ends. They are geometry, solid in a game.
- `profile.laybys` `{spacing, length, depth}` (default unset: none; 400, 30 and 3 m
  when a field is left out) adds a paved bay on the right of roads with no
  sidewalk: flat, no kerb, tapered at both ends, with a solid white edge line.
  The first bay is `spacing / 2` along the road; bays keep 40 m clear of
  intersections and of bridges, tunnels and slip lanes.
- `profile.midblock` `{spacing, min_gap}` (default unset: none; 120 and 30 m
  when a field is left out) adds zebra crosswalks part way along a road with
  a sidewalk and traffic: the first `spacing / 2` along it, then every
  `spacing`, none within `min_gap` of the road's ends, a slip lane or ramp
  mouth, a bridge or a tunnel. Each is painted across the carriageway, is a
  `crossing` walk segment between the two sidewalks (no signal), and gets a
  refuge island where `refuge` applies. `walks.crosswalk` lists them as `mid`.
- `profile.refuge` (default true) puts a pedestrian refuge island in each
  crosswalk of a road with no median that has 4 or more lanes or over 12 m
  between kerbs: two kerbed boxes (2.6 m along the road, 2 m across, over
  the centre line) with a flush 1.5 m cut-through between them. false for
  none. Roads with a median, tram or rail have none.
- `profile.retaining` (`true`, or `{height, max, color}`; off by default) walls
  the road's edge where the ground beside it differs from the edge by more than
  `height` meters (default 1.5): a stone wall with a coping on the low side of a
  fill and the high side of a cut, as tall as the drop up to `max` (default 6).
  The ground is read just outside the paving, so it follows the terrain as it
  stands (after `road_conform`, the graded slope). Placeholder boxes.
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
  segment number (`hw-2` reads HW). They are lettered in a stroke font, sized to the name (cut at 20
  characters)." with:

  They are lettered in a stroke font, sized to the name (cut at 20
  characters). The font (`lib/font.luau`) has capitals, lower case (x-height
  two thirds, descenders a quarter), digits, `- . / ' " , ; : & ( ) ! ? + # =
  _ *`, and accented Latin letters drawn as the letter and its accent (acute,
  grave, circumflex, diaeresis, ring, tilde, caron, cedilla, stroke: é è ê ë
  à â ä å ö ø ü ç ñ š ž č ł and their capitals), with ß, æ, Æ, œ, Œ. Text is
  UTF-8 (other bytes are read as Latin-1); any other character leaves a
  space. `font.upper` makes capitals of accented letters too.
- Roads dress themselves: lamps and speed signs, and on wide enough sidewalks
  hydrants, bins, trees and benches (`profile.dressing: false` leaves these
  out). Edges 1 m or more above the ground get barriers, and decks 3 m up get
  piers, kept off roads below. `profile.props.<kind>` takes `prefab` or
  `asset`, `spacing` and `off` for `lamp`, `tree`, `bench`, `bin`, `hydrant`,
  `speed_sign`, `bus_stop` (only when listed), `barrier`, `pier_column`,
  `pier_cap`, `tram_pole`, `crossbuck`, `rail_barrier` and `tunnel_portal`. A model stands with its origin on the ground and +Z toward the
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
  again after changing them. A road more than `bridge` meters (default 3) above
  the ground is a bridge and the ground under it is left alone; raise `bridge`
  (also on `road_grid` and `city_grid`) to fill hollows into embankments.
  Likewise a road more than `tunnel` meters (default 6) under the ground
  tunnels; raise `tunnel` to cut through hills instead.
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
(neither a ramp) are left meeting at an intersection and would build alike as
one, they join into one road that keeps the first one's ID (the road running
into the intersection, else the lower ID). Alike means the same full profile
(presets filled in, read along the joined road, so a road drawn the other way
with its lanes swapped matches; numbers within rounding), furniture, name (no
name and the default `Road` agree, since signs and addresses read it), group
and hidden flag. Radius and spiral round via points only, so they must agree
too unless the second road has no via points and the two meet in a straight
line (within half a degree). IDs, ends and via points never count.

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

Buildings that stand against each other (walls within 0.3 m) share those
walls: no windows, doors, balconies, pilasters or cornice along the stretch
a neighbour covers, cornices stop square short of it, a front against a
neighbour moves to the longest free wall, and parapets are 0.2 m thick so
none lies on a taller neighbour's wall. Of two footprints that overlap a
little, the later ID gives way. A building reads its neighbours with
`ctx.near`, so it rebuilds when one near it changes.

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

### Generic art

Detail the city draws for itself comes from generic placeholder models:
a few flat-coloured boxes each, defined as data in
`builtin/std/lib/art_models.luau` and drawn with `draw`. `@std/art` draws each
model once a run as the piece `art/<name>` and places copies. They are
stand-ins: replace them through a slot or a `props` entry in your game, not by
editing the art. A new generic asset is a new box model there. What a building
draws from it, and its placeholder furniture and handrails, is listed in the
`placeholder models in use` warning.

- `facade.clutter` on a flat roof plants a stair hut, a water tank on 4 to
  14 floors, condensers, vents and a dish. They are seeded by the building's
  ID, kept apart and inside the parapet, and square to the longest side.
  `slots.roof` replaces them.
- `facade.fittings`:
  - `balcony` and `window_ac` are the share of upper window bays that get
    one. Balconies go by whole columns, on bays at least 2.9 m wide, away
    from wall ends and neighbours; `slots.balcony` replaces them.
  - `sign` hangs one blank blade sign by the first shop bay.
  - `lamp` puts a light by the main door.

  Districts set fittings: midtown and waterfront get balconies and window
  units, houses get window units and lamps.
  - `garage_door` turns the main door into a garage door.
  - `fire_escape` climbs the wall across from the front, with a landing at
    every upper floor. Midtown sets it often.
- Ground items `shed`, `mailbox`, `picnic_table`, `dumpster`, `bin_store`
  (its back on `at`), `bike_rack` and `clothesline`.
- Every intersection with a sidewalk gets one `street_sign`, a road prop
  slot like the others.
- A `chimney` stands by the ridge of a four-cornered gable or hip roof.

Some detail is plain geometry, drawn to fit: `facade.porch` (`{width,
depth, roof, posts, deck}`) is a deck, posts and a shed roof at the main
door. `facade.front` names the wall that gets the main door; `city_fill`
sets it to the lot's street edge.

### Towers, houses and the inside of a block

`city_fill` composes each district from these plain facade fields:
- **Downtown towers** have a base, a shaft and a top, after the Chicago
  school:
  - a base of one to three storeys in stone with larger openings;
  - an even shaft, either masonry with piers, or a glass curtain wall of
    near full-height glass;
  - an attic of smaller windows.

  Some masonry towers step back in stages as they rise. A tower of 14
  floors or more ends in a setback mechanical floor of louvres. Setbacks
  are sized to the footprint.
- **Houses** take an American type that fits the lot (`lib/lot/house`):
  - ranch: long and low, with an attached garage;
  - cape: steep side gable, with a chimney;
  - colonial: two storeys, a canopy porch, sometimes a garage;
  - foursquare: hip roof and a full-width porch;
  - bungalow: front gable and a full-width porch.

  A garage is its own building sharing the house's wall, and the driveway
  leads to its door.
- **Midtown and downtown blocks** are perimeter blocks (`lib/lot/backs`).
  Behind each building is a fenced back yard (midtown) or a service yard
  with bins and parking (downtown), reaching about half way to the
  building across. The middle becomes a shared garden, a paved court or a
  parking court.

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

Interior floors are drawn as a surface sheet in the floor colour
(`#8a7a66`) with worn `paths` along the floor's corridor and room walks and
through its doorways (the 32 longest), deepening with facade.weather; the floor is otherwise its plain colour (only the walks show wear).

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
  result and `lit` (0 to 1) lights windows. With a terrain on the map (or `terrain` named) it sinks the terrain at least 0.35 m under every ground it writes, and each building stands at the ground in the middle of its front (its door meets the sidewalk), on a `plinth` wall down to the lowest ground under it so nothing hovers; where a street climbs more than 1 m across a lot, lots narrow (to 8 m at least) so the buildings step up the hill with it; where the ground rises behind a building it writes the building's `grade` (the ground over the floor at each corner), and windows the hill covers are left out, so a back wall cut into the slope is blind; `level: false` leaves the terrain alone. It writes ordinary `building` and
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
    the block the land stops at a quay wall following the water's edge (`quay` items, dropping a
    meter below the water) with a railing and bollards; a paved promenade of
    8 to 11 m runs along the water side with benches, lamps and trees, and low
    mixed buildings (2 to 4 floors, shops, some gables) stand behind it. A
    block with no water near gets the buildings only. `shore` makes the
    water's edge a `beach` or a `natural` grass bank instead of a quay, and
    `jetties` adds wooden jetties (a `marina` with finger piers): see below.
  - `suburb` lays cul-de-sacs in a block of 9000 m² or more: one per 75 m of
    its longest side, branching from the road there with the `road` op
    (preset `street` without parking), curving gently and ending in a
    `road_node` with `control: "turnaround"`. Detached houses (as in
    `houses`) face every street: round the block's edge, along both sides of
    each cul-de-sac and round its bulb. The streets and their end nodes join
    the group, so filling again replaces them; the node where a cul-de-sac
    met the outer road goes and the road is joined back (see below). Under the new streets the terrain is levelled
    as `road_conform` does (`margin`).
- Grounds `city_fill` writes are draped (`drape: true` on the ground): they
  follow the terrain inside their outline, and the block's own ground eases
  over 3 m to the street heights at its edge. The outline itself holds
  the street heights as drawn (over crests and sags, from the `lanes` data),
  with a corner every 6 m or so, so a lot meets its sidewalk all along. With `level` on (the default) the terrain is first
  sunk under those flat outlines as before (never under a ground's `holes`:
  a pond's terrain stays as it was), so a draped lot follows hollows
  and downhill ground and is cut flat where the hill stands above the
  street; with `level: false` it follows the whole slope. A draped ground
  is cut along the triangles the terrain is drawn as, at every level of
  detail (`terrain.pieces`), so it lies its `lift` over the terrain everywhere
  and never chords under a bend. Each building stands at the draped block's
  height in the middle of its front, on a plinth down to the lowest point
  under its footprint.
  `drape: false` spans lots from those outline heights instead. A suburb with streets does not
  sink the terrain: its grounds follow the levelled terrain.
- Remove a district with the core op `{"op":"delete","group":"old-town"}`:
  it deletes everything `city_fill` wrote in that group.

Every building `city_fill` places gets an `address: {street, number}`. The
street is the road nearest the building's front: the road's `name`, or, when
it keeps the default name `Road`, its ID without the `-N` of split pieces (it is shortened while the
shorter ID is still a road, then the road op's own `-N` is dropped, so
`x-50-1` and `x-50-1-1` are both street `x-50`). Numbers rise along the street
from the end it starts at (pieces are chained `to` → `from`), about 2 per
10 m of frontage: odd on the left, even on the right, looking along the road
(right is where `vec.right` of its direction points). Within one fill no
number repeats on a side; separate fills of the two sides of a street use
opposite parities, so they do not clash either.

A plaza's ground carries `walks`: a spoke from the middle of each open side
(on the block's edge, where the sidewalk is) to a ring round the fountain or
monument, and a short spur to each bench. Trees, lamps and kiosks keep off
the spokes, and benches are nudged round the feature to clear them. Each
park path ground carries a `path` walk from its corner on the block's edge
to the middle, where they all meet. A waterfront's promenade carries a
`promenade` walk down its middle, from one side street to the other.

A waterfront's water is every water ground near the block and, with
`water_level`, wherever a terrain lies below that level (`terrain.contour`).
The land is the block less the water grown by 1.5 m (`geo.offset`,
`geo.boolean`): the quay runs along every side of it that is not the block's
edge, 1.5 m from the water, round inlets, loops and ponds inside the block
(the grounds then have `holes`, and the pond keeps its own quay and
promenade all round), a `quay` item per straight piece with a `railing`
0.35 m behind and bollards every 7 m, closed and mitred at the bends. The
promenade is the land within its width of the quay, so it keeps its width
round any bend; each piece is its own `Promenade` ground. Water that stays
off the block (a street between) gets a promenade along the side facing it
and no quay. Islands in a terrain lake are taken as water.

Each shore meets the water in a style, the fill's `shore` (`quay`, the
default, `beach` or `natural`) unless the water ground it faces has its own
`shore`; terrain lakes take the fill's. A `beach` drops the wall, railing
and bollards: a `Beach` ground of surface `sand` runs from the promenade's
edge out over the water, clipped to the block and to the water's side of
the quay line, its outline sloping from the promenade's height at the shore
to 1.5 m under the water 9.5 m out, so the sand shows through the water's
clear shallows and the waterline is soft. `natural` is a `Bank` ground of
grass shelving to 0.6 m under the water 4.5 m out. A shelf is not draped:
its outline's heights are the slope. Over a terrain (with `level` on) the
terrain is graded to the shelf with `terrain.level` (capsules square to the
shore, kept 4 m off the block's edge) and then sunk under it with the other
grounds, so the bed meets the sand and never shows through it; a water
ground with no terrain just gets the sloped sand. Benches, lamps, trees and
the promenade's walk stay as on a quay.

`jetties` (meters apart, 15 or more) puts wooden jetties square to every
shore the water reaches, evenly spaced and 6 m clear of a shore's ends, on
quays, beaches and banks alike. Each is a `jetty` entity (below) 2.4 m wide,
its deck level with the promenade, reaching `jetty_length` (default 15)
out from the quay line, cut short where the water ends (an island, the far
bank) or comes within 2 m of the block's edge, and left out under 6 m.
With `marina` each runs on to 30 m by default with finger piers 1.2 m wide
off both sides every 6 m (a side is left out where it would leave the
water), up to 8 m long and short enough to keep clear of the next jetty.
Their walks go in the promenade ground's `walks`: a `footpath` from a point
of the promenade's middle walk (added to it as a vertex) to the jetty's
root just off the land, the deck as a `jetty` walk with a vertex at each
finger, and a `jetty` walk out along each finger from there. The walk's
`deck` puts its points off the ground at the deck's height, so the graph
joins the promenade, the jetty and its fingers end to end.

A `jetty` is `{points, width, deck, spacing, depth, fingers}`: local
`[x, z]` points from the shore out, the deck's width (default 2.4) and
local top height (`deck`), meters between pile rows (`spacing`, default 3),
how far piles reach under the deck where no terrain is under them (`depth`,
default 4; over a terrain they go 0.6 m into it) and `fingers`
`{at, length, side, width}` (meters along from the first point; side
`left`, `right` or `both`, looking out). The deck is laid in one-meter
bays of planks on two stringers. A bay and a pile are each drawn once as a
piece (`city/jetty/bay`, `city/jetty/pile`) and placed, scaled to fit, so
export stores each once. Jetties are solid in a game.

Filling a suburb again (or `city_grid` again) removes the junctions its
cul-de-sacs made on the outer road: the outer road's two halves are joined
back into one under its original ID (when they would build alike as one, as
in [Revising roads](#revising-roads): a half renamed or given another
profile since stays apart). Deleting the group with the core `delete` op
does the same, through the city's `hooks.deleted`.

### Ground items and draping

A `ground` takes:
- A walk (other than an `aisle`, a `jetty` or one with a `deck`) that
  climbs steeper than 25% is drawn as a flight of level stone steps over
  that stretch (`lib/lot/steps`): risers about 0.17 m, treads at least
  0.28 m, each tread clear of the ground under it. A climb too steep for
  that is built out from its foot along the walk, the lower treads standing
  on their own walls over the level, and where the ground bulges over the
  flight's line the treads below rise to meet it, no riser over 0.19 m.
- `items`: `{kind, at: [x, z], to, facing, size}` for `fountain`,
  `monument`, `bench`, `lamp`, `kiosk`, `bollard`, `planter`, `tree`,
  `shed`, `mailbox`, `picnic_table`, `dumpster` (generic art), `railing`
  and `quay`. They stand on the ground's surface; on a slope a
  fountain, monument or kiosk stands on a level stone pad a step (0.15 m)
  over the highest ground under it, walled down to the lowest, and a bench,
  planter, lamp or bollard on the lowest ground under it, so nothing
  floats (street benches and bus stops likewise stand on their lower end,
  parked cars pitch along the street and a lot's built-in cars keep each
  axle on the ground); `facing` is
  degrees from +Z toward +X. `railing` and `quay` run from `at` to `to`
  with the water on their right; `size` is a fountain's radius, a
  monument's scale (3 ordinary) or a quay's drop. `props` with the kind as
  key replaces a built-in stand-in with a prefab or asset. The plaza and
  waterfront fills keep their items apart (`lib/lot/spacing`: a lamp never
  stands in a tree's canopy); items you write are drawn where you put them.
- `drape` (default false), `lift` (meters over the terrain, default 0.1) and
  `ease` (meters over which it meets the outline heights at its edge,
  default 3; 0 follows the terrain to the edge). A draped ground is cut at a
  3 m world grid (coarser on very large grounds) and each vertex lifted onto
  `terrain.ground`; off a terrain, and when not draped, the ground spans
  its outline: each point weighs the nearest height on every edge by how
  close and long it is, so the surface rises and falls with the edges and
  meets them exactly. Items stand on it.
- surface `plaza`: square setts with sunk joints; surface `sand`
  (nature lib/surface_sand): a matt procedural sheet with low wind ripples and a
  scatter of grains and shell bits.
- `shore` on a water ground: how a waterfront meets it (`quay`, `beach` or
  `natural`); left out, the fill's `shore`.

`walks` on a ground are polylines people walk: `{points: [[x, z], ...]
(local), width, kind, deck}` with kind `plaza`, `path`, `promenade`, `footpath`, `aisle`
or `jetty` (aisles and jetty decks are not worn into the surface). With
`deck`, a local height, points off the ground (outside its outline or in a
hole) lie at that height instead of on the surface: a jetty's walk over
the water.
The ground generator publishes each segment as `walks` game data (`a`, `b`
on the ground's surface, width, kind, owner the ground's ID). Segments of
one ground meet exactly where their points coincide; an outer end lies on
the ground's outline, within a sidewalk's width of the sidewalk's own walk,
so the consumer's 3 m snap joins them. The 32 longest segments are also worn
into the surface as trodden lines (the recipe's `paths` area wear: darker,
smoother, a little sunk, the setts' joints scuffed), deepening with the ground's optional `weather` (0 to 1, default 0.3), which also sets the paving's age.

A `parking` ground publishes its bays as `parking` game data: `{at, heading,
size: [2.6, 5], kind: "lot", owner, access}`, `heading` the way a parked car
faces (nose in), `access` the middle of the aisle behind the bay. The first
row backs onto the lot's edge (the street), so its `access` is the bay's back
edge. Bays are published whether or not a car stands in them.

A `parking` ground also publishes its aisles as `walks` of kind `aisle`
(6 m wide, not worn into the surface): one down the middle of each aisle
between bay rows, along the lot's grain, and one across the lot at its
middle, each running to the lot's outline (the block's edge, so the
sidewalks' 3 m snap joins them) and split where they cross so they meet
exactly (`lib/lot/aisles`). A ground that gives its own `aisle` walks
publishes those instead. When `city_fill` puts a car park on a parking
block, it writes the aisles onto the ground itself: cut where the car park
stands, and joined by a short aisle to its entry (the middle of the
building's longest wall, 1.5 m out, where the garage's `door` walk ends).

Line items (`quay`, `railing`) of one ground that meet end to start join:
the generator mitres a quay's coping and keeps its wall closed at the bend
(`models.joints`, `models.coping` in lib/lot/models).

`holes` are rings of local `[x, y, z]` corners inside a ground's outline
left open: nothing is paved, planted or parked in them (draped grounds
too); `geo.fill` triangulates the outline less its holes.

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

### Streets that bend

`road_streets` and `city_streets` lay streets out by a field, as in Chen et
al., "Interactive Procedural Street Modeling" (2008), through the generic
`geo.streamlines` native. Each of `elements` pulls the streets one way, more
weakly with distance (`decay`): `grid` (`angle`), `radial` (rings round `at`
with streets running out from it) and `along` (following a `line`). Over a
`terrain` the streets also follow its contours, more so where it is steep
(`follow`, default 10). Water grounds are kept clear, and streets near a
shore run along it. `noise` bends everything:

`{"op":"city_streets","id":"old","terrain":"land","size":560,
"elements":[{"kind":"radial","at":[-40,20],"decay":200},{"kind":"grid","angle":20}],
"noise":{"amount":15,"scale":220},"levels":[{"spacing":140},{"spacing":70}]}`

`levels` are the spacings, coarsest first. Level 1 streets are `main_preset`
(an avenue), and the rest are `preset`. Lines are traced evenly spaced. Then:
- A dead end reaches on to the street ahead of it.
- At two crossings nearer than `min_gap` (40 m), the finer street goes.
- Short stubs are cut.

Heights are set where streets cross and eased under `max_grade`, as in
`road_grid`. Streets are cut into hills rather than tunnelled (`tunnel`,
default 1000).

`city_streets` also does the following:
- It cuts every dead end back to its last crossing, so the town ends at its
  last street.
- It crosses any block over `max_block` m² (default 1.4 times the finest
  spacing squared) with a street across its long way.
- It fills the blocks like `city_grid`, with towers round `centre` (default
  the first radial element).

`road_streets` gives the streets alone. Pass it `max_block` to split blocks
there too.

## Vegetation

Plantings (the `planting` kind and the `plant` op) and rivers belong to the
preinstalled `nature` plugin; see [nature](nature.md) for species, mixes and
how plants are spaced and seated. City tells nature what plants keep clear
of in its `keep_clear.json` (roads with their sidewalks and turnaround
bulbs, building footprints, ground walks, water, parking and paved
grounds), what they stand on in `stand_on.json` (grounds, draped as drawn),
how a river's water is written in `water.json` (a ground of surface
`water`) and adds the mixes `park`, `yard`, `garden`, `hedge`, `avenue` and
`palms` in `mixes.json`.

```json
{"op":"plant","id":"hedge","points":[[0,-5],[20,-5]],"mix":"hedge","jitter":0}
{"op":"plant","id":"trees","on":"old-town-1","mix":"park","edge":6}
```

`city_fill` plants parks (`mix: park`, clumped, thinning 6 m toward the
street; the paths' walks keep them off the paths) and house yards (in
`houses` and `suburb`: a tree or two and bushes in the front yard, a hedge
along the street up to the driveway, bushes and a small tree in the back
garden; per block one `Yard planting` with a part per yard and one `Hedges`
with a part per hedge). A street or ground tree
(`props.tree`) takes a catalogue style with `plant`:
`"props": {"tree": {"plant": "conifer"}}`.

## Rivers and tunnels

- `river` (a [nature](nature.md#rivers) op) cuts the bed; point heights are
  the water surface, and city's `water.json` makes the water a ground of
  surface `water`. A road given heights above the water becomes a bridge. A
  draped road follows the bed.
- A road more than 6 m under a terrain is a tunnel. Run `road_conform` to open
  the mouths. Lining, lights and headwalls are generated. Each mouth gets a stone portal (pilasters and a lintel, about 5 m clear, set just outside the cut face); `profile.portals: false` leaves them out and `profile.props.tunnel_portal` (`asset` or `prefab`, origin on the road at the mouth, +Z out of the tunnel) swaps in your own model. The exported
  `.heights` file flags the cells the mouths open, so a game can leave them
  out of its ground collider (format in [the MCP
  reference](mcp.md#levels-of-detail-collision-and-heights-in-a-game)).
- Water (a ground of surface `water`) is drawn as a procedural surface, a
`paint.material` sheet: a deep blue-green base, glossy (the lowest roughness
the sheet allows), two crossing sets of elliptical ripples as relief, a
little mottling, and along the banks a 3 m (or 1.5 m) band of lighter
shallows in steps with a line of foam at the edge. The band is the ground's
outline inset (`geo.inset`), its UVs running in from the bank. Open water's
recipe has `clear` 0.25 and the shallows' 0.4 (the generic recipe field: how
much of what lies behind shows through), so the bed shows and the sheet
blends in the editor, the views and a game.
- Street props the city draws itself (lamps, trees, benches, bins, signs,
  poles, parked cars in four colours, bus and tram shelters, exit signs per
  text) are pieces `city/<kind>`, built once and placed by ID, so an export
  stores each once; a profile's own `prefab` or `asset` still replaces one.

## Footbridges

`road_footbridge` puts a pedestrian bridge over a road: `{"op":
"road_footbridge", "id": "fb", "over": "main"}`. `over` is a road ID (the
bridge stands half way along it) or a world `[x, z]` point (on the road's axis
nearest it). The deck runs square across the road, or along `across` (degrees
from +Z toward +X), long enough to clear the carriageway and sidewalks. Its
underside is `clearance` meters (default 5.2) above the road surface and
`width` (default 3) is how wide it is. It writes plain additive brushes in
the group `id`: the deck, a pier under each end, handrails, and boxy steps at
each end down to the ground (`rise` meters of run each, default 0.3 m a
tread). They are placeholders; replace or edit them like any entity. A `walkway` entity
(`<id>-walk`, a kind that draws nothing) holds the way people walk it, ground to
ground over the deck, and publishes it as `walks` segments of kind `bridge`;
use `walkway` for any other elevated way.

## Stunt pieces

Put a `stunt` entity with `piece.shape` of `kicker` (`width`,
`length`, `height`), `loop` (`width`, `radius`, `shift`), `corkscrew` (`width`,
`length`, `radius`, `turns`) or `half_pipe` (`length`, `radius`, `flat`). Each
starts at the entity's origin heading +Z; move and turn it to meet a road. They
get collision. Whether a car makes the loop depends on the game's physics.
Races (a start grid, checkpoints and the `race_course` op) are in [Racing](race.md).
`stunt_place` and `stunt_chain` put them on a road's end, start or any point
along it, turned and banked to match; see [stunt pieces on roads](stunt.md).

## Game data

Export writes what the city's generators publish for a game, joined across
roads, grounds and buildings: `<map>.lanes.json` (`lanes`, `signals`,
`crossings`), `<map>.walks.json` (`walks`), `<map>.parking.json`
(`parking`), `<map>.transit.json` (`stops`, `routes`),
`<map>.buildings.json` (`buildings`) and `<map>.plants.json` (`plants`). Points are world meters, headings
degrees from +Z toward +X. Walk segments meet at shared endpoints; a door or
a ground's walk ends near, not on, a sidewalk, so join any loose end to the
nearest segment within 3 m. Scripts read the same results with
`generated.data(name)`.

### Roads

The road generator publishes, besides `lanes` and `signals`:

- `walks`: segments `{a, b, width, kind, owner, signal?}` in world meters.
  `sidewalk`: the centre line of each sidewalk (at curb height), owned by its
  road, split where a crosswalk meets it; round each intersection's corners
  (owned by the node): a curve through where the two centre lines meet, an
  arc round a roundabout's ring or a turnaround's bulb. `crossing`: each
  crosswalk (3 m wide, 2.3 m into the road from its end, where the road ends
  in a stop or yield and has sidewalks), between the two sidewalks' centre
  lines, `signal` naming the node where it has signals; also over the rails
  at a level crossing (owned by the node) and across a ramp's way in where it
  cuts a sidewalk. `footpath`: the axis of a road with `traffic: false`
  (pedestrian streets too), its full paved width; it meets the neighbours'
  corners at its end. Pieces meet at shared endpoints (well within 5 cm), so
  the walks along a street and across its intersections are one graph. A dead
  end leaves its two sidewalks unjoined. A ramp's end on the road it joins is
  left open (a consumer snaps within 3 m).
- `parking`: street bays `{at, heading, size: [width, length], kind:
  "street", owner, access}` in each parking lane (`profile.parking`): 6 m
  bays along the kerb, or 2.5 m bays nose to the kerb where the lane is 4.5 m
  or wider. They keep clear of crosswalks and stop lines (6.3 m from a
  stopping end, 1 m from an open one), of a right-turn pocket that takes the
  parking lane, of ramps and of 15 m round each stop. `access` lies on the
  traffic lane nearest the bay; `heading` is the way a parked car faces
  (with the traffic beside it).
- `stops`: `{id: "<road>/<n>", kind: "bus" | "tram", at (on the lane the
  vehicle stops in), heading, road, side, platform? (on the sidewalk's
  centre line)}`. Bus stops are where `bus_stop` props stand; a bus_lane road
  without them gets one each way every `profile.bus_stops` meters (default
  400, 0 for none), each with a shelter. Tram roads get one each way every
  `profile.tram_stops` meters (default 400, 0 for none; at least one on a
  road over 30 m), in the innermost lane, with a shelter on the sidewalk
  (the `bus_stop` prop's model when it has one; `bus_stop: {off: true}`
  leaves them out). Shelters are meshes `<road>#stops#n`.
- `routes`: `{id: "bus-<n>" | "tram-<n>", kind, stops?, path}`, one per chain
  of connected roads with that service (bus: bus_lane roads and roads with
  bus stops; tram: tram roads), the chain following the straightest way on
  at each intersection. The path runs along the lane centre lines out to the
  chain's end and back, through the intersections' lane links (lanes.json),
  preferring lanes marked `bus` / `tram`; at each end it jumps across to the
  return lane. `stops` are in the order the route passes them.
- `signals`: each entry keeps `node` and `phases` (lists of road IDs) and
  gains `cycle` (seconds), `timings` (one per phase, same order:
  `{green: road IDs, seconds, amber: 3, red: 2}`) and `walk`
  (`[{crossing: road ID, phase: zero-based, seconds, clear}]`): people cross
  a road during the phase in which its own traffic waits, walking `seconds`
  then `clear` seconds of flashing don't-walk (the road's width at 1.2 m/s);
  green is 18 s + 6 s a lane (15 to 45 s), lengthened to fit 7 s of walk plus
  the clearance. Match a walk to its segments by `owner == crossing` and
  `signal == node`.
- `crossings`: level crossings `{node, at, rails, roads, barriers?,
  lights?}`. Each road approach's half barrier: its post and light stand
  with the node's mesh; its boom is a mesh of its own,
  `<node>#barrier_arm<i>#0` and `#1` (its red and white parts; `entity` is
  the first, `pieces` both), drawn raised. `pivot` is its foot, `toward` the
  way it points when down (across the arriving lanes), `axis` the unit
  rotation axis (toward x up): turning the drawn boom by `angle - drawn_deg`
  about `axis` (right-handed) sets it to `angle`, between `down_deg` 0 and
  `up_deg` 90; `length` 4 m. With a `rail_barrier` model the entry is
  `{entity: the model's id, model: true, pivot}`.

The `roads` report adds `walk_count` (the roads' walk segments),
`crossing_count`, `bay_count` (street bays), `stop_count` and `route_count`.

- Walks: a dead end (one road, no turnaround bulb) joins its two sidewalks
  with a `crossing` segment across the road's end, owned by the node, so a
  dead-end street walks as one piece. A ramp with sidewalks meets its host (`walks.mouths`): its outer sidewalk
  runs to the ramp's end beside the slip lane's pushed kerb; its inner one
  stops at the first point clear of the host's paving. Each joins the
  nearest host sidewalk point it reaches without crossing a carriageway.
  Where the ramp cuts the host's sidewalk (`road/ramp_gap`, used by
  `network.openings`), the drawn sidewalk and its walk both stop where the
  ramp's paving overlaps the sidewalk band, half a meter clear, and beside
  the slip lane both follow the pushed kerb; a `crossing` walk spans the cut. Beside a slip lane the host's sidewalk walk
  is pushed out with its kerb (the same push as road/cross), sampled every
  3 m along the slip lane.
- Stops: bus stops from `bus_stop` props are exactly where road/dress stood
  each prop (dress lists them in `net.bus_stops`), so none is published
  where dress left one out (tunnels, ramps merging, coned stretches). A road
  given `bus_stop` props gets its stops there only; `bus_stops` spacing
  applies to bus_lane roads without them.

### Buildings

Every building publishes its part of four results (joined across buildings
by core; export writes `<map>.buildings.json`, and the lead's walks and
parking exports pick up the rest):

- `buildings`: one entry each: `id`, `address` (when the building has one),
  `footprint` (world `[x, z]` corners, wound with positive area), `base`,
  `height` (from the base to the roof deck or the eaves; a parapet or
  pitched roof stands above it), `floors`, `use` (`garage`; with an
  interior, from its rooms: `shop`, `residential`, `office` or `mixed`),
  `doors` (`at` where the doorway's middle meets the floor at the wall,
  `facing` the heading out of it, `kind` `main` or `shop` (a shopfront
  building's front door) or `garage`, `width` its clear width), `rooms` with
  an interior (`floor`, `use` (`room` for a bare point), `outline` world
  `[x, z]` and `area`: the rectangle a flood from the room's point covers
  with its doors shut, to about 0.15 m) and for a garage `garage: {levels
  (decks, ground and roof included), bays, entry, tower?}`.
- `walks`: a `door` segment from just inside each entrance (0.7 m in) to
  1.5 m outside it at the base height; its outer end lies on the pavement in
  front, not on a sidewalk segment, so consumers snap it to the nearest walk
  within 3 m. With an interior, each floor (`level` = storey) has `corridor`
  and `room` segments: the shortest ways, kept 0.25 m clear of walls, from
  where one arrives (the door, the stair heads) through each doorway to every
  room and stair the walk check reaches; each stair is a chain of `stair`
  segments (level = the floor it climbs from) up the first flight, across the
  half landing and up the second to the landing above, which is where the
  next floor's walk starts. A garage has a `door` at its entry, `deck`
  segments along each deck's aisles joined to each other, the ramps and the
  entry by the shortest straight links that stay on the deck (level = deck by
  height from 0 at the ground), and `ramp` segments up every ramp layout
  (straight, switchback, split level, helix: one per segment of the helix's
  middle line, with `deck` segments through the tower's door at each deck).
  Garages have no pedestrian stair; people walk the ramps.
- `parking`: every garage bay, `kind: "garage"`, `at` its centre on the
  deck, `heading` the way a car parked nose-in faces, `size` [bay, 5],
  `level` its deck and `access` the point on the aisle in front of it.

A helix tower standing outside the footprint is published as
`garage.tower` (world `[x, z]` corners) and warned about when it overlaps
another building's footprint. To check, that garage reads every entity
(`ctx.entities()`), so only its own cached result depends on the rest of the
map. Roads and grounds under the tower are not checked.

Building `address: {street, number}` is optional; city_fill writes it and
the generator passes it through.

Interior floors are drawn in flat colors, not procedural surface sheets, so
the new surface `paths` area wear is not used for them.

Room `outline`s are traced round a flood from the
room's point with its doors shut (a 0.15 m grid, grown back to about the
walls' middles and simplified within 0.15 m), so an L-shaped room reports an
L, and `area` is that outline's.

Interior walks keep 0.25 m clear of every wall's centre line: the straight
graph through doorways, wall ends, stair corners and floor corners is tried
first; a room or stair it cannot reach is walked to along the walk check's
own grid (`geo.flood_trace`), cut short only where the straight line stays
clear. Nothing is ever joined by a line through a wall; a place the walk
check cannot reach is warned about as before and gets no walk.

Doors: buildings with an interior get a `service` door (kind `service`) on
the ground floor of the back or a side wall at least 3 m long that does not
face the street, in the middle-most window bay whose inside the front door's
walk reaches and that is clear of the stair. `service_door: true` asks for
one on any building, `false` leaves it out. It is drawn as a plain door
(facade.door; an open doorway in a hollow building), published in `doors`
with a `door` walk joined to the floor's walks.

Garages get stair cores (enclosed switchback stairs from the ground to the
roof deck). The corner core (3 m wide, about 6 m deep) stands where no ramp,
ramp approach or entry needs the room: a front corner first, then a back
corner, then the middle of a side. Its deck doors are in its side facing the
garage, at its landing; where its front or outer side lies on the outline, a
door there opens to the street at ground level (published as a `service`
door 1.2 m wide, with its `door` walk). In a split-level garage the corner
core keeps to the front half, and a second core stands in the gap between
the halves, between the ramps: each storey's landing opens onto the front
half's deck through its front wall and its long half landing, half a storey
up, onto the back half's deck through its back wall, so `stair` walks join
every deck, front and back. A garage with no room for any core is warned
about: "no room for a stair core: people walk the ramps".

A stair core prefers a place whose front or outer side lies on the
outline, where it gets a street door. `garage.stair_core` (auto, front,
back or side) says which places are tried first; auto tries front corners,
back corners, then the middles of the sides, which slide inward where a
side slants. A core with no face on the outline (a back or side core in a
slanted footprint, or a split level's gap core) is walked to across the
ground deck from a pedestrian door in the nearest outer wall (a gap in the
low wall, clear of the vehicle entry). Every such door is a `service` door
with a `door` walk, so from outside the roof deck is reached by deck and
stair walks without using a ramp.

Helix tower checks against roads follow the road's real centre line: the
same `curve.new` alignment the road generator lays through its nodes and
`via` points (radius and spiral from the road), sampled every 2 m, with half
the profile's width plus its sidewalk each side.

Helix towers standing outside the footprint are also checked against roads
(their real centre line, the `curve.new` alignment the road generator lays,
sampled every 2 m, with half the profile's width plus its sidewalk each side) and grounds: a warning when the tower overlaps
another ground, or leaves the ground the garage stands on.

## Check and export

`plugin_report` `roads` warnings must be read before shipping. Headless views show no point lights.

Export writes the generated geometry, plus `NAME.lanes.json`: lane center lines,
`next` links, each crossing path's `turn`, `beside` for turn lanes and ramp
lanes (which a game merges into or out of), and `signals` with the two phases of
road IDs at each signalled node. Signal timing is the game's. Buildings have
a far level of detail from 200 m (each tier's walls, one pane a bay, lit where
the near level is lit, and the roof; nothing inside), and roads and road nodes
from 250 m (simplified within 0.6 m); `far` in `plugin.json` sets these. Roads,
buildings, jetties and stunts are written to the collision file without authored
colliders; brushes and prefabs still need colliders.
