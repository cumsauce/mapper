# Mapper

Mapper is a standalone desktop level editor with a shared Automerge document, native Bevy viewport, and stdio MCP tools. Maps use meters and a Y-up coordinate system.

## Building

Build Mapper with the Modeler checkout beside it as `../modeler`. Mapper also needs `../slopkit`, the shared UI component kit (tokens, text, icons and controls on Bevy's headless widgets; no Feathers). The built Mapper app does not require Modeler to be running. Mapper uses the same Manifold C++ kernel for closed-solid measurements. To build offline with a matching prebuilt static Manifold installation, set `MANIFOLD_CSG_LIB_DIR` to its library directory and `MANIFOLD_CSG_LIB_KIND=static`.

```sh
cargo run -- --open examples/courtyard/courtyard.map
```

- **Transform** selects entities and brushes in the Scene outline or viewport. Move, Rotate, and Scale handles are always shown together. Drag an axis handle or enter exact values in the Inspector. A completed drag is one undo step. Escape cancels its preview. The eye buttons in the outline control visibility.
- **Selecting**: hovering outlines what a click would pick in white; the selection is orange. Shift- or Command-click adds or removes. `⌘D` duplicates, `⌘C`/`⌘V` copy and paste, `X` deletes. `⌘G` groups and `⇧⌘G` ungroups; a click picks the whole group and Option-click one member. A cut drawn into a brush becomes its child: listed under it, cutting only it, and moving, duplicating and deleting with it.
- **Draw Brush** draws a box. Pushing into a brush cuts it; pulling out, or drawing on empty ground, adds. `C` flips that for the current draft, a typed negative height goes into the surface, and the Inspector switches a finished brush between Add and Cut. Click a face or the ground, choose the opposite footprint corner, then choose the extrusion height. For exact dimensions, type the width and depth in meters separated by a comma and press Enter. Then type the extrusion height and press Enter again. Escape or right-click cancels. Existing axis-aligned cuts are evaluated when opening a map. Mapper reports intersections between rotated boxes and legacy cutters.
- **Add Entity** places entities, point, spot, directional, or rect lights, and project-defined types, chosen from the icon strip under the tools. Assign an entity's model in the Inspector. Load typed definitions using **File → Load entity definitions**. Model assets live in the project folder. An editable Modeler link uses a source JSON and a self-contained GLB. Set `MODELER_BINARY` when Modeler is outside your path.
- Right-drag to look around. Use A/D and Q/E to pan. In **Perspective**, the default, W/S and the scroll wheel move the camera forward and backward. In **Orthographic**, those controls change the zoom without moving the camera. Switch projection, toggle the grid, or reset the camera from **View**.
- **Shaded** is the default viewport mode. It uses studio lighting to separate faces while you edit. **Lit** previews map lighting. **Fullbright** displays materials without lighting, and **Wireframe** displays edges.

On macOS, drag the empty area of the top bar to move the Mapper window.

File Save writes a portable Automerge `.map` snapshot atomically. The bundled starter map is also readable as JSON. Keep the map and its project-relative assets together. **Export BSN** writes the Bevy scene and its assets and sidecar. Choose a path inside the consuming app’s asset tree.

## Agent-only editing

Brush shapes (wedge, cylinder, cone, sphere, stairs), terrain sculpting, mesh
editing and UVs are available through MCP (`describe_op`, `shape_map`). The
desktop shows the results but has no tools for them yet.

## Materials

A brush takes any tiling material saved in Modeler's library (the map's
`.modeler/materials`, then the shared library, then Modeler's other projects),
on every face or one face, with
its own tile size, offset and rotation. Edit the material itself in Modeler.
The library is local, so collaborators need the same materials.

## Cities and scripts

Roads with junctions, interchanges and street furniture; buildings with
optional walkable interiors; districts, rivers and tunnels; and sandboxed Luau
plugins. These are driven through MCP for now. See [the city
guide](docs/cities.md) and [plugins](docs/plugins.md).

## Editor settings

Camera speed and other editor settings are a Luau file Mapper writes and
re-reads as you save it. See [editor settings](docs/settings.md).

## Shared editing

Agents on the same machine need no invite: `mapper --mcp` works in whatever map is open in a Mapper window. For other people or machines, **Settings > Invite…** or **Invite agent…** starts sharing and saves an invite; a running MCP process joins it with `join_map`. From the command line, the host chooses a saved project and writes a separate invite file for each collaborator. An invite is a credential. Give it directly to its intended participant.

```sh
cargo run -- --open examples/courtyard/courtyard.map \
  --share human.invite --invite-agent agent.invite
cargo run -- --join human.invite --name "Level designer"
cargo run -- --mcp --join agent.invite --name "Layout agent"
```

Agents start in Direct mode. The host can switch an agent to Suggest or revoke their access from the participant picker. Click a participant to follow their camera or current selection. Settings controls presence visibility. Suggestions can be previewed, accepted, or rejected. Connected human guests and agents can edit the shared map. The host owns project file saves, definition imports, and Modeler source edits. A guest can import a self-contained GLB into a saved shared project. Referenced GLBs are synchronized and checked against their hashes.

Disconnected guests can inspect their last synced scene. Mapper reconnects using the same peer identity while the process is running and retries interrupted edits by operation ID. Inviters issue a fresh invite for a new joining process. Offline editing is out of scope.

## MCP

See [AGENTS.md](AGENTS.md) for the agent workflow and where each guide is. Call `describe_op` from an MCP client to look up the live edit schemas.

Use `mapper --mcp` for a standalone document, `mapper --with-mcp` for a local stdio connection in the desktop process, or the `--join` command above for a shared session. Keep stdout reserved for MCP JSON-RPC. Inspect the map first and pass its `doc` and `heads` to `edit_map` as `doc` and `base_heads`. Use a UUID as `operation_id` and preserve it when retrying that edit. Include `suggest: true` to request human review.

`check_spawns` is a read-only MCP tool. Pass the document ID and optionally a visible spawn marker ID, `standing_height_m` (default 1.8), or `max_drop_m` (default 0.5). Results include the evaluated revision, surface IDs, hit positions, and distances. It checks floor support, vertical clearance, and whether the marker is inside an explicit collider using evaluated brushes, mesh patches, terrain, and authored box, sphere, and capsule colliders. Linked models contribute through separately authored colliders. A visible unsupported collider makes the pass result unknown. This is a centerline authoring check. Player width, routes, and runtime-specific collision rules are outside its scope.

`section_map` returns 2D segments where an axis-aligned plane crosses evaluated map geometry and authored box, sphere, and capsule colliders. For example, `{"doc":1,"axis":"y","at_m":1.0}` cuts a horizontal plan at 1 m. Each result gives the plane coordinates and groups segments by stable entity ID and surface source. Filter with `entity_ids` or disable explicit colliders with `include_colliders:false`. Static linked models can contribute visual segments. Unsupported and missing geometry is reported as unavailable. Open surfaces can contribute segments. Coplanar faces and point-only touches are ignored. Use `next_offset` to page results and verify the returned document heads match between pages.

`inspect_geometry` reports world bounds and optionally runs a ray or nearest-surface probe. Supply `scope` as `visual`, `collision`, or `all` (the default), and use `entity_ids` to select objects. The optional `probe` is `{"type":"ray","origin":[0,2,0],"direction":[0,-1,0]}` or `{"type":"nearest","point":[0,2,0]}`. Both accept `max_distance_m`. A hit includes the entity ID, source, world point, geometric normal, and distance. Collision scope uses authored map surfaces plus the same box, sphere, and capsule meshes that export writes. Capsules use total tip-to-tip height along local Y. Curved colliders are faceted. Visual scope uses static linked glTF/GLB geometry. Unsupported geometry is listed as unavailable.

`measure_geometry` returns the closest surface points and their separation for two visible entities, `a` and `b`. Select a geometry `scope` and optionally pass `clearance_m` to check a required gap. Intersecting or touching surfaces have zero separation. Set `solid_overlap:true` to also measure shared volume and containment. An enclosed solid can have positive separation from its container's boundary. Open or incomplete meshes still give surface measurements, and volume failures are reported separately. The solid checks use the same Manifold dependency as Modeler.

`check_route` estimates walking reachability between world positions or visible marker IDs. Optional waypoints, agent radius, height, step, slope, and grid resolution let you check a specific player profile. Endpoints snap to nearby floor samples. This headless authoring check uses the shared Modeler walkability grid and authored Mapper collision surfaces. It returns a structured reachability result and readable blocker evidence. Missing or unsupported collision returns an inconclusive result.

`view_map` returns an offscreen PNG with diagnostic geometry shading and an entity color legend. Choose `front`, `back`, `top`, `bottom`, `left`, `right`, or `iso`. By default it renders visual geometry. Use `scope:"collision"` to see authored collision geometry including authored box, sphere, and capsule colliders. Its lighting and linked model colors are diagnostic and independent of map lights, textures, and the current desktop camera.

`audit_map` returns readiness for authoring, viewport assets, spatial senses, and BSN export. Issues give the affected scopes, severity, and entity ID when known. Pass `output_path` to check the rules for an actual export destination. Omit it to check a same-project export. The tool prepares the export in memory, leaving the project and destination untouched.

Each `put` carries a complete authored entity. Mapper compares it with the supplied base snapshot and changes only fields that differ. Independent edits can land together. Conflicting changes return an error and leave the pending batch unapplied. `select_objects` publishes selection, and `map_history` undoes or redoes changes made by the calling actor.

## Verify

```sh
cargo fmt --all
cargo test
cargo build --release
python3 tests/stdio_smoke.py target/release/mapper
python3 tests/multiplayer_smoke.py target/release/mapper
python3 tests/window_smoke.py target/release/mapper
target/release/mapper --test-plugin builtin/city   # a plugin's Luau tests
```

The multiplayer smoke test requires local UDP sockets. It starts a temporary host, a human connection, and two MCP agents.
