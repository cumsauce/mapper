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
   `open_map` can load a map by `path` or start a new one with `name`. Its
   `migrated` list names the plugins whose `migrate` hooks rewrote entities
   saved with an older plugin schema (see the plugins guide). Save
   unsaved work and resolve pending proposals before switching maps.
2. Call `describe_op { }` to list edit operations and entity kinds. Use
   `describe_op {"kind":"put"}`, `{"kind":"delete"}`, or
   `{"kind":"brush"}` for the runtime reference. `describe_op
   {"kind":"topic:luau"}` gives every Luau function scripts and generators
   can call; `topic:ui` and `topic:plugin.json` cover plugin UI and
   manifests. They are generated from the source.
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

A saved `.map` keeps the map's whole edit history, so it grows with use. Long
lists of numbers (a terrain's heights) are stored in chunks of 512, so an edit
writes and keeps only the chunks it touches: a sculpt costs kilobytes, not a
copy of the terrain. Files saved before that are read as before and chunked on
their next edit. `save_map` with `compact: true` folds the history into one
change (keeping the last 50 edits for undo) and then saves; older heads are
gone, so inspect again, and do not use it on a map others have open.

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

`script` and `plugin` ops take `selection`, the IDs a tool should act on
(scripts read it as `selection`). A script that changes the world settings
makes `shape_map` apply them with its edits, like `set_world` (not as a
suggestion).

`shape_map`'s `{"op":"drop","ids":[...]}` stands entities on the terrain, brush
or mesh patch under their origin, lowest point first. `on` limits what counts as
ground (and may name linked models), and `offset` raises or sinks them.

`view_map` takes either `view` (auto-framed orthographic) or `camera`
(`position`, `target`, `fov_deg`, `above_ground_m`; 1.7 is eye level). Camera
views use the map's sun and an approximate sky; set `map_light` to choose. There
are no shadows. With `textures` or a camera, linked models draw in their base
colors and PNG or KTX2 textures (a JPEG texture draws as its base color); otherwise in
the identifying colors the result lists.
`cut` opens the scene at a plane (`{"axis":"y","at":3}` takes roofs off 3 m up;
`keep` is `below` or `above`), for looking into rooms from above or from a
camera. Images go to 2048 pixels and 12 million triangles.

`view_map` draws everything unless `entity_ids`, `groups` or `kinds` (such as
`terrain`, `road`, `building`, `ground`) restrict it; given several, what any
of them names is drawn. With `detail` `auto` (the default) a picture draws
what the game would: from a camera, whatever is past its kind's `far` distance
at its simpler far level; in a framed view coarser than 0.15 m a pixel, all of
it, with terrain gathered into cells a pixel across. So a whole city fits in
one picture. `"detail": "full"` draws everything as generated. Probes,
sections and measurements always read the full geometry.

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
| `mesh_patch` | Local XYZ `vertices`, triangle `indices`, optional per-vertex `uvs`, and optional `material`. Optional `detail`: `all` (the usual), `near` or `far`, the level of detail it is exported at (see [Levels of detail](#levels-of-detail-collision-and-heights-in-a-game)); `far` patches are only drawn by export. |
| `terrain` | `width`, `depth`, positive `spacing`, and `width × depth` row-major `heights`. X varies fastest. Samples start at local X = Z = 0. Terrain edits add finer `tiles` where they need detail (`level:x:z` to compressed samples, 32 cells a side at half, a quarter... of `spacing`, down to 0.25 m); copy them unchanged and edit heights with the terrain ops. A brush refines to an eighth of its radius (new samples follow a bicubic surface through the old ones, so the ground stays smooth), levelling under a road to 0.5 m, a carved channel to an eighth of its width; untouched ground stays at `spacing`. The base `heights` follow every edit at their own spacing. |
| `linked_prop` | Project-relative `asset` for glTF or GLB, and optional project-relative Modeler `source`. `body` is `static` (the default) or `dynamic`: a loose prop, such as a traffic cone, that a game simulates; export leaves it out of `NAME.collision` and writes `"body": "dynamic"` on its entity in `NAME.map.json`. Textures may be PNG, JPEG or KTX2 (BC1, BC3, BC4, BC5 or BC7, or RGBA8; zstd or no supercompression; Basis Universal is not read). An export's collision takes the model's own colliders, or derives them (see [Levels of detail](#levels-of-detail-collision-and-heights-in-a-game)); Mapper's diagnostics see its visual geometry. |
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
| `audit_map` | Readiness and issue evidence for authoring, viewport assets, diagnostics, and BSN export. `coincident_faces` warns of faces that face the same way within 2 mm of one plane and overlap, which z-fight: the 20 pairs of meshes with the most overlap, where and which way they face |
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
| `terrain_heights` | `id`, `origin` [x, z] world, `spacing`, `width`, `depth`, and `width × depth` world `heights` row by row, X fastest; refines to the grid's spacing (down to 0.25 m) and lies on it. Read heights back with Luau `terrain.samples`. Unrotated, unmirrored terrains |
| `terrain_simplify` | `id`, optional `tolerance` (meters, default 0.01): folds back finer tiles that add less than it to the ground drawn without them; tiles with openings stay |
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
| `delete` | any of `ids`, `group`, `kind` (such as `road_node`); deletes them all, with cuts aimed only at them; then plugins' `deleted` hooks tidy up in the same change (the city plugin rejoins a road a deleted suburb's cul-de-sacs split) |
| `rename_group` | `from`, `to` |

Plugins add more ops; the built-in `city` plugin's (`road`, `road_junction`,
`road_interchange`, `road_route`, `road_conform`, `road_grid`, `city_fill`,
`city_grid`, `river`,
`building_interior`, `weathering`) are in [the city guide](cities.md).
`describe_op {}` lists them under `plugin_ops`, and `describe_op` with one's
name gives its arguments' schema.

Triangle numbers count `indices` in threes. Copies are named `id-2`, `id-3`
and so on, and take along the cuts that target only them. The editor and
textured views blend a painted terrain's layers at their own tile sizes (splat
mapping). glTF has no splat standard, so the exported GLB carries a baked
picture of up to 2048 pixels a side for generic viewers, which large terrains
soften, plus the layers and weight maps in that material's
`extras.mapper_splat` for an engine to blend itself: layer 0 covers
everything, and channel `n` of the weight maps blends layer `n + 1` over those
before it.
`mapper_terrain` reads each layer's textures from above on flat ground and,
where the ground is steeper than about 20 degrees from level, along the three
world axes blended by the normal (triplanar), so a layer's texture does not
stretch down a cliff.
A game can also insert `mapper_terrain::TerrainVariation { amount, scale_m }`
as a resource: each layer's color then drifts in brightness and warmth over
world-space patches `scale_m` across, so painted slopes read as varied ground
from far off. The default amount is 0, which draws none.

`view_map` with `"textures": true` draws materials and paint with normal,
roughness, metallic and emissive maps under a fixed sun and sky. It has no
shadows or reflections of the scene.

```json
{"op":"terrain_sculpt","id":"ground","mode":"raise","at":[4,2],"radius":6,"amount":1.5}
```

## Cities and scripts

Roads, buildings, districts, rivers, tunnels, reusable blocks and stunt pieces
are in [the city guide](cities.md). Luau scripts that drive these same
operations are in [the scripting guide](scripting.md), and installable
[plugins](plugins.md) are managed with `list_plugins` and `manage_plugins`;
preinstalled ones such as `city` are on unless the project disables them.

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
markings or weathering. The shader (`layered.wesl`) and the headless viewer
(`surface.rs`) compute the same surface. A surface recipe's wear is a list of
`tracks`, bands along it (`at`, `half`, `grime`, `polish`, `sink`, `rut`,
`scuff`, `mottle`); the engine knows nothing of lanes, and older recipes'
`lanes` and `rut` are read as the tracks a lane leaves. Wear over an area is a list of `paths` (at most 32): each a capsule from `a` to `b` in surface coordinates `[x across, s along]` (a disc when `a` equals `b`), with radius `half` and the same `grime`, `polish`, `sink`, `rut`, `scuff` and `mottle` as a track. Its strength falls off as `1 - (d / half)^2`, `d` being the distance to the segment. A recipe's `clear` (0 to 1, default 0) is how much of what lies behind shows through, as for water; a clear or feathered surface is blended. Unlike a track's, a path's `grime`, `polish` and `sink` apply in full whatever the recipe's `age`, so a surface can be worn along paths and otherwise new: whoever lays the paths scales them. Where paths overlap they wear as one (the most of each field); tracks still multiply. `cargo run -p mapper_terrain --example snapshot -- x.mapper.glb
out.png` draws an export without opening a window.

## Levels of detail, collision and heights in a game

Export writes `NAME.mapper.glb` (what is drawn), `NAME.collision`, and a
`NAME.terrain-N.heights` per terrain; `NAME.map.json` names them.

- **Levels of detail.** A generator kind may declare `far` in its
  `kind_docs`: `{"from_m": 200, "error_m": 0.5, "smallest_m": 2}` (the city
  plugin does for buildings, and for roads and road nodes from 250 m). What
  each entity of such a kind builds becomes two glTF nodes placed at its
  middle, with `extras.mapper_lod` `{"level": "near", "until_m": 200}` and
  `{"level": "far", "from_m": 200}`. The near node is everything but the
  patches its generator emitted with detail `far`. The far node is those
  patches plus the rest but `near` ones, simplified until no corner moves more
  than `error_m` meters, leaving out pieces smaller across than `smallest_m`.
  Other generated geometry is joined by material in 96 m square cells and
  drawn at every distance. `MapperTerrainPlugin` gives each level's meshes a
  Bevy `VisibilityRange` (`mapper_terrain::Lod`) that cross-fades within 5% of
  the switching distance, measured from the node's origin. A game that does
  not use it must do the same, or it draws both levels.
- **Terrain from its heights.** Instead of the glb's terrain mesh, a game
  can draw a terrain's `.heights` with continuous levels of detail:
  `Heights::read` the file and spawn `mapper_terrain::TerrainLod::new(heights)`
  (with `MapperTerrainPlugin`). It draws one 32-cell grid per quadtree patch,
  dense by the active camera and twice as coarse each time the distance
  doubles; vertices morph to the coarser grid before a patch gives way, so
  nothing pops or cracks (CDLOD, Strugar 2010). Open cells are not drawn.
  `detail` (default 4) is how many patch sizes the finest level reaches;
  `surface` is its `StandardMaterial` and `splat` optional painted layers.
  Heights lie in the entity's frame, so give an exported file the default
  transform. Ray casts should skip the `LodPatch` entities, whose grids are
  flat until the shader lifts them. The editor viewport draws terrains this
  way too. `cargo run -p mapper_terrain --example
  snapshot -- NAME.terrain-0.heights out.png eye target` draws one.
- **Repeated pieces.** The copies a prefab makes (an `instance`, or a
  generator's `place` of a group or of a piece it built with `out.piece`)
  are drawn once: copies whose triangles agree, in the
  frame of their first member, to 1 mm (normals to 0.002; UVs too unless the
  material is a plain `#` or `glow:` color) become one glTF mesh, and each copy
  is a node that draws it with its own `translation` and `rotation`. This is
  core glTF (no extension), so every viewer reads it; Bevy shares one mesh asset
  between the nodes and batches them. Pieces with fewer than 12 triangles, and
  pieces placed once, are joined into their cell as before, and an export holds
  at most 16,384 copy nodes (the pieces that save the most triangles first).
  Copies of a kind with a `far` level get a near and a far node each, with
  `extras.mapper_lod`, measured from the copy. Brushes in prefabs are joined
  with the map's other brushes and textured along the world axes, so their
  copies only match when untextured and apart from other brushes; mesh patches
  always match. Collision is unchanged.
- **What is drawn.** Generated meshes lose the corners that removing moves
  less than 2 mm (flat runs of triangles); seams between materials and
  triangles with their own UVs stay. Corners that agree in position (to
  0.1 mm) and UV, and whose normals are within 20°, share a vertex with
  their mean normal: a curved road shades smooth, a kerb stays sharp. A
  primitive with up to 65,536 vertices has 16-bit indices. Each image is
  stored once however many materials use it, and numbers are written as the
  `f32` they are (`0.4`, not `0.4000000059604645`). Triangles that share
  one UV map (an affine map over the plane, or the material's projection)
  are simplified as a group and keep their texture where it was.
- **Compression.** By default (`export_map` `compact`, true) the glb's
  geometry is `EXT_meshopt_compression` (listed in `extensionsRequired`):
  positions and UVs on a 0.5 mm grid, normals to 11 bits, all decoding to
  `f32` through meshopt's exponent filter, one compressed buffer view per
  stream kind for the whole file, and a fallback buffer holding nothing.
  Bevy's glTF loader does not read the extension:
  `MapperTerrainPlugin` registers a loader for `.mapper.glb` that decodes it
  (`mapper_terrain::compact::decode`) and hands the plain glb to Bevy's.
  Other engines decode it with meshoptimizer, or export with `compact:
  false` for plain `f32` buffers. A hilly city's glb went from 38.6 to
  13.4 MB, a town's from 9.8 to 3.9 MB.
- **Scenes.** The glb's scene 0 is the whole map, for any glTF viewer. Each
  further scene is one part at its own origin: an entity's levels of detail,
  a cell, or a repeated piece. The BSN has an entity per part and per copy,
  named `NAME:part`, whose `Transform` places it and whose
  `bevy_world_serialization::components::WorldAssetRoot("NAME.mapper.glb#SceneN")`
  spawns that scene, as Bevy spawns any glTF scene: each mesh and material is
  one asset however many entities draw it, and copies batch. Transforms are
  written as patches, leaving out an identity rotation and unit scale.
  `cargo run -p mapper_terrain --example snapshot -- NAME.bsn out.png` loads
  the BSN as a game does (with `jackdaw_bsn`) and draws it.
- **Collision** (little-endian). Compact (the default), `MCL2`: `u32`
  vertex count, `u32` index count, `u32` byte length of the vertices, the
  XYZ vertices as a meshopt vertex buffer (version 0, exponent filter, 0.5 mm
  grid, 12-byte stride), then the triangle indices as a
  meshopt index buffer to the end (it may rotate a triangle's corners, never
  its winding). With `compact: false`, `MCL1`: `u32` vertex count, `u32`
  index count, `f32` XYZ vertices, `u32` triangle indices.
  `mapper_terrain::compact::collision` reads either. Brushes, mesh patches and
  what solid kinds build are welded and simplified per entity until the surface
  moves at most 3 cm, so the bevels and joints of stones and trims go and kerbs
  and steps stay. `far` patches never collide. Linked models follow.
  One that declares colliders (`KHR_physics_rigid_bodies`, as Modeler exports
  them) collides as those, triggers left out, whoever placed it. One without
  collides if it is authored or placed by a solid kind, as its nearest level
  of detail without parts under 25 cm, simplified harder (a car becomes its
  convex hull); a plant without (most of its surface alpha-masked) collides
  only as the root bone of its `sway` skeleton, its trunk. Terrains are left
  to their heights. Authored `collider` entities come last, as they are.
- **Heights** (`MHT2`, little-endian):

  | Bytes | What |
  | --- | --- |
  | 4 | `MHT2` |
  | 4 + 4 | `width`, `depth`: samples along X and Z (`u32`); a terrain with finer tiles is resampled at its finest spacing over its whole extent |
  | 5 × 4 | origin X, origin Z, spacing, lowest and highest height (`f32`, world meters) |
  | the rest | a raw deflate stream of 3 bytes a sample, in three planes |

  Each height is a `u16` from lowest (0) to highest (65535), row by row with X
  fastest, stored as its zigzagged difference from the sample before it in its
  row (from 0 at a row's start). The planes are those differences' low bytes,
  then their high bytes, then a flag byte a sample: bit 0 set means the cell
  whose lowest corner is this sample is open (a terrain `holes` cell, such as a
  tunnel mouth); the last row and column are 0.

  `mapper_terrain::heights::Heights::read` reads it, and
  `mapper_terrain::heights::unpack` gives the older plain `MHT1` layout (same
  header, then the `u16` heights themselves and the flags). Both take `MHT1`
  files too.
- **Textures.** By default (`export_map` `textures`, `ktx2`) baked material
  and terrain textures are KTX2 files (BC7, with mips, zstd) in
  `textures/mapper/` under the asset root, which the glb names by relative
  URI (`../../textures/mapper/<hash>.ktx2`). Each is named by its pixels and
  written once, so maps that use the same material share it; an export never
  deletes them, and they ship with the maps. `MapperTerrainPlugin` reads them
  into the glb as it loads. Splat weight maps stay PNG inside the glb.
  Prefer KTX2 whenever the engine loads it (Bevy with `ktx2` and `zstd_rust`,
  on a GPU with BC formats: desktop and Macs). Use `textures: "png"` (the
  default with `compact: false`) for mobile, the web, or a viewer that
  cannot read KTX2; the PNGs are then inside the glb.
- **Painted terrains.** The glb's mesh for one is simplified to within 3 cm
  (games draw it from its heights), and its standard material is a 512-texel
  color picture for viewers without `mapper_terrain`; the splat map is in the
  material's extras.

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
