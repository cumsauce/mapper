# Terrain beyond heightfields

Notes from reading, to decide how terrain should grow. Nothing here is built.

**Today.** A `terrain` entity is one height per sample on a grid. It draws as a
mesh, exports a `.heights` file for the game, and cannot hold caves, overhangs
or tunnels. Tunnels are cut as brushes, and the heights file has no hole where
one passes (an open limit in [STATUS](../STATUS.md)).

## Options

| Representation | Gives you | Costs |
| --- | --- | --- |
| Heightfield (today) | Cheap, easy to sculpt, collides well | One surface per column |
| Multi-layer heightfield: two solid intervals per sample | Tunnels, caves, bridges, slabs under hills, still grid-edited | A second layer makes meshing harder; vertical overhangs are still impossible |
| Volume (signed distance or occupancy) meshed in chunks (marching cubes, dual contouring) | Any shape, sculpting and carving are natural, maps onto brush cuts | Memory, re-meshing on every edit, collision meshes must be rebuilt |
| Volume drawn by ray or sphere marching | Edits show instantly, no mesh | The rest of the engine (collision, export, other tools) cannot use it |

## What the one directly relevant paper found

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

## Recommendation

1. Keep the heightfield as the base, and treat **raymarching as an editor
   preview only**. Games need meshes and colliders, which a marcher does not
   give.
2. First step: **holes** in the grid (a mask or a second, lower surface) so a
   tunnel or cave passes through the ground in both the mesh and `.heights`.
   It fixes a known gap and is the smallest piece of a multi-layer field.
3. Only if arbitrary overhangs are wanted: a chunked volume meshed with dual
   contouring, with carving expressed as the same brush cuts maps already use.
   Plan for chunk re-meshing on each edit and for collision rebuilds.
4. Whatever is chosen should stay plain data that MCP and scripts can write,
   like roads do.
