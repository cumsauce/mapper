# Architecture

## How a map becomes pictures and files

```
authored entities (Project)          src/lib.rs
  -> generate::lower                 src/generate/lower.rs: runs the generators,
                                     src/instance.rs: places prefabs
       generators (Luau)             builtin/city: roads, buildings, ground, stunts
                                     -> plain entities, warnings, data (lanes, signals)
  -> geometry::evaluate              plain entities -> triangle meshes
  -> desktop view | diagnostics | export
```

The editor's viewport and `view_map` pictures draw what `export::draws` lists
(`src/export/draws.rs`), which is the export's own layout: generated meshes
cleaned, a near and a far level for each entity whose kind declares `far`,
and the copies of a repeated piece as one mesh drawn in many places. Reduced
levels are kept between calls by what they were made from, so an edit reduces
again only what it changed. Probes and audits read `geometry::evaluate`, the
geometry exactly as generated.

Mapper's core is agnostic about cities: it stores entities and builds
geometry primitives, and has no road, road node, building, ground or stunt
type. Those are plugin kinds (`EntityKind::Custom`) of the preinstalled
plugins (`builtin/`, embedded in the binary): `city` (roads, buildings,
grounds), `nature` (plantings, rivers), `stunt`, and `std`, the helpers they
share. Each kind's `kinds/<kind>.json` declares its schema, defaults, example
and solidity, `kinds/<kind>.luau` what a schema cannot say; Luau generators
build them and Luau ops (`ops/`) author them, through the same API a third-party plugin gets
([generators](generators.md)). The Rust they call for heavy loops is
generic (`src/geom/`: `geo`, `curve`, `terrain`, `grid`).

Authored entities are the only thing saved and synced. Generated entities have
IDs `owner#part`, are rebuilt on demand and are never saved.

| Where | What |
| --- | --- |
| `src/lib.rs`, `src/world.rs`, `src/editor.rs` | Entity types and validation (plugin kinds through `generate::check`); world settings; commands and the editor |
| `src/shaping.rs`, `src/shaping/` | `ShapeOp` (`op.rs`): operations that write entities, each core op's work in `run.rs`, shared helpers in `surface.rs`; plugin ops run as `Custom` |
| `src/script.rs` | Sandboxed Luau over the same operations |
| `src/api/` | What Luau and plugin authors get, declared once: renders `docs/reference/`, `types/*.d.luau` and the `describe_op` topics |
| `src/plugin.rs`, `src/plugin/` | Plugin format (generators with `kind_docs` and `validate`, ops, tools, `depends`, `schema` and `hooks.migrate`), `layout.rs` assembling a manifest from `kinds/`, `ops/` and `$ref`s, `assets.rs` reading `.glb` models for `assets.mesh`, `migrate.rs` bringing old maps up to a plugin's schema, installing, project settings, the JSON Schema subset (`schema.rs`); `registry.rs` is every plugin as one type, preinstalled (embedded) or installed, and the plugins in use, which every op, hook, report and generator lookup reads; `src/testing.rs` runs a plugin's `tests/`; `ui.rs` is the map-free UI schema (tools, `contributes`), meant to move to slopkit |
| `src/generate/` | The generator runtime: `lower` (`lower.rs`), the Luau API (`api.rs`), the `draw` mesh builder, the cache, and kind checks and defaults (`check.rs`) |
| `src/geometry.rs`, `src/geometry/` | Authored and lowered entities as triangles: each entity's part is built on its own core and gathered in order; `terrain.rs` keeps the last terrain meshes by content, so an edit elsewhere does not rebuild them |
| `src/collab.rs`, `src/collab/` | The map as an Automerge document, one field per leaf; `transactions` (edits, undo), `sync`, `codec`; `kept.rs` keeps the last read by its heads, and an edit leaves its result kept, so no edit reads the whole document twice |
| `src/instance.rs` | Prefab instances: placing copies of a group, pivots, `owner` |
| `src/procedural.rs` | Procedural surface materials (`surface:{json}`, formerly `road:`, a recipe over tiling materials) |
| `src/heightfield/` | A terrain's heights at more than one resolution: the base grid and sparse finer tiles. `mod.rs` reads heights (bilinear as drawn, bicubic for refining), `store.rs` keeps tiles compressed, `draw.rs` builds the mesh (no cracks where levels meet), plan pieces along its triangles and the export grid, `edit.rs` refines, edits, writes grids and folds tiles back |
| `src/geom/` | Generic natives every script and generator gets: `geo` (rings, paths, faces, straight skeletons, ring booleans and offsets), `curve` (alignments), `terrain` (level, carve, route), `grid` (flood), and for generators `stone` (chipped stone courses); `simplify` (welding, quadric edge collapse) for export |
| `builtin/` | The preinstalled plugins, each in the per-kind layout: `std` (shared Luau helpers and generic box-model art), `city` (roads, buildings, interiors, grounds), `nature` (plantings, rivers), `stunt`; each with its Luau tests (`tests/`, not shipped) |
| `crates/mapper_app/` | The `mapper` binary: arguments (`main.rs`), attaching to a running window (`attach.rs`), and the MCP server in `mcp.rs`, `mcp/`: tools by job (`senses.rs` reads, `edits.rs` changes, the rest in `mcp.rs`), their `params.rs`, `describe.rs` (`describe_op` text), `patch.rs` (snapshots and patches) |
| `src/diagnostics/` | Headless senses: views, audit, probes |
| `src/export.rs`, `src/export/` | BSN and the package (`export.rs`); `glb` (drawn geometry), `levels` (cells, near and far levels), `instancing` (prefab copies as one shared mesh), `collision`, `heights`; `budget_tests` measure `examples/hilly-city` and a generated town (ignored, run by hand; see [the performance review](performance-review.md#5-measured-and-done-2026-12-19)) |
| `crates/mapper_network/` | Collaboration over iroh: host, guest, invites and shared assets |
| `crates/mapper_desktop/` | The editor window. `lib.rs` holds the app setup, `View` and shared types; by job: `layout` (the window, built once: every part is a holder, `described::Slot`, for a place, and nothing is rebuilt whole), `chrome` (text, tooltips), `outline` (sidebar), `inspector`, `world` (World tab), `actions` (buttons, shortcuts), `dialogs` (native file dialogs that leave the window running: an action pushes an `Ask` and finishes once a path is chosen), `camera`, `scene` (3D scene from the map), `brush` (drawing and dragging), `selection`, `materials`, `cuts`, `runs`, `settings` (Settings state); `scene_ui`, `header_ui`, `footer_ui`, `tools_ui` (the viewport bar, the tool row and the options row under it), `people_ui` (collaborators and suggestions) give their panels' data; `plugin_ui.rs` draws plugin tools from view state only, `plugin_view.rs` turns scripts and `contributes` into elements, `described.rs` draws and redraws them, `ui_events.rs` handles their events, `plugins.rs` is the map's side (entity sections, bound fields, running tools); `ui/*.luau` are the built-in panels (Scene outline and the sidebar's icon tabs, one per plugin with world sections after Scene, Assets and World; World, Inspector, Assets, Settings dialog, header and footer), drawn through slopkit, and `editor_ui.rs` their data, binds and actions. Anything a panel shows changing (an edit, the selection, a fold, a tool) sets `View::redescribe`: every shown place is described again, its trees swapped in place when they line up with the drawn ones and its holder alone drawn again when they do not, a script call runs only when its inputs changed (`plugin_script::UiScript::place` keeps results by script, place and data), and slopkit touches only what differs; `bridge.rs` lets a running window take MCP requests |
| `crates/mapper_terrain/` | The Bevy plugin games use, and its shaders; `heights.rs` reads exported heights and picks CDLOD patches, `cdlod.rs` and `cdlod*.wesl` draw them (in the entity's frame, optionally splat-painted); the editor's `terrain_draw.rs` draws its terrains with them |
| `../modeler/crates/` | Shared UI, rasterizer and walkability |

## Rules that are easy to break

- **Two renderers.** `surface.rs` (headless) and `road.wesl` (GPU) must compute
  the same surface. Check both; a WESL error only shows in the log, so read the
  output of the `snapshot` example for `ERROR`. `from` is a reserved word.
- **Names are unique.** Exported lights and linked models need unique,
  non-empty names; generated ones use their ID.
- **Export merges** generated meshes by material and 96 m cell. Authored meshes
  stay separate. Games share one road material per look.
- **Stand-ins are reported when a plugin says so.** `ctx.out.stand_in(kind)`
  adds the kind to the `placeholder models in use` warning of `lower`. The city
  plugin uses it for what buildings draw (generic art, furniture, handrails);
  its road and lot props are its default models and are not reported.
- **Generation is deterministic.** Seed from IDs or a given seed, never time.
- **Old maps keep loading.** New fields take `#[serde(default)]`, or a
  `default` in a plugin kind's schema (filled in when an entity is read).
- **Warnings, not silence.** What cannot be built is reported by
  `generate::lower`.
- **Core stays agnostic.** Nothing in `src/` names a city kind. A plugin
  gets the same generic natives as everyone (`src/geom/`), reads plugin data
  files generically (`plugin::data_file`), serves its reports from the
  manifest (`reports`, run by `plugin_report`) and has export write the files
  its generators declare in `exports`.

## Adding things

**A Luau function** is declared beside the code that registers it, in that
module's `LUAU` list (name, Luau type, one line of doc), with any table
shape it takes in `SHAPES`. Tests walk each sandbox's globals and fail on
anything undeclared or stale; then `MAPPER_BLESS=1 cargo test reference`
regenerates `docs/reference/` and `types/`, and `scripts/check-luau.sh`
type-checks the shipped Luau against them. Shapes Rust already describes
(entities, ops, `plugin.json`, element props) come from their schemas.

**An entity kind:** prefer a generator kind in a plugin (`plugin.json`
`generators`, with `kind_docs` for its `describe_op` text, schema, example and
solidity; see [generators](generators.md)). A city kind also needs
[the city guide](cities.md) and a Luau test in `builtin/city/tests/`. A core kind
needs the variant and validation in `src/lib.rs`; `describe_op` text in
`src/mcp/describe.rs`; the match arms the compiler then asks for; a test.

**A shaping op:** prefer a plugin op: a script in the plugin's `ops/`
returning `function(args)`, declared in `plugin.json` `ops` with `about` and
a `params_schema` (that is its `describe_op` text and schema); a test; the
guide. A core op is a documented `ShapeOp` variant and its arm in
`src/shaping/op.rs` and `src/shaping/run.rs` (the schema comes from the doc comments). Scripts get either
through `map.shape`.

**Where road code lives:** drawing is Luau in `builtin/city/lib/road/` —
`network`, `axis` (over the generic `curve.*` natives), `junction`, `cross`
surfaces and verges, `kerb`, `marks`, `dress` tunnels/piers/props, `lanes`
lanes and signals. Authoring is Luau too: `builtin/city/ops/` and
`lib/ops/net.luau`. The ops and the `roads` report (`reports/roads.luau`) read
the network with the same `road/network` module, over the live map through
`lib/ops/mapctx.luau`; the loops they call are the generic natives in
`src/geom/`.

**A road prop:** the kind in the `props` `propertyNames` of the road schema
(`builtin/city/plugin.json`, for validation), its default spacing and
built-in model in `builtin/city/lib/props.luau`, and the guide's list.

**A style or layout:** write a [plugin](plugins.md) first. Add Rust
only for a primitive a script cannot express.

## Checking a change

```sh
cargo test --lib roads
cargo test --lib generate
```

```sh
cargo test
```

The workspace is split so an edit rebuilds little: the core library is the
root package (everything under `src/`), and it never depends on the crates
under `crates/`. They depend on it one way: `mapper_network` on the core,
`mapper_desktop` on both, and `mapper_app` (the binary) on all three. A UI
edit rebuilds `mapper_desktop` and relinks the binary. `cargo test -p
mapper_desktop` runs the editor's tests alone.

The full suite takes over ten minutes. Then run the three smoke tests in
`tests/` against a release build. The tests parse the operations shown in
`docs/` and run every example plugin, so a stale example fails.

Any manual `mapper --mcp` run for testing must set `MAPPER_WINDOWS_DIR` and
`FRIENDSLOP_DATA_DIR` to temporary folders, or it attaches to the user's open
window.
