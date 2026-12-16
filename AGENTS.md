# Mapper agent guide

Mapper is a standalone Bevy level editor with a stdio MCP interface. Maps use
meters, Y up, and ground at y = 0.

| Read | When |
| --- | --- |
| [Status](STATUS.md) | Picking up work: what is done and open |
| [MCP reference](docs/mcp.md) | Calling tools |
| [City guide](docs/cities.md) | Roads, buildings, districts, water |
| [Plugins](docs/plugins.md) | Installing, enabling and writing plugins |
| [Scripting](docs/scripting.md) | Writing Luau scripts |
| [Reference](docs/reference/luau.md) | Every Luau function and type, generated |
| [Architecture](docs/architecture.md) | Changing the code |
| [Terrain research](docs/terrain-research.md) | Deciding how terrain grows |

## Work on a map

- Start the service with `mapper --mcp`. When a Mapper window is open, it works
  in that window's map (`inspect_map` reports `window: true`); otherwise it is
  headless. `mapper --mcp --join INVITE` edits a map shared from another
  machine. Treat invite files as credentials.
- Call `inspect_map` first. Keep its `doc`, `heads`, and stable entity IDs.
  Use `describe_op` to look up edit commands, entity kinds and plugin ops.
- Submit related changes together with `edit_map`. Pass the inspected heads
  as `base_heads` and supply a UUID as `operation_id`. A `put` sends the
  full authored entity. For an update, copy the inspected entity and change
  the intended fields. Use `suggest: true` when the user wants review.
- A timeout leaves the outcome uncertain. Refresh the snapshot or retry the
  same request with its original operation ID and base heads. On a conflict,
  inspect again and reconcile the intended fields before submitting a new edit.
- Check measured results with the relevant sense. Use `view_map` for visual
  review and `audit_map` before exporting. Save and export through Mapper.
  Export KTX2 textures (the default) whenever the engine loads them.

## Work on the editor

- Read [the architecture notes](docs/architecture.md) before changing code.
- Mapper stays general: provide native primitives, and put specific styles,
  layouts and game rules in [scripts](docs/scripting.md). Make generators
  produce plain data that a person, agent or script could write.
- Art is placeholders only, built from basic Mapper geometry (boxes through
  `draw`), never `.glb` or Modeler art. Generators expose a slot (prefab or
  glTF) for each asset and a game replaces the placeholder. A new asset the
  city needs (a fence, an AC unit) is a new box model in std's art.
- Mapper's core is agnostic of roads, buildings, grounds, plants and stunts.
  They are plugin kinds of the preinstalled `city`, `nature` and `stunt`
  plugins (`builtin/`: `kinds/<kind>.json|.md|.luau`, `ops/<id>.json|.md|.luau`,
  Luau generators), sharing `std` helpers through `depends` and `@std/...`;
  the Rust they need is generic (`src/geom/`: geometry, curves, terrain, grids,
  stone courses). Do not add city
  types, names or checks anywhere else in core; extend the plugin, or give
  core a generic hook.
- Preinstalled and installed plugins are one `Plugin` type
  (`src/plugin/registry.rs`). Look ops, kinds, reports, hooks and data up
  through `registry::active()`, or `registry::within(folder, ..)` for one
  project's edit or report; never add a separate path for preinstalled ones.
- Test a plugin's behavior in Luau in its own `tests/` folder (shared
  helpers in `tests/lib/common.luau`); run them with `cargo test -p mapper
  --lib preinstalled_plugin_tests` (`MAPPER_TEST=file/name` filters). When a
  test cannot see something, add a generic read native, not a Rust test that
  names the plugin's kinds. Rust tests cover core and its natives.
- Keep it maintainable: update the guide, `describe_op` text and tests in the
  same change as the behavior. Declare a new Luau function in its module's
  `LUAU` list and regenerate the reference (`MAPPER_BLESS=1 cargo test
  reference`). A plugin op's `describe_op` text is its
  `ops/<id>.md` and `.json`, and a plugin kind's its `kinds/<kind>.md` and
  `.json`. One module has one job; when a file passes about
  800 lines, split it by job before adding to it (the editor window is split
  by job in `crates/mapper_desktop/`; keep its `lib.rs` to setup and shared
  types). Core never depends on `crates/`.
- The HTML designs are the source of truth for the editor's UI:
  `../modeler/design/mapper/index.html`, with shared components and tokens in
  `../modeler/design/index.html`. For a UI change, update the design first,
  then make `crates/mapper_desktop/` match it. Where the two differ, the design wins.
  Preview them with the `design` configuration in `.claude/launch.json`.
- Keep this file a short briefing: `tests/agents_md.rs` caps it at 6 KB;
  move reference prose into `docs/`.
- A change with no Rust in it (plugin Luau, plugin tests, docs) is checked
  by the plugin suite, `scripts/check-luau.sh` and `cargo test --test docs
  --test agents_md --test format`; skip the workspace tests and clippy.
- Run `cargo fmt --all` before committing; `tests/format.rs` fails on
  unformatted code. Keep `cargo clippy --workspace --all-targets` clean.
- When several agents work at once, give them shared helpers to extend, and
  look for duplicated helpers and leftovers when merging their work.
- Keep agent setup client-neutral. Put shared instructions in this file and
  the linked docs. See [README](README.md) for build and regression commands.
- After verifying a build on macOS, run
  `scripts/install-macos.sh <verified-binary>` and check the installed app.
  Update [STATUS.md](STATUS.md) with the evidence and any open work.
