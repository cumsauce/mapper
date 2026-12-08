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
agent. Read pending proposals with `list_proposals`. A collaborator can
undo or redo their own eligible batches with `map_history`.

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

## World settings

`inspect_map` returns `project.world`: `clear_color` and `atmosphere`, which is
null until added (`planet` of `earth`, `hazy_earth`, `mars`, `venus` or `titan`, `radius_km`, `height_km`, `ground_albedo`, `sky_light`,
`rendering` of `lookup` or `raymarched`, `haze_km`, `sky_samples`). Change it
with `set_world`, passing `doc`, `author`, and the whole `world`. It is host
only and not undoable. Export writes it to the `.map.json`; the BSN does not
carry it. The sky is lit by directional lights in the map;
`set_world` does not create one. As in
Bevy's atmosphere example, give the sun 130000 lux and view it with a camera
exposure of EV100 13; the editor applies that exposure in Lit shading, and an
exported map leaves it to the game.

## Groups

An entity's `group` string collects objects; the editor selects them together.
A subtract brush with a group cuts only additive brushes in that group. An
ungrouped cut reaches every brush it overlaps (or its `targets`).
