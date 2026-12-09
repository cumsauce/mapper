# Mapper handoff

Last verified December 8, 2026. Read [AGENTS.md](AGENTS.md) before editing a
map. [The MCP reference](docs/mcp.md) describes the tool and operation contracts.

## Current checkpoint

- Standalone Object mode has Transform, Draw Brush, and Add Entity. Mapper
  supports shared editing through Iroh, Automerge snapshots, direct and
  suggested edits, participant presence, and Bevy BSN export.
- The sibling Modeler workspace supplies `modeler_ui`, `scene_queries`,
  `scene_solids`, and `scene_raster`. Keep reusable geometry and rendering
  primitives there. Keep map collaboration, authored entities, and export
  policy in Mapper.
- MCP covers map edits, operation discovery, selection and history, readiness
  audit, geometry and solid measurements, cross-sections, spawns, routes,
  diagnostic views, file save, and export. On this Mac, Codex Desktop has a
  user-level `mapper` entry pointing at the installed app's headless service.

## Evidence and reproduction

- Agent gaps closed (December 8): `inspect_map` summary and filters,
  `list_assets`, `patch` commands, `shape_map` `drop`, and `view_map` camera
  views under the map's sun (perspective raster in Modeler's `scene_raster`).
  On a copy of the 123-object beach: summary 19 KB against 183 KB, 22 assets
  measured, and an eye-level view rendered. Unit tests and the three smokes
  passed. Linked models draw in their base colors and PNG textures (not normal or
  roughness maps) in camera and textured views.
- Scene outline: group and brush-with-cuts lines fold; rows drag onto
  a group (or a row in it) and onto empty space to ungroup, as one undo step;
  the sidebar scrolls. Design updated first and checked in the browser; the app
  has unit coverage for the drop edits only, not an on-screen check.
- Groups in the outline: a folder line selects the group and its arrow folds
  it; an item line selects one object. In the viewport a click picks the group,
  clicking a member again picks it, and Option picks a member straight away.
- A selection of several objects has one gizmo at its center; move, rotate and
  scale act on all of them about it. Unit tested, not checked on screen.
- Sun sliders move the drawn sun while dragging and commit on release.
- Undo/redo reworked (December 8). Causes fixed: stored floats read back
  inexactly, so moves were refused as "changed" (now `float_roundtrip`); the
  error was never shown; one such step blocked all earlier ones; redo survived
  new edits; no-op edits were steps; guest and headless world changes and
  accepted suggestions landed in the wrong history; adding or removing an
  atmosphere took two undos. Regression tests are in `src/workspace.rs`.
  Cmd/Ctrl+Y also redoes, and undo is ignored while the mouse button is held.
- World tab: sun controls at the top of Atmosphere, editable air for any body,
  a `custom` planet, and `modeler_ui`'s pill slider, following the design.
  Open: design preset numbers (air, sun lux) differ from `Air::preset` and the
  app's 130000 lux.
- `cargo test` (86) and the stdio, multiplayer and window smokes passed; the
  signed build is installed.

- MCP-only features, UI to be designed later: brush shapes, cuts by any shape
  at any angle (all brushes now go through the solid kernel,
  `src/geometry/brushes.rs`), and `shape_map` for terrain, mesh, UV and group
  operations (`src/shaping.rs`). See docs/mcp.md.
- Added the same day: arch shape, terrain painting, array/mirror/scatter,
  `list_materials`, textured `view_map` (needs `render_diagnostic_with` in
  Modeler's `scene_raster`), and terrain/mesh tile sizes. Through the service,
  spawn checks, routes over stairs and a hill, and the audit passed, and a
  textured view was inspected. The shapes were not looked at in the desktop
  window.
- Painted terrain is splat-mapped: `src/desktop/terrain.wesl` blends tiled
  layers on the GPU, textures have mipmaps and anisotropic filtering, textured
  views shade with metallic-roughness PBR, and the GLB carries the layers and
  weights in `extras.mapper_splat` beside a baked fallback. A painted terrain
  and a textured wall were checked in the installed app, and the exported
  extras were read back.
- The status bar's Command key is drawn as an icon (the bundled fonts lack it),
  checked in the installed app. `shape_map` no longer conflicts with its own
  earlier edits after an inspection; the stdio smoke covers it.
- Route checks no longer treat the ground under a thin deck as floor
  (`scene_queries`, tested). Joined agents can `set_world` when allowed direct
  edits, `join_map` lets a running MCP process join from an invite, and
  Settings > Invite starts sharing in a normally launched window. Menus draw
  ⌘ and ⇧.
- Terrain drawing moved to `crates/mapper_terrain`, which a Bevy game adds as a
  plugin to blend painted terrain from the exported GLB; its headless
  `snapshot` example was inspected.
- Modeler's five failing car body tests are left alone, by request.
- `mapper --mcp` now works in the map an open window shows, over a per-user
  local socket (`src/attach.rs`), with no invite. `tests/window_smoke.py` covers
  it, and an agent edit was seen to appear in a real window. Windows and MCP
  processes started before this build need a restart. Unix only.
- Materials: Modeler's engine moved to its `crates/modeler_material`; Mapper
  loads tiling materials from Modeler's library, per brush or per face, with
  tile size, offset and rotation (`src/material.rs`,
  `src/desktop/materials.rs`). Brush UVs now repeat in meters. Tests passed
  (54 + 23) and both smoke tests; installed. A GLB export from the installed
  app embedded two real library materials. Seen in the
  installed build: textures on a wall and floor, a face override, the
  inspector section and picking a material. Typing tile size, offset and
  rotation was not tried.
  Missing: Edit in Modeler for a material, clicking a face to pick it, live
  refresh when a material file changes, mipmaps.
- Modeler after the split: the workspace compiled; five `car_body` tests fail
  (1 unit, 4 integration) and all five also fail
  in a copy of the pre-split sources, so the split did not cause them.
- Hover and selection outlines, multi-select, duplicate, copy/paste and groups
  are in the design and app (`src/desktop/selection.rs`). A grouped cut now
  only cuts its group, and a drawn cut joins the group it pushes into. Tests
  passed (53 + 22) with both smoke tests; installed; the orange outline was
  seen on a brush. **Not tried by hand:** hover, shift-click, the Command
  shortcuts and multi-object dragging. Groups cannot be renamed yet.
- A drawn cut is now a child of its brush (a subtract brush with one
  target): nested in the outline, moved, copied and deleted with it. Tests
  passed (53 + 23); not seen on screen. Only the one brush at the cut's center
  is cut, even where another overlaps. Older cuts without a target stay flat.
- Still open from the same request: brush shapes, sloped cuts, Terrain, Mesh
  Edit, and UV editing.
- The World tab holds the clear color (Feathers color picker) and an optional
  atmosphere: none by default, added from the Earth or Mars preset, removable.
  Mars computes its dust phase in code (Bevy does not ship the texture), so it
  is an approximation. Tests passed (52 + 19) with both smoke tests. Seen in
  the installed app: gray default background, color picker live preview, both
  skies with a directional light, removal, and the panel matching the design.
  The camera's shadow lift was removed because it crushed the gray to black;
  Shaded views are slightly less contrasty. As in Bevy's atmosphere example,
  a directional light placed under an atmosphere starts at 130000 lx and Lit
  shading uses EV100 13 (seen with Earth). Lights placed earlier keep their
  value. One background launch captured a blank window; a normal relaunch
  rendered correctly and the cause is unknown.
- Adding an atmosphere also adds an angled 130000 lx **Sun** (if the map has
  no directional light) and switches to Lit; removing it deletes that sun
  while it keeps its name and strength. **Add sun** restores a deleted one.
  Presets: Earth, Hazy Earth, Mars, Venus, Titan; the last three coefficients
  and Mars dust phase are approximations. Unit tested (52 + 20), smoke tests
  passed, installed. **Not yet seen in the native app:** the automatic sun,
  Add sun, and the Hazy Earth, Venus and Titan skies.
- Brushes extrude both ways. Pushing into a brush cuts it, otherwise it adds;
  `C` flips the draft and the Inspector edits it later. Mapper tests passed
  (51 + 18); in the installed app an upward add and a downward cut into its
  top face were drawn on screen. Wall-face boxes are stored unrotated (unit
  tested, not drawn on screen). Cuts on sloped faces are still rejected.
  Design tool strips use the floating panel color.
- Tool buttons show a tooltip after a 0.4 s hover (checked in the installed
  app on Draw brush, and in the design). The design no longer toasts
  successful actions. Mapper tests passed (51 + 17).
- Tool options are an icon strip under the tools; Transform has none, and the
  entity tool has an Entity button beside a Light type dropdown. `light` has a `light_type` (point, spot, directional, rect) in maps,
  BSN export, MCP and preview. `cargo test --locked` (51 + 17), both smoke
  tests and the installed app passed; spot and rect placement, entity placement
  and every dropdown were checked on screen. Not checked: how each light type
  illuminates geometry, and the model file picker. Box is the only brush shape;
  the others are disabled.
- The operation-discovery build passed all 66 Mapper unit tests. The stdio
  smoke applies the generated `put` and `delete` examples using fresh heads.
  The previous diagnostics checkpoint passed 19 tests across the shared crates.
- A temporary courtyard copy verified linked-model rays and sections, a
  reachable route, and a PNG view. Additional fixtures verified collider
  occupancy, solid containment, curved-collider export, and an audit that
  caught a missing asset without writing output. Modeler's focused ray,
  section, and walkability checks also passed.
- Reproduce with `cargo test --locked`, then the stdio and multiplayer
  scripts under `tests/` against the verified binary. See [README](README.md)
  for the offline Manifold build option and [AGENTS.md](AGENTS.md) for the
  macOS install command. Use a temporary copy of `examples/courtyard` for
  manual MCP tests that save or export.

- A two-storey MCP trial found that brush faces differing by f32 rounding
  (0.28 m steps beside 0.2 m walls) failed all evaluation with a degenerate
  triangle. Grid planes within 0.1 mm now merge. All 67 unit tests, both
  smoke scripts, and the trial passed on the release build, which is
  installed. A running `mapper --mcp` needs a restart to pick it up.

- `view_map` now outlines edges and darkens farther surfaces (in Modeler's
  `scene_raster`). Its 3 tests, Mapper's 67, and the installed stdio smoke
  passed, and house and courtyard renders were checked by eye.

- Subtract brushes accept optional `targets`. All 68 unit tests, both smoke
  scripts, and an MCP stairwell run (blocked untargeted, reachable targeted)
  passed. Older Mapper builds ignore targets and cut everything.

- Selected buttons are gray in both apps and designs: `TOGGLE_ON` and
  `TOGGLE_HOVER` in `modeler_ui` alias `RAISE` and `HOVER`, synced with
  Modeler's `design/sync_tokens.py` and copied to `design/tokens.json`.
  Mapper is installed; the Modeler app was checked but not reinstalled. The
  native windows were not inspected.

- Active tool options float in a menu under the tool strip, in the HTML design
  and `src/desktop.rs`; the panel below the Inspector is gone. The design's
  panes now float at every width. 68 unit tests and the installed stdio smoke
  passed; the Transform and Add entity menus were checked in the app window.

## Material library (December 8, 2026)

- Mapper also finds materials in the other projects Modeler has saved into, an
  open window redraws when one is saved, and `list_materials` returns
  descriptions, tags and a thumbnail sheet.
- Checked headless in temporary folders: authored and saved with Modeler's
  server, listed and pictured by Mapper, and a re-save changed `view_map`.
  The redraw in an open window was not checked on screen.
- Open: a `mat:` name found only through another project depends on this
  machine's Modeler setup, and material files are not sent to collaborators.

## City tools (December 8, 2026)

- Prefab instances, a road network (`shape_map` `road`, `road_conform`,
  `inspect_roads`) and generated buildings, in `src/city`. They lower into plain
  mesh patches, models and lights, so views, the window and export share them.
- Checked headless: unit tests in `src/city/tests.rs`, and a test city built
  through MCP, viewed, saved and exported.
- Not checked on screen in the editor window, and the exported scene was not
  loaded in a game. There is no editor UI for these yet.
- Added after: collision export for roads and buildings, signals, stop signs,
  roundabouts, turn lanes, slip-lane ramps and diamond interchanges
  (`road_junction`, `road_interchange`) and terrain routing (`road_route`).
  Checked by unit tests and headless renders.
- Open: a crossing found on a curve's straight-line points can shift the curve
  when it splits. Stubs shorter than their intersections draw badly (warned).
  Roundabouts are single-lane in the lane graph. Ramps assume a host without
  sidewalks. Only diamond interchanges are generated.
- Then: markings baked into road textures (`road:` materials, `city/paint.rs`),
  dirt roads, banking, stunt pieces and weathering. Checked by unit tests and
  headless renders; stunts were not driven in a game.
- Road surfaces then moved from baked textures to a shader
  (`crates/mapper_terrain/src/{surface.rs,road.wesl,road.rs}`): data-driven
  layers over up to four tiling materials, plus swept sections. Checked by unit
  tests, headless views and GPU renders of exports through the `snapshot`
  example. The shader then got cheaper: it reads noise from a small lattice
  texture and skips textures and detail a pixel does not need. Offscreen frame
  times varied too much between runs to quote a figure. One earlier run with
  Bevy's GPU diagnostics added lost the device; the cause is unknown. Not
  checked in the editor window.
- Sidewalks and medians have jointed kerb stones that chip, shift and lift
  with `weather`, and the outer sidewalk edge turns ragged. Asphalt edges
  without a sidewalk or shoulder, ramps and the outer side of intersection
  corners are still straight.
- Weathering now roughens paint edges, flakes paint (more under tyres) and
  dirties road edges; `shape_map` `weathering` sets it map-wide. GPU renders at
  0, 0.4 and 1.0 checked. There is no editor slider yet. All tests and the
  three smoke tests passed and the build was installed.
- Rough spots fixed: short stubs, multi-lane roundabouts, ramps on roads with
  sidewalks, a cloverleaf interchange, and ragged edges where there was no
  sidewalk or at intersection corners. Checked by tests and headless views, not
  in the editor window or a game. Still rough: paving wedges where ramps meet a
  cross road in a diamond, roundabout exits do not change lanes, and the
  cloverleaf has no weaving lanes between its loops.
- Roads now place street props, barriers on raised edges and piers, from the
  map's own models or reported placeholders, with an option to round back
  corners. No real models have been made or tried yet.
- Added lamp lights, ironwork, dropped curbs, highway exit signs and cushions,
  and street, rural and roadwork props. Lamp brightness and frame cost have not
  been judged in the window or a game, and exit signs have no destination text.
- Draped roads take an optional `max_grade`. The gravel verge now fades into
  the ground in the shader and headless views; without the plugin it is solid.
  This needed a small change in `../modeler/crates/scene_raster` (a fully clear
  shade result skips the pixel), uncommitted there.
- **Wanted later:** editor UI for drawing and editing roads by hand. Design it
  in the HTML first (`../modeler/design/mapper/index.html`), then build it.

## Open friction from that trial

- Subtract `targets` are set through MCP; the desktop Inspector has no control.
- `view_map` has no section cutaway or free camera for looking indoors.
- Route failures can list unrelated blockers ahead of the real one.

## Boundaries for follow-up work

- Mapper detects unsupported rotated brush cuts. The Object-mode milestone
  deferred Terrain, Texturing, Mesh Edit, and additional brush drawing shapes.
- Linked-model senses evaluate supported static geometry. Route checks use
  sampled authored collision. Ownerless mesh colliders lack a geometry
  source, and open meshes provide surface measurements without solid volume.
- [Rampup](integration/rampup/README.md) is an opt-in renderer acceptance
  target. Its documented integration covers scene geometry and lights.
  Runtime physics and game component binding need work in the consuming game
  when requested.

Re-check the current workspace, active map, and registered MCP tools before
resuming. Record the next verified outcome and any specific blockers here.
