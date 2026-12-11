# Terrain: resolution, storage and beyond heightfields

Notes from reading, to decide how terrain should grow. Nothing here is built.

**Today.** A `terrain` entity is one height per sample on a grid. It draws as a
mesh, exports a `.heights` file for the game, and cannot hold caves, overhangs
or tunnels. A terrain's `holes` open whole cells where a tunnel comes
through, in the mesh and as flags in the `.heights` file.

## Resolution, detail and size

**The problem.** A terrain is one dense grid of `f32` heights at a single
spacing, stored in the map's document as numbers in chunks of 512
(`src/collab/codec.rs`). The city map's terrain is 4 m between samples, so
every 4 m square is two flat triangles: roads, banks and grounds that are
cut into it show the steps. Making the whole grid finer is not affordable in
this format. Measured on a blank map (`terrain_create` 240 x 240 m at 0.5 m,
231 361 samples, plus `terrain_noise`):

| | Size |
| --- | --- |
| Today's map file | 2.1 MB, about 9 bytes a sample |
| One 6 m `terrain_sculpt` stroke after it | +111 KB: every 512-number chunk it touches is rewritten |
| The same heights as `i16` at 1 cm, raw | 463 KB |
| `i16`, predicted from left, above and diagonal, then deflated | 56 KB, about 0.24 bytes a sample |

The same samples as compressed tiles are about 38 times smaller. Most of a
map's ground is smooth and needs no more than 2 to 4 m.

### What others do

- **Geometry clipmaps** (Losasso and Hoppe, SIGGRAPH 2004): the terrain is
  drawn as nested square grids around the viewer, each twice as coarse as
  the one inside it. The data is a compressed image pyramid, about 100 times
  smaller than the raw 40 GB heightmap they used. Grids finer than the
  stored data are filled in with fractal noise. Normals come from a normal
  map at twice the geometry's resolution, not from the vertices.
- **CDLOD** (Strugar 2010): a quadtree of grid tiles drawn from the source
  heightmap. Vertices morph between levels in the vertex shader, so there
  are no cracks or popping. The level of detail is spread more evenly than
  with clipmaps. Far Cry 5 (GDC 2018) and `bevy_terrain` use variants of
  this, with GPU culling.
- **Sparse regions** (Godot's Terrain3D, and Jackdaw's `jackdaw_terrain` for
  Bevy 0.20): the terrain is a sparse grid of fixed-size regions, allocated
  the first time an edit writes to one. Heights sit next to a control map of
  material and hole bits and an optional colour layer. Drawing is a clipmap
  around the camera, and heights can be snapped to a step. This is the
  closest model to an editor's needs, but every region has the same
  resolution.
- **Semi-regular multiresolution** (survey: Pajarola and Gobbetti, The
  Visual Computer 2007): quadtrees and right-triangle bintrees (RTIN) keep
  more samples where the ground is rough. They give the smallest meshes,
  but a re-triangulation is costly to keep up after edits (see the Vangers
  note below). Use them to simplify meshes for export and far levels, not
  as the stored form.

### What Bevy has (0.20, December 2026)

Bevy has no terrain of its own.

| Crate | Bevy | State | Gives |
| --- | --- | --- | --- |
| `bevy_terrain` (Kühnert) | 0.14 | git only, last push April 2025 | UDLOD (CDLOD-like) and a chunked clipmap for very large terrains |
| `jackdaw_terrain` / `jackdaw_editor_terrain` | 0.20 | active, Apache-2.0 | Sparse regions, a clipmap mesh, brushes, quantizing, paint channels, scatter, erosion |
| `bevy_symbios_ground` | 0.20 | active | A heightmap to a mesh with smooth normals, colliders and splat textures |
| `bevy_heightmap` | 0.19 | maintained | A PNG to a mesh |
| `bevy_mesh_terrain` | 0.15 | idle since 2025 | Chunked heightmap meshes |

None of them reads Mapper's document or its Luau `terrain` natives, so
adopting one means taking its ideas, or code where the licence allows
(Jackdaw is Apache-2.0), not its data model. Bevy 0.20 can draw a custom
terrain with an `ExtendedMaterial` vertex shader reading a height texture.
That is enough for CDLOD without forking the renderer.

### Proposal: sparse multi-resolution tiles

1. **Tiles.** A terrain keeps its transform, a finest spacing (for example
   0.25 m) and a base: a height, or a coarse grid like today's. Heights are
   stored in tiles of 64 x 64 samples on a quadtree. Each tile has its own
   level, a power-of-two multiple of the finest spacing (0.25, 0.5, 1, 2,
   4 m...). Where nothing was edited there is no tile, and the base shows
   through. A tile's edge samples are shared with its neighbours'.
2. **Refine on edit.** A brush, a road conform or a city sink writes at the
   resolution it needs. A brush of radius r asks for about r / 8; levelling
   under a road asks for the road's own detail. A coarser tile under the
   brush is first upsampled (bicubic) to that level. Ground nobody touched
   stays coarse, and an explicit `terrain_simplify` folds tiles back where
   the finer samples add less than 1 cm.
3. **Storage.** Each tile holds `i16` heights at 1 cm steps above the tile's
   own base height, so one tile can span ±327 m. They are predicted from the
   left, above and diagonal samples, compressed (zstd in the file), and kept
   as one bytes field per tile in the document. A sculpt stroke rewrites
   only the few tiles it touches: kilobytes, not 111 KB. Concurrent edits to
   the same tile resolve as last writer wins, the same rule as today's
   chunks.
4. **Plain data.** MCP and scripts keep seeing heights, not bytes:
   `terrain.ground`, `terrain.grid` (which returns the local level) and the
   sculpt ops read and write samples. A new `terrain_heights` op and native
   read and write a rectangle of samples at a chosen spacing, so a person,
   agent or script can still author terrain as numbers.
5. **Drawing.** Every tile meshes at its own level, with skirts where a fine
   tile meets a coarse one. Shading uses per-vertex normals from central
   differences, not face normals. Later, for kilometre-scale maps, the same
   tiles feed a GPU CDLOD: a height texture array and one grid mesh drawn
   per quadtree node, morphing in the vertex shader.
6. **Detail below the samples.** A per-material detail displacement (noise
   or a tiling height texture, a few centimetres to decimetres) is added at
   draw time near the camera, and exported as a material parameter, not as
   stored samples. Rock, gravel and soil get their texture without costing
   storage.
7. **Export.** `.heights` resamples the tiles to one spacing the game asks
   for, or writes the tiles with their levels. Colliders are a heightfield
   per tile.

**Built (phase 1, `src/heightfield.rs`).** The base grid stays as it was
(paint layers, routes and contours read it, and every edit writes it too);
sparse tiles of 32 cells at half, a quarter... of its spacing (down to
0.25 m) lie over it where edits asked for detail. Tile heights sit on a
2 mm lattice, planar-predicted, varint- and zstd-coded and kept as one
base64 string field per tile, so an edit stores only the tiles it touched.
Holes are kept per tile cell, so a tunnel mouth opens at the tile's
spacing. Where a fine tile meets coarser ground its border vertices are
pinned to the coarse surface (no cracks, no skirts), and `terrain.ground`
reads the surface exactly as drawn. Normals are per vertex.

Built (phase 2): a brush refines with Catmull-Rom (bicubic) samples through
the old ones, blended to the drawn surface at its rim. `terrain_simplify`
folds back tiles, deepest first, that add less than a tolerance (1 cm) to
the ground without them. `terrain_heights` writes a world grid of heights
and the `terrain.samples` native reads one. `mapper_terrain::TerrainLod`
draws an exported `.heights` file with CDLOD: a min/max quadtree picks
32-cell patches by distance, one shared grid mesh per patch size, and a
vertex shader lifts and morphs vertices from an `Rg32Float` height texture
(height, open flag), with matching depth and shadow passes. The morph
starts at `0.5 + 0.8 / detail` of a level's reach, past the farthest a
finer patch can lie, so levels meet without cracks. The editor viewport
draws terrains the same way: each terrain's heights are resampled to one grid
at its finest tiles (at most 4096 samples a side, coarser if that does not
fit) and drawn in the terrain's own frame, painted layers blended in the same
shader. The evaluated mesh stays as an undrawn pick target, so clicks and the
brush tool hit the exact surface; wireframe and procedural surfaces draw the
mesh as before. Not built: tile-aware textures (the exported `.heights` and
the viewport both resample every tile to one grid) and detail displacement.

What to build first: the tiles, refine on edit, the compressed storage and
the smooth normals. Together they make the city's banks and roads sharp at
0.5 m where they are, and keep fields and hills at 4 m. Detail displacement
can wait until maps outgrow one mesh per tile.

## Overhangs and caves

### Options

| Representation | Gives you | Costs |
| --- | --- | --- |
| Heightfield (today) | Cheap, easy to sculpt, collides well | One surface per column |
| Multi-layer heightfield: two solid intervals per sample | Tunnels, caves, bridges, slabs under hills, still grid-edited | A second layer makes meshing harder; vertical overhangs are still impossible |
| Volume (signed distance or occupancy) meshed in chunks (marching cubes, dual contouring) | Any shape, sculpting and carving are natural, maps onto brush cuts | Memory, re-meshing on every edit, collision meshes must be rebuilt |
| Volume drawn by ray or sphere marching | Edits show instantly, no mesh | The rest of the engine (collision, export, other tools) cannot use it |

### What the one directly relevant paper found

Malyshau, "Six Ways to Draw Vangers with WebGPU" (arXiv 2608.17390, 2026)
compares six renderers on a game's authored multi-layer terrain: two solid
intervals per sample, edited while running.

- From a top-down camera they all look alike. At eye level, point scattering
  loses coverage, slicing bands, and an over-simplified mesh can drop a wall.
- A fitted triangle mesh had the lowest frame time on every device tried. The
  ray marchers stayed blocky up close.
- What made the mesh costly was the second layer, not rough ground: single-layer
  worlds simplified 45 to 182 times, while worlds with many slabs fell to about
  5 times. A quarter of one world's vertices went to the single/double-layer
  boundary.
- Making that mesh editable kept 319 MiB of GPU geometry and 535 MiB of CPU
  triangulation. A method has to be judged on what it costs after an edit.

Its conclusion also holds for Mapper: a method that wins a timing table still
loses if the rest of the engine cannot reuse its representation.

(Marching cubes, dual contouring and sphere tracing are described here from
general knowledge; no paper on them was read for this note, because the
literature search service was rate limited.)

### Recommendation

1. Keep the heightfield as the base, and treat **raymarching as an editor
   preview only**. Games need meshes and colliders, which a marcher does not
   give.
2. First step, done: **holes** in the grid (a mask of open cells), so a
   tunnel passes through the ground in both the mesh and `.heights`. A second,
   lower surface would be the next piece of a multi-layer field.
3. Only if arbitrary overhangs are wanted: a chunked volume meshed with dual
   contouring, with carving expressed as the same brush cuts maps already use.
   Plan for chunk re-meshing on each edit and for collision rebuilds.
4. Whatever is chosen should stay plain data that MCP and scripts can write,
   like roads do.
