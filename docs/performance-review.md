# Performance review

A read-only review of the working tree on 2026-12-15, including its uncommitted
changes (`src/export/draws.rs`, `src/diagnostics/surfaces.rs`, `views.rs`,
`crates/mapper_app/src/mcp/senses.rs`, `crates/mapper_desktop/src/scene.rs`
and others). Line numbers refer to that tree. Nothing was built, run or
profiled. Three kinds of statement appear below and are marked as such:

- **Read**: the code at the cited lines does this.
- **Arithmetic**: a size worked out from struct layouts and constants in the
  code, not measured.
- **Inferred**: a consequence I expect but did not see in code (for example
  Bevy or Automerge internals).

Sizes of wins are judgments about scaling, not timings. The session's numbers
(16,000 placed models, 57 M triangles, 123 MB, 6.9 MB) are quoted from the
brief that prompted this review.

## 1. Summary

1. **Stop re-reading the whole document on every edit.** Applying one edit
   materializes the whole project from Automerge four times (every field parsed,
   every terrain tile zstd-decoded, every entity re-serialized for a
   fingerprint), clones the whole project three times and clones the whole
   document once, whatever the edit changed.
2. **Read each linked model once, and give linked models a level of detail and
   a cull distance.** Models are re-opened and re-parsed from disk once per
   placed instance on every query, view, audit and export; every LOD node in the
   file is drawn at once; no cull distance is read anywhere; failures are
   reported once per instance.
3. **Lower the map once and share the result.** Each sense lowers the map two or
   three times and deep-copies the project and every generated entity each time;
   the terrain mesh is rebuilt on every evaluation; every tool call clones the
   project before doing anything.
4. **Take the viewport off the whole-map path.** Any edit to a brush, mesh,
   terrain or plugin entity re-runs the whole draw pipeline on the render thread
   under the session lock, and a transform drag does so on every drag frame.
5. **Let a terrain edit invalidate only the generators that read terrain.** The
   hash of all terrains is part of every cache key, so one paint stroke re-runs
   every generator of the map; the cache is also dropped whole at 4,096 entries.
6. **Memoize the lowering inside a script.** Every `generated.*` and `map.*`
   sense re-evaluates the whole map on each call, and all of that counts against
   the 20 s script limit.
7. **Change the heights export and make export stable.** The terrain is written
   as one grid at the finest spacing found anywhere (that is the 123 MB), its
   file name changes with entity order so old files are left behind, and every
   export rewrites every file.
8. **Check `view_map`'s triangle budget before building the geometry.** The
   12 M cap is tested after every instance has been expanded into its own mesh.
9. **Cap and group tool output.** `inspect_map` serializes everything and returns
   an uncapped selection list; `list_plugins` returns whole manifests and rereads
   the library twice; `list_materials` re-renders thumbnails per call; the MCP
   library sends every structured result twice.
10. **Bound the history in the `.map` file.** Each edit's record keeps the old and
    the new value of every chunk it touched until someone saves with
    `compact: true`; `dirty()` clones the whole document on every inspect.

## 2. Findings

### Operation speed

#### O1. Every edit re-materializes and clones the whole document

**Now (read).** `Workspace::execute_remote` calls `collab.commands` then
`collab.apply` and refreshes the editor (`src/workspace.rs:700-703`).

- `commands` materializes the project at the base heads and validates it
  (`src/collab/transactions.rs:18`; `src/collab.rs:96-99,125-137`), clones the
  whole project into a new `Editor` and validates again (`transactions.rs:19`;
  `src/editor.rs:38-39`), and `Editor::apply` clones the project a third time
  and validates each put (`editor.rs:79,86`).
- It then reads and JSON-parses every field again (`transactions.rs:30`;
  `collab.rs:103-124`) and serializes the whole resulting project to JSON,
  flattening it and reformatting every float in every long list
  (`transactions.rs:31`; `src/collab/codec.rs:69-129`).
- `apply_record` materializes the project again (`transactions.rs:101`), reads
  all fields again (`:103`), clones them (`:121`), assembles and decodes the
  whole project again with validation (`:129-130`; `codec.rs:46-68`), then
  clones the entire Automerge document with its history (`:146`).
- Back in the workspace, `Editor::new(self.collab.project()?)` materializes and
  validates once more (`workspace.rs:474`; the same at `:518,566,617,703`).
- A materialization does one `get_all_at` and one JSON parse per field
  (`collab.rs:110-121`), base64- and zstd-decodes every terrain tile
  (`src/heightfield/store.rs:112-161,262-273`) and serializes every entity to
  fingerprint it (`codec.rs:63-66`).
- Edits carrying `patch` commands add `session.project_at(&heads)`
  (`crates/mapper_app/src/mcp/edits.rs:70-74`) and a clone of all entities
  (`crates/mapper_app/src/mcp/patch.rs:46`). `shape_map` first clones the
  project for the run (`src/shaping.rs:208`) and sends its commands through
  `serde_json::Value` twice (`edits.rs:161-174`; `patch.rs:51-52`).

**Why it scales badly.** Per edit the cost is
O(all fields + all tiles + all entity bytes) times four materializations and
two more field reads, independent of what changed. One sculpt stroke, one
`put`, and 112 puts in one script all pay it. The many small writes inside a
script are cheap (see N1); the cost is all at the end.

**Change.** Diff commands against the project already held for the current
heads: run `fields` on the touched entities only and intersect with their
paths. Skip `project_at_unchecked(heads)` when `heads` equals the document's
current heads. Replace the document clone with a transaction on `self.doc`
(rolled back on error). Intern decoded tiles by their stored text so repeated
materializations decode each tile once. Derive fingerprints from the field map
instead of re-serializing. Make `Editor::apply` mutate in place.

**Win:** large. **Work:** one to two weeks. **Confidence:** high that this
dominates per-edit cost on a map with many tiles; medium on how the cost splits
between the steps (needs one profile of a single-sample sculpt).

**Risk.** No saved-map or export change. Conflict detection must keep exactly
the `get_all_at` versus `get_all` comparison at `transactions.rs:110-119`.

#### O2. Every sense lowers the whole map several times and deep-copies the result

**Now (read).**

- `generate::lower` clones the whole `Project` whenever a generated kind is
  present and inserts every generated entity (`src/generate/lower.rs:60-64`).
- `generate` builds `Inputs` by serializing every terrain entity to JSON to
  hash it (`src/generate/cache.rs:141-157`), serializes each entity again into
  its key (`:244-253`), clones the read sets of each cached job (`:336-343`),
  re-serializes every entity a job read (`:190-222`), and copies every entity,
  placement and piece of every cached output into the result (`:345-361`).
- `geometry::evaluate_levels` validates the project, lowers it and rebuilds
  every terrain mesh from its tiles (`src/geometry.rs:171-176,261-306`;
  `src/heightfield/draw.rs:17-74`), with a map lookup per level per cell
  (`src/heightfield/mod.rs:440-462`).
- `Geometry::evaluate_at` lowers a second time (`src/diagnostics/surfaces.rs:136`).
  `export::draws` lowers and validates again (`src/export/draws.rs:114-116`),
  and `instancing::drawn` validates and evaluates the lowered map
  (`src/export/instancing.rs:68-73,83`). A textured view evaluates a third time
  (`src/diagnostics/views.rs:183`). Export lowers, then `lower_data` generates
  again (`src/export.rs:192,373`). The viewport lowers in `draws` and once more
  for models and lights (`crates/mapper_desktop/src/scene.rs:199,225`).
- Every MCP tool that uses `snapshot` deep-clones the project before starting
  (`crates/mapper_app/src/mcp.rs:103-108`), including `list_plugins` and
  `list_materials`, which only need the project folder
  (`edits.rs:187`; `senses.rs:151`).

**Why it scales badly.** Per call, O(authored entities + terrain bytes +
generated entities) of single-threaded hashing and copying, repeated two or
three times per sense. The generator cache saves the Luau runs, not this.

**Change.** Keep one lowered map per project content next to the generator
cache, shared as `Arc` (entities as `Arc<[Entity]>` or a persistent map), keyed
by a revision token computed once per change instead of per call. Return the
lowered map from `geometry::evaluate` so `evaluate_at` reuses it. Build the
terrain mesh once per terrain revision. Give MCP tools an `Arc<Project>`
snapshot.

**Win:** large. **Work:** one to two weeks. **Confidence:** high on the
duplication; medium on its share of a sense's time compared with O4.

**Risk:** In memory only. Determinism is unchanged as long as keys stay
content-based.

#### O3. A script's senses redo the whole map on every call

**Now (read).** In the script sandbox each of `generated.data`, `warnings`,
`meshes`, `coincident`, `entities` and `surfaces` lowers or evaluates the live
project on every call (`src/script.rs:601-659,662-705`). `map.space` evaluates
the whole map and builds a triangle index per call
(`src/script/senses.rs:356-389`; `surfaces.rs:404-424`); `map.measure`,
`map.section`, `map.route` and `map.spawns` each evaluate again
(`senses.rs:390-479`). `generated.export_error` prepares a whole export per
call (`script.rs:707-733`). Nothing is remembered between calls, even when the
script has not written anything.

The limit is a wall-clock interrupt checked between Luau instructions
(`script.rs:18,485-492`), so all time in these natives counts, and a native
call cannot be interrupted once started.

So, for the questions in the brief: yes, each call regenerates in the sense
that the whole map is lowered, copied, evaluated and re-read from disk, although
the Luau generator runs themselves come from the process-wide cache; no, results
are not kept between calls in one script; and a read-only script could reuse
the first lowering, because its project cannot change underneath it.

**Change.** Keep the lowered map and the evaluated scene in the script's
`State` with a dirty flag set by every writer (`map.put`, `delete`, `patch`,
`unset`, `set_world`, `map.shape` and nested ops and hooks). Add a scope to
`map.space` that leaves out linked models: a ground query needs terrain and
solid geometry only. Let `generated.export_error` reuse a prepared export
while the input is unchanged.

**Win:** large for the scripts in the brief. **Work:** days for the memo, a
few more for the scope. **Confidence:** high that the work repeats per call;
medium on how many calls those scripts made.

**Risk.** A writer that misses the invalidation gives stale reads. Every
writer is in `script.rs`, `senses.rs` and `src/shaping.rs`, so the flag can be
set inside `State` itself.

#### O4. Linked models are re-opened and re-parsed once per placed instance

**Now (read).** For every lowered `linked_prop`, the senses call
`load_linked_mesh` (`surfaces.rs:179-195`). `load` canonicalizes the root and
the asset (two filesystem calls; `src/diagnostics/linked.rs:74-77,470-486`),
opens and parses the glTF (`:78-79`), clones the GLB's whole binary chunk
(`:90-93`), collects all positions and indices (`:162-199`), transforms every
vertex and emits a non-indexed mesh, three vertices with normals and UVs per
triangle (`:223-226,275-276,294-320`). A skinned model is refused at the node
(`:136-138`) after the file was read, parsed and its chunk cloned. There is no
cache for meshes; only textures of painted views are cached (`:52-53,235-251`).
Export canonicalizes each instance again (`src/export.rs:211-216`), reads and
validates the file per instance for a cross-project export (`:229-230`) and
scans the output list per instance (`:245`). `audit_map` opens the file once
more for each authored `linked_prop` (`src/diagnostics/audit.rs:217-241,317-349`).

**Why it scales badly.** Per evaluation, O(instances × file size) of file
reads, parsing and allocation, single-threaded. With 16,000 instances of a few
models each file is read thousands of times. Memory is 108 bytes per triangle
per instance (arithmetic: 36 + 36 + 24 + 12).

**Change.** An asset cache keyed by canonical path, modification time and size
holding the model's mesh in its own frame and its errors. `load` becomes a
lookup plus the instance transform. Group instances by asset in export.

**Win:** large. **Work:** days for the cache and error memo; longer to move
consumers to shared meshes with transforms (V3). **Confidence:** high.

**Risk.** The cache must notice a replaced model (the Modeler link swaps glbs),
hence the time and size in the key. Determinism is unchanged.

#### O5. A terrain edit invalidates every cached generator run

**Now (read).** The key of every job includes a hash of all terrain entities
(`cache.rs:244-253`), so after any terrain edit every per-entity job and the
sharded roads job miss, whether or not the generator reads terrain. Entries live
in one global map that is cleared whole at `LIMIT` = 4,096 (`cache.rs:16-17,298-302`),
and each entity of a `per_entity` generator is one entry (`:254-263,302-309`).

**Why it scales badly.** The first lowering after a terrain edit re-runs every
generator of the map. A map with more than 4,096 entities of per-entity kinds
(kinds built one entity at a time, such as buildings, grounds and plantings)
gets few hits at all.

**Change.** Move the terrain hash out of the key into the recorded reads, set
only when the job called a terrain native; all of them go through one lazy
lookup (`src/generate/api.rs:20-31,425-463`), which is where the flag belongs.
Replace the clear-at-limit with size-bounded eviction per generator.

**Win:** large after terrain edits (the session made about 200 paint calls and
a conform), medium otherwise. **Work:** days. **Confidence:** high on the
mechanism, medium on the gain.

**Risk.** Determinism needs every terrain read to set the flag. Reads through
`ctx.entities` and `ctx.near` are already stamped.

#### O6. Generator reads scale with the square of the entity count

**Now (read).** `ctx.near` scans every entity, filters by kind and serializes
each one of that kind to JSON for its plan bounds on every call
(`api.rs:495-511`; `src/generate/bounds.rs:12-35`); it also clones the kind's
document per call through `links_of` (`bounds.rs:52-54`;
`src/generate/mod.rs:114-126`). Buildings call it once per entity
(`builtin/city/lib/building/near.luau:34-43`), so N buildings cost N²
serializations per regeneration. `Inputs::placed` already computes the same
bounds once per kind (`cache.rs:160-187`), but `ctx.near` does not use it.
`ctx.entities()` with no kind converts every entity and records a read of all
kinds, so each such job's cache check re-serializes the whole project
(`api.rs:471-493`; `cache.rs:193-200`); the garage helix check uses it
(`builtin/city/lib/building/garage_data.luau:209`), and so does a helper that
only wants an empty host array (`builtin/city/lib/road/util.luau:80-84`).
`ctx.entities(kind)` converts all entities of the kind on every call
(`api.rs:480-491`). `plugin.data(name)` clones a whole data file per call
(`api.rs:603-608`; `src/plugin/registry.rs:592-594`).

**Change.** Give `ctx.near` the `Placed` list and a uniform grid over it.
Cache the kind document per generator. Give the empty-array helper a native
that reads nothing, and the helix check a `ctx.ids(kind)`. Memoize `plugin.data`
per VM.

**Win:** medium at a few hundred buildings, large for bigger cities.
**Work:** days. **Confidence:** high on the path, medium on its present share.

**Risk.** None to determinism if the result stays a superset of the true hits,
as its documentation promises.

#### O7. City ops act on the whole map

**Now (read).** `city_grid` conforms the terrain under every road on the map
and fills every block the roads enclose: `conform` iterates `net.roads`
(`builtin/city/lib/ops/conform.luau:21,55`) and `town` takes `net.blocks()`
(`builtin/city/lib/ops/town.luau:73`) and calls `fill` per block (`:88-109`).
`town` converts every entity of the map to find earlier fill groups
(`town.luau:40-46`) and calls `generated.data("lanes")`, a whole generation
(`:86`). `fill`'s `height` scans every street for each point it is asked about
(`builtin/city/lib/ops/fill.luau:259-291`, loop at `:284-289`).
`presets.preset` clones and converts the merged road data on each call to
fetch one entry (`builtin/city/lib/road/presets.luau:236-243`). `terrain.level`
visits every sample inside the bounding box of all pieces
(`src/geom/terrain/shape.rs:135-167`).

**Why it scales badly.** Per `city_grid` call the work is
O(roads and blocks on the map), not O(the grid's own).

**Change.** Let `city_grid` pass its own road IDs to `conform` and its extent
to `town`; `fill` already accepts `near` and `within` (`fill.luau:215-218`).
Replace the `map.list()` in `town` with a group lookup. Put streets into the
same cell grid as lanes in `height`. Cache plugin data per VM.

**Win:** medium to large for `city_grid` on a map with other roads, small
otherwise. **Work:** days, in Luau with tests. **Confidence:** high that the
work is map-wide, medium on the time saved.

**Risk.** This is a behavior change: filling every block is what `city_grid`
documents today (`builtin/city/ops/city_grid.luau:1-6`). Determinism is not
affected.

#### O8. Small per-op costs in shaping

- **Read.** `terrain_paint` visits every base sample and scans every layer's
  whole weight list on each call (`src/shaping/run.rs:439-463`), so a small
  brush costs O(width × depth × layers). Derive the index window from the
  brush instead. Small win, hours of work, no risk. With 200 calls on a 401 ×
  401 grid and several layers this is tens of millions of visits.
- **Read.** `drop` clones the project and evaluates all geometry once, then
  evaluates once more per ID and scans all triangles per ID
  (`src/shaping/surface.rs:153-167,174,177-182`). `brush_to_mesh` and `scatter`
  clone the project per op (`run.rs:196,520`), `map.space` with `without`
  clones it (`senses.rs:374`), and so does `plugin.report` (`script.rs:443`).
  Evaluate with an ID list and build a plan grid for the drop test. Small.
- **Read.** `map.list` converts all matching entities on every call
  (`script.rs:509-524`); in a loop that is O(calls × entities). Small unless
  called per entity.

### Resource use

#### R1. The heights export resamples the whole terrain at its finest spacing

**Now (read).** Export writes one uniform grid per terrain.
`Field::resampled` samples the drawn surface "at the finest spacing drawn
anywhere" over the whole extent (`src/heightfield/draw.rs:171-216`), each
sample through `Field::height` (a map lookup per level,
`src/heightfield/mod.rs:170-180,215-221`) and each cell through `open`
(`draw.rs:204,210`), single-threaded. `encode_heights` then builds a second
full `Vec<f32>` and writes 3 bytes per sample (`src/export/heights.rs:28-31,54-60`).

**Arithmetic.** A 400-cell base grid with one 0.5 m tile, which is what
`terrain.level` refines roads to (`LEVEL_DETAIL`, `shape.rs:190`), is
(400 × 16 + 1)² = 40,973,201 samples, and at 3 bytes that is 122.9 MB: the
123 MB in the brief. The fine tiles covered the roads; the file is fine
everywhere.

**Change.** A tiled heights format for terrains with tiles: the base grid plus
the same tiles, each a small block. The reader (`crates/mapper_terrain/src/heights.rs:32-80`)
already draws per quadtree patch, so a patch can read a tile. Until then, cap
the resample level as the viewport does (`resampled_within`, `draw.rs:177-216`)
and report the loss in the audit, and spread the rows over cores.

**Win:** large (file size by one to two orders of magnitude on maps like this
one, and the same in export time and peak memory). **Work:** one to two weeks
for the format and loader; a day for the cap. **Confidence:** high on the cause.

**Risk.** Export format: a new version that games must learn to read. Keep the
current layout for terrains without tiles.

#### R2. Export rewrites everything and leaves old terrain files behind

**Now (read).** Every output is built in memory and then written
unconditionally (`src/export.rs:95-105,435-452`). The terrain file is named by
the terrain's index among all visible lowered entities
(`export.rs:355-364`), so entities that sort before it move the index and the
next export writes a new `terrain-N.heights`. Only a stale `.collision` is
removed (`:456-463`). `audit_map` runs the same whole preparation in memory
just to check exportability (`audit.rs:291-302`; `export.rs:109-115`).

**Change.** Name terrain files by the terrain's entity ID. After writing,
delete `{stem}.terrain-*.heights` files that the new `.map.json` does not name.
Write only outputs whose bytes differ from the file on disk. Keep prepared
outputs by content so an audit after an export does not rebuild.

**Win:** medium. **Work:** days. **Confidence:** high.

**Risk.** Deleting from the output folder must be limited to the stem's
pattern. The `.map.json` interface is unchanged.

#### R3. The `.map` file keeps every edit's old and new values

**Now (read).** Each applied edit stores one record holding the transaction
with every edited field's new value and a `before` list with every old value
(`src/collab.rs:34-40`; `transactions.rs:131-166`). Records stay until
`save_map` with `compact: true` (`crates/mapper_app/src/mcp.rs:137-139`;
`src/workspace.rs:291-302`; `src/collab/sync.rs:30-76`); a plain save writes
the document with all its history (`workspace.rs:313`; `collab.rs:82-84`).
Undo and redo parse every record each time (`transactions.rs:187-195`).
`dirty()` clones the whole document to compare heads, on every `inspect_map`
(`workspace.rs:124-126`; `senses.rs:36`). Opening a map materializes it three
times and then builds a whole document that is immediately replaced
(`workspace.rs:154-166,275-287`).

The good parts: fields are stored individually, long numeric lists are chunked
at 512 and each tile is its own field (`codec.rs:86-93,107`;
`store.rs:256-260`), so a sculpt writes only the chunks and tiles it touches.

**Why it grows.** A terrain edit's record carries each touched chunk's and
tile's text twice, once old once new, and stays in the file. That 0.8 MB became
6.9 MB over a few dozen edits is consistent with terrain edits; I did not
measure how much is records and how much is new tiles.

**Change.** Compact on save by default for a map that is not shared, keeping
the last N edits. Stop duplicating old values in records, or keep `before` in
memory only. Give `Workspace` a heads check that does not clone. Do not build
the throwaway document in `replace`.

**Win:** medium. **Work:** days. **Confidence:** high on mechanism, medium on
the split of the 6.9 MB (compact a copy of the file and compare).

**Risk.** Compaction drops old heads, so an agent holding heads from before the
save is refused; that is already how `compact` behaves (`docs/mcp.md:49-51`),
and the default should be chosen with that in mind. Old files stay readable.

#### R4. Tool results are larger and more costly than their content

**Now (read).**

- `inspect_map` serializes the whole project and then every entity again
  before testing the filter, also with `summary: true`
  (`crates/mapper_app/src/mcp/patch.rs:20-37`), holding the session lock
  throughout (`senses.rs:26-41`). Full entities are returned with no cap
  (`patch.rs:33-35`). `activity.selection` is every `Put` ID of the last edit,
  uncapped (`src/workspace.rs:831-839`; `senses.rs:38`).
- `list_plugins` returns each plugin's whole manifest, with kind schemas and
  examples (`edits.rs:216-222`), and rebuilds the installed set from disk twice
  per call (`edits.rs:189,226-230`).
- `list_materials` rescans and reparses the library on each call
  (`senses.rs:154`; `src/material.rs:110-147`) and re-renders up to 24
  thumbnails, with a fresh directory scan per material (`senses.rs:173-181`;
  `material.rs:168-195`).
- rmcp 1.8.0's `CallToolResult::structured` puts the value both in
  `structuredContent` and, as a JSON string, in `content[0].text`
  (`rmcp-1.8.0/src/model.rs:2918-2925`), and Mapper uses it for every result
  (for example `senses.rs:35,52,99`). Each structured answer is sent twice.
- `describe_op` regenerates its schemas on each call
  (`crates/mapper_app/src/mcp/describe.rs:85,166,270-271`).

**Change.** Build `inspect_map` in one pass, serializing matches only; add a
cap and a cursor for full entities; cap `activity.selection` with a count.
Return a summary from `list_plugins` with an option to ask for manifests, and
read installed plugins once. Cache the thumbnail sheet by the library stamp
(`material.rs:150-161`). Send `structured_content` only. Cache the schemas.

**Win:** medium. **Work:** days. **Confidence:** high on what is sent, medium on
which callers depend on the full lists.

**Risk.** Tool interface change; keep full output available on request.

#### R5. One "unavailable" entry per placed instance

**Now (read).** `Geometry::evaluate_at` pushes one entry per failing lowered
`linked_prop`, tagged with the owner's ID (`surfaces.rs:190-195`); `view_map`
returns them all (`senses.rs:335`) and `audit_map` makes an issue of each
(`audit.rs:247-269`). Nothing groups, deduplicates or caps them.

**Change.** Group by owner, asset, reason and detail with a count and a few
example IDs.

**Win:** medium (1,545 entries become a few). **Work:** hours to a day.
**Confidence:** high.

**Risk.** Clients that count entries; include a `count` field.

### Viewing and rendering

#### V1. The viewport rebuilds the whole map's draws on any baked-entity edit and on every drag frame

**Now (read).** `rebuild_scene` runs every frame and returns early when a key
of document, revision, shading, path and proposal is unchanged
(`crates/mapper_desktop/src/scene.rs:163-172`). Otherwise, if any baked entity
differs from last time (`:186-191`), it runs `export::draws` for the whole map
(`:199`; `src/export/draws.rs:113-164`) and lowers again (`scene.rs:225`). It
then hashes every position, normal, UV and index of every mesh to decide which
draws to keep (`scene.rs:17-43,257-276`), respawns all lights (`:251-253`) and,
for terrains, serializes the whole kind to JSON to key the heights cache
(`crates/mapper_desktop/src/terrain_draw.rs:22-25`). During a transform drag
the dragged entity is placed in a cloned project (`scene.rs:173-181`;
`brush.rs:360,370,390` clear the key), so all of this happens per drag frame,
on the render thread, while holding the session lock (`scene.rs:159`).

**Change.** Track baked inputs per entity by revision and re-evaluate only
those that changed; the reduced levels are already cached by content
(`src/export/levels.rs:213-276`), so what is needed is a key from the source
revision instead of a hash of the produced triangles. Update the dragged
draws' transforms in place instead of re-running draws. Run draws on a worker
and swap results in. Keep lights unless a light changed.

**Win:** large for editing on big maps. **Work:** one to two weeks.
**Confidence:** high on what runs, medium on the per-frame gain.

**Risk.** Editor behavior only.

#### V2. Linked models draw at full detail with every LOD at once, and no cull distance is read

**Now (read).** The headless loader takes the glTF's default scene whole,
every node (`linked.rs:106-135`). `detail: "auto"` applies to generated
geometry and terrain only (`surfaces.rs:268-333`); linked models are loaded
the same way for every detail level (`surfaces.rs:137-199`). In the viewport
each `linked_prop` spawns the file's scene 0 as its own scene graph with no
visibility range (`scene.rs:469-485`); ranges exist only for baked draws
(`scene.rs:289-297`) and for `extras.mapper_lod` on nodes Mapper exports
itself (`src/export/glb.rs:372-376`; `crates/mapper_terrain/src/lod.rs`). A
search of `src/` and `crates/` finds no reader of a cull distance for linked
assets. Export writes one scene entity per linked prop with the default scene
(`export.rs:203-255,303-316`).

Planting is the same: the kind declares no `far` level
(`builtin/nature/kinds/planting.json:159` has `solid` only), and a species
with an asset is placed as a `linked_prop` per plant
(`builtin/nature/lib/plants/species.luau:204-209`;
`builtin/nature/planting.luau:191-192`). Placeholder species are placed as
pieces, which export draws once and copies.

**Why it scales badly.** Triangles per instance are the sum over all LOD
nodes in the file, at every distance. If the 57 M and 20 M counts are mostly
LOD superposition, selecting one level per instance would divide them by
about three; I have not looked at the assets (section 3).

**Change.** Pick one LOD per instance in the senses under `auto` by distance or
pixel size, and skip instances beyond a cull distance. Carry both into the
viewport as a visibility range and into the BSN entity so a game can cull.
The convention can be an optional `cull_m` on `linked_prop` plus
`extras.mapper_lod` on the asset's nodes.

**Win:** large (triangles, memory, draw calls). **Work:** one to two weeks
with the convention and its documentation. **Confidence:** high that nothing
reduces these counts today; medium on how the assets encode their levels.

**Risk.** New optional fields; old maps keep full detail.

#### V3. `view_map` builds everything before checking the cap

**Now (read).** `Geometry::evaluate_at` expands every selected instance into
its own mesh (108 bytes a triangle; `linked.rs:294-320`), `leveled` clones each
mesh and rewrites its positions (`surfaces.rs:317-329`), and `view` copies
every triangle into a 40-byte record (`views.rs:170,262-270`). Only then does
it compare the total with 12 M and refuse (`views.rs:144,160-169`). Textured
views add a shaded record per triangle (`views.rs:208-214`). `map.space` does
the same and then indexes every triangle (`surfaces.rs:404-424`).

**Arithmetic.** The 57 M-triangle map allocates about 6 GB of mesh data before
the error, and a view at the cap holds about 1.3 GB of surfaces plus 0.5 GB of
triangles.

The `kinds`, `groups` and `entity_ids` filter is applied after the whole map
has been lowered and drawn (`surfaces.rs:274`, filter at `:303`), so it saves
the raster and the model loads of unselected owners (`:146-148`) but no
generation.

**Change.** With O4's cache the triangles per asset are known after one parse:
count instances × triangles per level and refuse, or step down levels, before
building anything. Stop cloning in `leveled`. Let the raster take instanced
triangles if `scene_raster` can (I did not read that crate).

**Win:** large for refused views, medium for accepted ones. **Work:** a day
for the early count once O4 exists. **Confidence:** high.

**Risk.** None.

#### V4. Terrain costs per rebuild

**Now (read).** The heights cache key is a JSON serialization of the terrain's
whole kind (`terrain_draw.rs:22-25`). A terrain edit changes the key, which
resamples the whole terrain at up to 4,096 samples a side (`:30`;
`draw.rs:177-216`), then `cdlod::start` uploads an `Rg32Float` texture of that
size and builds the pyramid (`crates/mapper_terrain/src/cdlod.rs:175-196,238,247`).
The cache is cleared whole past 8 entries (`terrain_draw.rs:46-48`). For a
painted terrain `baked_key` also serializes all layers (`scene.rs:34-41`).

**Arithmetic.** At 3,201² (a 401-sample base with 1 m as its finest level that
fits) the texture is 82 MB and the CPU copy 51 MB; at 4,096² they are 134 MB
and 84 MB.

**Change.** Key by terrain revision. Evict by bytes. Upload the texture in
tiles so an edit re-uploads what changed.

**Win:** medium (a stall on each terrain edit, GPU memory). **Work:** days;
longer for tiled upload. **Confidence:** medium to high.

**Risk.** Editor only.

#### V5. Per-frame scans and locks

**Now (read).** Five systems in one per-frame chain take the session mutex
(`crates/mapper_desktop/src/lib.rs:437-457`): `sync_world` and `rebuild_ui`
lock before their early-out (`world.rs:178-192`; `layout.rs:19-25`),
`rebuild_scene` (`scene.rs:159`), `draw_guides`, which locks and then visits
every authored entity each frame (`scene.rs:754,823-841`) and draws a cube per
`activity.selection` ID (`:798-810`), and `outlines`, which for each selected
or hovered ID scans every mesh entity and walks its parents
(`selection.rs:414,425-456`). `place_drag` casts a picking ray each frame the
pointer is over the viewport (`brush.rs:397-398`). An MCP call holds the same
mutex while it works (`mcp.rs:96-108`), so frames wait for it.

**Change.** Take the lock once a frame into a snapshot, or skip a frame when it
is taken. Index draws by owner. Rebuild the selection cube list when activity
changes.

**Win:** medium. **Work:** days. **Confidence:** medium.

#### V6. Edge lists are built for every draw in every shading mode

**Now (read).** Every draw that is not a far level gets three world-space edge
segments per triangle, 32 bytes each (`scene.rs:299-303,591-599`), terrains
included (`:400`). They are drawn only in wireframe shading (`:697-702`).

**Arithmetic.** A terrain of 160,000 cells keeps about 30 MB of edges.

**Change.** Build them when wireframe is first chosen and drop them on leaving.

**Win:** small to medium. **Work:** a day or two. **Confidence:** high.

## 3. Leads not confirmed

- **`view_map` with `kinds` drew none of those kinds.** At the last commit
  (`0b4c137`) `view_map` has no `kinds`, `groups` or `detail` parameters; they
  are in the uncommitted tree (`crates/mapper_app/src/mcp/params.rs`,
  `ViewMap`). Reading that code, a kinds filter selects the authored entities
  of those kinds (`senses.rs:246-269`), and their generated draws are keyed by
  the owner's ID (`src/export/draws.rs:136,154`), so they should be drawn. I
  could not see the build the picture came from. Settle it by running the
  working tree on that map with `kinds: ["ground"]` and `"detail": "full"`;
  if nothing appears, print the selected ID count and the per-ID triangle
  count after `evaluate_at`.
- **The 3.7 m trench under a 30 % grade.** `terrain.level` sets each sample to
  the nearest point of the road's 3D segment less 0.1 m (`shape.rs:150-158`),
  and refuses only pieces more than `clear` above or `tunnel` below the
  ground, 3 m and 6 m by default (`shape.rs:32-39,153`), so a cutting up to
  6 m is within the design. Crossing heights are the terrain averaged over
  ±0.45 of half the line spacing in 8 m steps, then eased to `max_grade`
  (`builtin/city/lib/ops/grid.luau:46-98`); on a slope far steeper than the
  grade limit, cut and fill are inherent. Whether the depth comes from the
  averaging window or from something else needs one run that logs, per
  crossing, the terrain height and the assigned road height. Performance-wise
  the refinement is bounded: 0.5 m tiles only where a piece's reach meets
  (`shape.rs:81-93`).
- **Whether the triangle counts are LOD superposition.** Open one of the
  linked assets and count nodes and triangles per LOD; if scene 0 holds three
  levels, V2 explains the 57 M.
- **What a Bevy frame costs with 16,000 linked props.** The glb is loaded
  once per path by the asset server (inferred), but each prop is its own scene
  graph. Whether Bevy batches them into few draw calls, and what the
  per-entity overhead is, needs a frame capture with the props shown and
  hidden.
- **Automerge's own costs.** Cloning the document (`transactions.rs:146`,
  `workspace.rs:125`), saving it and reading fields at old heads are in the
  Automerge crate, which I did not read. A profile of one edit and one save
  on the session map would show how much they are.
- **Which of O1, O2 and O4 dominates.** Each is O(map) per call; their
  relative weight needs one profile each of a single-sample sculpt, an
  `inspect_geometry` and a `view_map`.
- **`terrain.level`'s sweep.** It visits every sample in the bounding box of
  all pieces. On a map-wide road network that is the whole terrain's tiles.
  The gain from visiting only the pieces' own rectangles needs a timing of one
  `road_conform` on that map.
- **Where `city_grid`'s time goes** (conform, the per-block fills, or
  generation). A per-op timer around native calls would settle it.
- **Mesh patch vertices are not chunked.** A list of `[x, y, z]` lists fails
  the "all numbers" test (`codec.rs:86`), so a mesh edit rewrites the whole
  vertex list. It matters only for authored mesh patches; measuring the
  record size of one `mesh_move` would tell.

## 4. Not problems

- **Many small writes inside one script are batched.** `map.put`, `map.patch`
  and `map.shape` change an in-memory working copy (`shaping.rs:208`;
  `script.rs:525-556`) and land as one edit at the end (`shaping.rs:260-271`).
  The document cost is paid once (O1). Only the per-op work in O8 repeats.
- **How terrain edits are stored.** Each tile is its own field and heights and
  paint weights are chunked at 512, so a sculpt writes the chunks and tiles it
  touches. This is what `docs/mcp.md:45-49` says and the code does it.
- **Street lamp lights.** Generated lights cast no shadows and exist only in
  Lit shading (`scene.rs:509,894-905`); the studio lights cast none either.
- **Refinement spreading.** `terrain.under`, which `city_fill` calls once per
  block (`fill.luau:665`), adds no tiles (`shape.rs:389`); `terrain.level`
  refines only tiles a piece's reach meets (`shape.rs:81-93`). The fine tiles
  under roads are the intended 0.5 m.
- **Materials.** Library materials are baked once per file version
  (`material.rs:200-218`), Bevy textures are cached by content, and one
  material handle is shared by every draw of a material (`scene.rs:45-59`).
- **Models in the viewport.** Bevy's asset server loads a glb once per path
  (`scene.rs:484`; inferred for the deduplication).
- **Repeated reduction and overlap checks.** Reduced levels are kept by
  content signature for a few calls (`levels.rs:213-276`), the coincident-face
  result by a fingerprint of the scene (`src/diagnostics/coincident.rs:250-282`),
  and reduction, copy finding, collision and the overlap search all run on
  every core (`levels.rs:183-185`; `coincident.rs:336`;
  `src/export/collision.rs:49`; `src/parallel.rs:8-38`).
- **The 12 M cap exists.** It is only placed too late (V3).
- **`parallel::map` starts threads per call.** Scoped threads per call are
  cheap next to the work they share, and no call nests inside another.
- **Generator runs are cached.** A repeat lowering of an unchanged map does not
  re-run Luau; what it does repeat is the hashing and copying in O2.

## 5. Measured and done (2026-12-19)

Unlike the sections above, these are timings. The map is a generated town:
`city_grid` with 8 lines a side and `city_fill` (1,455 authored entities,
27,540 lowered, 6.6 M triangles), built by the ignored tests in
`src/export/budget_tests.rs` on 4 cores, release build:

```sh
MAPPER_BUDGET_LINES=8 cargo test --release -p mapper --lib export::budget_tests::edit_cost -- --ignored --nocapture
MAPPER_BUDGET_LINES=8 cargo test --release -p mapper --lib export::budget_tests::document_edit_cost -- --ignored --nocapture
MAPPER_BUDGET_LINES=8 cargo test --release -p mapper --lib export::budget_tests::lower_cost -- --ignored --nocapture
```

| What | Before | After | How |
| --- | --- | --- | --- |
| The draws again after one building moved (`export::draws`) | 5.1 s | 1.2 s | Each entity's part is built on its own core; the terrain mesh is kept by content (`geometry/terrain.rs`, part of O2); copies are framed on every core and nothing is cloned to find them; meshes are hashed by what they draw, once |
| The terrain mesh from scratch (3.3 M triangles) | 2.4 s | 0.6 s | `heightfield::Quick` folded its high bits away, so vertex keys that differ only there shared one slot |
| One building moved, in the document (`Workspace::edit`) | 3.3 s | 0.55 s | O1: reads are kept by heads (`collab/kept.rs`) and an edit leaves its result kept |
| The whole town as one edit | 2.2 s | 1.6 s | The same |
| Save / open | 4.0 s / 3.7 s | 0.8 s / 1.7 s | The same; `dirty()` no longer clones the document (summary item 10, in part) |
| First lowering of the town | 15.5 s | 4.7 s | The script time limit read the clock at every Luau call and loop turn, 11% of all CPU; `script::limit_time` reads it every 256th (12.4 s). Then the draped grounds, below |
| Peak memory over the run | 4.05 GB | 3.4 GB | Fewer copies of the meshes on the way to the draws |

Also found: `export::draws` gave different meshes from one call to the next
for an unchanged map, because the simplifier walked a hash map's order. It is
sorted now (`geom/simplify.rs`), and the draws of an unchanged map are the
same across calls and processes. The editor can lower once and pass the
result to `export::draws_of`.

The draped grounds were 11 of those 12.4 s. A block's base ground is about
45,000 triangles over the terrain's finest cells, and the `ground` generator
handled each in Luau: three heights looked up by a formatted string key, each
new one a loop over the outline's sides, and a `Draw:textured` call. Three
generic natives take the bulk: `terrain.mesh` gives the pieces as points and
indices, `geo.near_ring` finds the nearest side for every point in one call,
and `Draw:mesh` draws them in one. A block's ground went from 0.9 s to under
0.1 s. The ground is the same but for slivers under a millimetre, which are
no longer drawn (163 of 3.4 M triangles on a smaller town).
`export::budget_tests::lower_cost` times it. mlua's `luau-jit` feature was
tried on the old loop and made the run slower (5.5 s for 4.8 s).

Not sped up, with what was seen:

- **The first near and far levels take about 6 s** and are kept only in
  memory, as are generator results: a reopened map pays both again. A cache
  on disk by content would remove most of an open; it needs a place and a
  size limit decided.
- **A warm `draws` is 1.2 s**: 0.3 s lowering (hashing every input, O2),
  0.3 s evaluating, 0.65 s levels (hashing and joining 6.6 M triangles).
  `Draws` holding shared meshes with their hashes would take most of it.
- **V1 stands**: the scene is still rebuilt on the main thread, per drag
  frame. The editor's frame rate and GPU memory were not measured; this
  machine has no GPU.
- O4, O5, O6, O7, O8, R1-R3, R5 and V2-V6 are untouched.
