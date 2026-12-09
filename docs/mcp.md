# Mapper MCP reference

Mapper speaks stdio MCP. A client starts `mapper --mcp` and exchanges
JSON-RPC over stdin and stdout. For the installed macOS build, the executable
is `/Applications/Mapper.app/Contents/MacOS/mapper`.

| Launch | Session |
| --- | --- |
| `mapper --mcp` | Standalone headless map |
| `mapper --with-mcp` | Native editor window and MCP on the same document |
| `mapper --mcp --join agent.invite --name "Layout agent"` | Existing shared map using a host-issued invite |

## Inspect and edit

1. Call `inspect_map { }` to get the active `doc`, `heads`, project,
   connection state, and stable entity IDs. For a standalone process,
   `open_map` can load a map by `path` or start a new one with `name`. Save
   unsaved work and resolve pending proposals before switching maps.
2. Call `describe_op { }` to list edit operations and entity kinds. Use
   `describe_op {"kind":"put"}`, `{"kind":"delete"}`, or
   `{"kind":"brush"}` for the runtime reference.
3. Pass the current `doc` and the snapshot's `heads` as `base_heads` when
   sending an `edit_map` batch. Supply a UUID as `operation_id`. Keep the
   same operation ID, base heads, and command payload for a retry. Use a
   fresh UUID for a new intent. Resolve conflicts against a fresh snapshot.

Two commands make up an edit batch.

| Command | Effect |
| --- | --- |
| `{"command":"put","entity":{…}}` | Create or update a stable entity ID. Send the entire entity, including unchanged fields from the inspected snapshot. |
| `{"command":"delete","id":"entry-marker"}` | Delete the entity with that ID. |

A put against an earlier snapshot preserves concurrent changes to independent
fields. Changes to the same field, and edits racing a delete, can conflict.
A failed command leaves the batch unapplied. Set `suggest: true` to propose
the whole batch for review. The host can require suggestions for an attached
agent. Read pending proposals with `list_proposals`.

`map_history` undoes or redoes your own latest change: edits, shaping and world
settings alike. A new edit ends the redo stack, and an edit that changes nothing
is not a step. If someone else has since changed what a step touched, the call
fails with "Skipped one undo" and drops that step, so the next call reaches the
one before it. An accepted suggestion belongs to the reviewer's history.

To change part of an entity, use `{"command":"patch","id":"crate","set":
{"transform":{"translation":[2,0,1]}}}`. Objects in `set` merge, arrays and
values replace, and `null` clears an optional field such as `group`. Unknown
fields are errors. The patch applies to the entity as of the edit's base heads.

On a large map call `inspect_map` with `summary: true`, then read what you need
with `ids`, `group`, `name`, `kind` or `area` (`min` and `max` as `[x, z]`).
`matched` and `total` report how much was filtered.

`list_assets` lists the glTF models beside the map with their size, bounds
relative to the origin, and triangle count.

`shape_map`'s `{"op":"drop","ids":[...]}` stands entities on the terrain, brush
or mesh patch under their origin, lowest point first. `on` limits what counts as
ground (and may name linked models), and `offset` raises or sinks them.

`view_map` takes either `view` (auto-framed orthographic) or `camera`
(`position`, `target`, `fov_deg`, `above_ground_m`; 1.7 is eye level). Camera
views use the map's sun and an approximate sky; set `map_light` to choose. There
are no shadows. With `textures` or a camera, linked models draw in their base
colors and PNG textures; otherwise in the identifying colors the result lists. Images go to
2048 pixels and 5 million triangles.

This example places a brush whose top is at 1 m. Replace the document ID and
head with values from the actual snapshot, and give the edit a fresh UUID.

```json
{
  "doc": 1,
  "base_heads": ["<head-from-inspect_map>"],
  "operation_id": "2b8764ff-8c83-44b8-8845-a2ea4a711df1",
  "author": "Layout agent",
  "description": "Place an entry platform",
  "commands": [
    {
      "command": "put",
      "entity": {
        "id": "entry-platform",
        "name": "Entry platform",
        "revision": 0,
        "transform": {
          "translation": [0, 0.5, 0],
          "rotation": [0, 0, 0],
          "scale": [1, 1, 1]
        },
        "kind": {"type": "brush", "operation": "add", "size": [2, 1, 2]}
      }
    }
  ]
}
```

## Authored entity kinds

The transform uses world translation in meters and intrinsic XYZ rotation in
radians. The native Inspector displays rotation in degrees. Brush and collider
dimensions are local and the transform scales them. Use
`project.definitions` from `inspect_map` to look up game-specific component
names and field types for an entity's `components` object.

| `kind.type` | Fields and interpretation |
| --- | --- |
| `brush` | `operation` is `add` or `subtract`, `size` is XYZ. A subtract brush cuts every additive brush it overlaps unless `targets` lists the additive brush IDs to cut. The origin is the box center. Additive boxes can rotate. Legacy cuts work on axis-aligned brushes. |
| `mesh_patch` | Local XYZ `vertices`, triangle `indices`, optional per-vertex `uvs`, and optional `material`. |
| `terrain` | `width`, `depth`, positive `spacing`, and `width × depth` row-major `heights`. X varies fastest. Samples start at local X = Z = 0. |
| `linked_prop` | Project-relative `asset` for glTF or GLB, and optional project-relative Modeler `source`. Linked models contribute visual geometry. Author a collider separately when movement should be blocked. |
| `light` | `light_type` (`point` by default, `spot`, `directional`, or `rect`), RGB `color`, `intensity`, and `range`. All but point shine along local -Z. Intensity is lumens, or lux for directional, which ignores range. Lit viewport mode previews authored lights. |
| `collider` | `shape` is a tagged `box` with XYZ `size`, `sphere` with `radius`, or `capsule` with `radius` and total Y-axis `height`. Legacy ownerless `mesh` colliders lack geometry for diagnostics or export. |
| `marker` | `category` is a project-defined string. Visible `spawn` markers are checked by `check_spawns`. Visible markers can be used as route waypoints. |

## Read the result

Use the input schema presented by the MCP client for exact arguments.

| Tool | Use |
| --- | --- |
| `inspect_map` | Authored objects, definitions, document heads, and session state |
| `inspect_geometry` | World bounds, nearest surface point, or ray hit |
| `measure_geometry` | Closest points on two entities, clearance, and optional shared volume or containment for closed solids |
| `section_map` | Axis-aligned section segments by entity. Page with `next_offset` and check that heads match across pages. |
| `check_spawns` | Floor support, vertical clearance, and enclosing colliders at visible spawn markers |
| `check_route` | Approximate reachability for an agent's radius, height, step, and slope limits |
| `view_map` | Offscreen diagnostic PNG with geometry colors and a legend |
| `audit_map` | Readiness and issue evidence for authoring, viewport assets, diagnostics, and BSN export |
| `select_objects` | Publish an active selection to the native/shared viewport |
| `save_map` | Persist the active project atomically. Save under a project directory before working with linked assets. |
| `export_map` | Write a BSN package and its generated assets. Audit the destination first. |

When a tool reports an unavailable surface or unknown readiness, preserve that
qualification in the result. Route estimates use a sampled collision grid.
Diagnostic PNGs use fixed lighting and geometry colors, darken farther
surfaces, and outline silhouettes, creases, and depth steps. Pixel colors
therefore vary from the legend's base colors. Solid volume queries
require closed surfaces. The [project README](../README.md) has build,
multiplayer, and export instructions.

## Materials

A brush `material` is `"#RRGGBB"`, a project-relative PNG or JPEG, or
`"mat:NAME"` for a tiling material saved in Modeler's library. `mapping` is
`{"tile": meters, "offset": [u, v], "rotation": degrees}`; without `tile`, a
Modeler material uses its own and an image repeats every meter. `faces`
overrides both per face, for example
`{"top": {"material": "mat:sand", "mapping": {}}}`. Faces are `top`, `bottom`,
`front` (+Z), `back`, `left` and `right` (+X). Export fails on a missing
material.

Author materials with Modeler's MCP (`material_ops`), then save each one with
`material_catalog` `save`, giving a description and tags; unsaved working
materials are not visible here. Mapper looks in `.modeler/materials` above the
map, then the shared library, then the other projects Modeler has saved into.
The first folder holding a name wins. An open window redraws within a second or
so of a save.

`list_materials` takes `doc`, an optional `query` (matched against name,
description and tags) and `thumbnails` (default true). It returns each
material's value, tile size, description, tags and folder, with a sheet picturing
the first `pictured` of them on spheres, left to right then down.

## Brush shapes and cuts

A brush's `shape` is fitted into its `size`: `{"type":"box"}` (default),
`{"type":"wedge"}`, `{"type":"cylinder","sides":16}`,
`{"type":"cone","sides":16}`, `{"type":"sphere","segments":16}`,
`{"type":"stairs","steps":8}` or
`{"type":"arch","segments":12,"thickness":30}` (a half ring spanning X; the
thickness is a percentage). Wedges and stairs are low at +Z and full height
at -Z. Any additive shape can be cut by any subtract shape at any angle. Faces
of a curved or sloped surface take the face name they point closest to.

## Shaping: terrain, meshes, UVs and groups

`shape_map` takes `doc`, `author`, `description`, an `ops` array, and the same
`suggest`, `operation_id` and `base_heads` as `edit_map`. Operations run in
order and land as one edit. They are computed from the current map, so after a
timeout inspect before sending them again.

| `op` | Fields |
| --- | --- |
| `terrain_create` | `id`, `center`, `size` [x, z], `spacing`, optional `material` |
| `terrain_sculpt` | `id`, `mode` (`raise`, `lower`, `smooth`, `flatten`), `at` [x, z] world, `radius`, `amount`, `height` for flatten |
| `terrain_noise` | `id`, `amount`, `feature` (meters between hills), `seed` |
| `brush_to_mesh` | `id`; applies its cuts, keeps the main material only |
| `mesh_move` | `id`, `vertices`, `by` |
| `mesh_extrude` | `id`, `triangles`, `distance` |
| `mesh_delete` | `id`, `triangles` |
| `mesh_uv_project` | `id`, optional `mapping`; renumbers vertices |
| `mesh_uv_set` | `id`, `vertices`, `uvs` |
| `terrain_paint` | `id`, `material` (`#RRGGBB` or `mat:`), `at`, `radius`, `strength` 0 to 1; painting the terrain's own material wears paint away |
| `array` | `ids`, `count`, `offset` |
| `mirror` | `ids`, `axis` (`x`, `y`, `z`), `at`, `copy` (default true) |
| `scatter` | `id`, `count`, `min` [x, z], `max`, `seed`, optional terrain `on`, `spin` |
| `group` | `ids`, `group` (omit to ungroup) |
| `rename_group` | `from`, `to` |

Triangle numbers count `indices` in threes. Copies are named `id-2`, `id-3`
and so on, and take along the cuts that target only them. The editor and
textured views blend a painted terrain's layers at their own tile sizes (splat
mapping). glTF has no splat standard, so the exported GLB carries a baked
picture of up to 2048 pixels a side for generic viewers, which large terrains
soften, plus the layers and weight maps in that material's
`extras.mapper_splat` for an engine to blend itself: layer 0 covers
everything, and channel `n` of the weight maps blends layer `n + 1` over those
before it.

`view_map` with `"textures": true` draws materials and paint with normal,
roughness, metallic and emissive maps under a fixed sun and sky. It has no
shadows or reflections of the scene.

```json
{"op":"terrain_sculpt","id":"ground","mode":"raise","at":[4,2],"radius":6,"amount":1.5}
```

## Cities: reusable blocks, roads and buildings

These are authored entities that generate geometry. Editing one regenerates it,
in an open window too. Call `describe_op` with `instance`, `road`, `road_node`
or `building` for every field.

**Reusable blocks.** Build a master once, off to the side, and `group` it. Then
`{"op":"prefab_place","id":"lamp-1","prefab":"lamp","at":[4,0,2],"yaw":0}`
places a live copy (an `instance`); editing the master changes every copy.
Brushes, meshes, models, lights, colliders and other instances are copied, and
cuts stay inside the copy.

**Roads.** `shape_map` `road` adds a road through world points:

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
  gravel verge that breaks up into the ground (solid without the plugin) (run `road_conform` so the ground meets it). A building's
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
  `leaves` and `beside`.
- A host's sidewalk stops where a ramp comes in and runs round its slip lane.
- Roundabouts circulate as many lanes (up to three) as their widest approach.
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
- Kinds without a model are drawn as plain placeholders and listed in
  `inspect_roads` warnings; replace them before shipping a map.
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

`inspect_roads` reports lengths, tightest curves, steepest grades, problems,
lane count and the **blocks** the roads enclose. A block's `corners` are world
`[x, z]` points inside the sidewalks.

**Stunts.** Put a `stunt` entity with `piece.shape` of `kicker` (`width`,
`length`, `height`), `loop` (`width`, `radius`, `shift`), `corkscrew` (`width`,
`length`, `radius`, `turns`) or `half_pipe` (`length`, `radius`, `flat`). Each
starts at the entity's origin heading +Z; move and turn it to meet a road. They
get collision. Whether a car makes the loop depends on the game's physics.

**Buildings.** Put a `building` with a `footprint` of local `[x, z]` corners.
`facade` sets floors and heights, window bays, shopfront, parapet and materials;
`window_prefab` places a group in every upper window.

**Intersections.** `{"op":"road_junction","at":[0,0],"control":"signals"}` sets
the nearest `road_node` (or give `node`) to `none`, `signals`, `stop` or
`roundabout` (`island_radius`, default 8). Signals and stop signs are generated
as simple placeholder geometry. `profile.turn_lane` is a turn lane's length
before each intersection: left turns from a median of 2.5 m or more, else right
turns from parking. Boulevards have 30 m by default.

**Interchanges and ramps.** Cross a highway with a road at least 3 m higher or
lower, then `{"op":"road_interchange","id":"ic","highway":"hw-1","cross":
"over-1","reach":150,"spread":40}` adds the four ramps of a diamond. Both IDs
are single road segments that actually cross. Lengthen `reach` if the ramps are
too steep. One ramp is a `road` entity with `merge` (`at`, `exit`, `lane`,
`taper`), starting at a `road_node` and ending alongside the road at `at`.

**Routing over terrain.** `{"op":"road_route","id":"pass","terrain":"ground",
"from":[-90,0],"to":[90,0],"max_grade":0.08,"water":0}` finds a way that keeps
the grade down, goes round water and favors existing roads, then draws it. Run
`road_conform` afterwards, and check `max_grade_percent` in `inspect_roads`:
curve easing can make it slightly steeper than asked.

Export writes the generated geometry, plus `NAME.lanes.json`: lane center lines,
`next` links, each crossing path's `turn`, `beside` for turn lanes and ramp
lanes (which a game merges into or out of), and `signals` with the two phases of
road IDs at each signalled node. Signal timing is the game's. Roads and
buildings and stunts are written to the collision file without authored
colliders; brushes and prefabs still need colliders.

## Working in an open editor

Open a map in Mapper and agents on the same machine work in it: `mapper --mcp`
finds the window, and `inspect_map` reports `"window": true`. Nothing needs to
be invited or configured. Edits appear on screen and are undoable.

- `inspect_map` attaches to the open window (the most recently changed one if
  there are several), unless this process has already opened or edited a map of
  its own.
- `open_map` with the path of a file that is open joins that window.
- `open_map` with another path, or none, gives a private map with no window.

The window listens on a socket only the current user can reach. For an agent on
another machine, use **Settings > Invite agent…** and `join_map`; the invite is
a credential.

## Painted terrain and roads in a game

Add `mapper_terrain = { path = "../mapper/crates/mapper_terrain" }` and
`MapperTerrainPlugin` to a Bevy 0.20 app, then load the exported scene as usual.
Meshes with splat or road data replace their fallback material once the
textures load; without the plugin a road shows its surface material with no
markings or weathering. The shader (`road.wesl`) and the headless viewer
(`surface.rs`) compute the same surface. `cargo run -p mapper_terrain --example snapshot -- x.mapper.glb
out.png` draws an export without opening a window.

## World settings

`inspect_map` returns `project.world`: `clear_color` and `atmosphere`, which is
null until added (`planet` of `earth`, `hazy_earth`, `mars`, `venus`, `titan` or `custom`, `radius_km`, `height_km`, `ground_albedo`, `sky_light`,
`rendering` of `lookup` or `raymarched`, `haze_km`, `sky_samples`, and the
optional `air` and `sun`). `air` replaces the planet's gas, dust and absorbing
layer with your own colors, thicknesses and scale heights; the `custom` planet
always has one. `sun` places the sun from the body's rotation, orbit, latitude,
axial tilt and north, with its angular size and lux; changing it aims the
directional light named `Sun`, else the first, in the same edit. Change it
with `set_world`, passing `doc`, `author`, and the whole `world`. It applies
directly (a joined agent needs direct-edit permission, not Suggest). Export writes it to the `.map.json`; the BSN does not
carry it. The sky is lit by directional lights in the map;
`set_world` does not create one. As in
Bevy's atmosphere example, give the sun 130000 lux and view it with a camera
exposure of EV100 13; the editor applies that exposure in Lit shading, and an
exported map leaves it to the game.

## Groups

An entity's `group` string collects objects; the editor selects them together.
A subtract brush with a group cuts only additive brushes in that group. An
ungrouped cut reaches every brush it overlaps (or its `targets`).
