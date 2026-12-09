# Walkthrough: the hilly city vignette

A review of the vignette built in the open Mapper window (an 800 m hilly
terrain, a 5x5 street grid, 16 filled blocks, two elevated highways and a
diamond interchange). Checks were `view_map` (flat-colour and textured) from
street and air level, `plugin_report` `roads`, and numbers computed from
`inspect_map` (building bases and terrain against the ground surfaces, highway
decks against the ground). Headless renders have no point lights, so nothing
here judges lighting.

## Mistakes in the map, and how each was fixed

The map was rebuilt in the right order (terrain, roads, `road_conform`,
fills, terrain under the blocks, highways, interchange). All numbers below are
from the rebuilt map.

1. **Built it flat first.** Terrain now comes first: a 800 m field with noise,
   four hills inside and a ring of eight hills 40 to 60 m high outside, so the
   city sits in a bowl. Street heights are authored at every junction and
   relaxed so neighbours differ by under 4.8 m.
2. **Draped roads gave no network.** Not used: with `drape: true`, crossing
   roads at different heights became overpasses and produced 0 blocks without a
   warning. Roads carry explicit junction heights, and the report shows 45
   intersections and 16 blocks.
3. **Buildings on unlevelled ground.** Fixed in two steps. The terrain under
   every ground is now at least 0.35 m below its surface, sampled every metre
   (rotated park paths included; the first version treated them as
   axis-aligned and left terrain 4.9 m through the surface). Each building then
   rests on the lowest ground under its footprint: 0 float, and on a slope the
   uphill side is buried by up to 3.1 m rather than the downhill side
   hanging.
4. **Interchange on a stub.** The avenue now runs 40 m past the highway and the
   highways sit at z = +/-240, so the ramps (`reach` 190, `spread` 24) fit. No
   interchange warnings.
5. **Grades above what was asked.** Street grades top out at 8.8%, highways at
   4.0%, ramps at 8.4%. Highway decks are 5.5 to 7 m or more over the street
   ends they cross.
6. **Placeholder props.** All replaced by brush prefabs (lamp, tree, bench,
   bin, hydrant, speed sign, bollard, signal, pedestrian signal, yield sign,
   barrier, pier column and cap, exit sign, crash cushion, parked car), kept off
   to the side at x = 340. `plugin_report` lists no placeholders. They are
   rough boxes; swap in real models when there are some.
7. **Not saved.** Saved to `examples/hilly-city/hilly-city.map` (31 MB, not
   committed). `audit_map` now reports BSN export `ready` with no issues.

## Mistakes in the walkthrough

- Two views (downtown, roundabout from the air) put the camera inside a
  building, so they showed nothing.
- A check for buildings over the sidewalk was wrong. Buildings sit 7.9 m from
  a street's axis, which is the street's 5.4 m half width plus its 2.5 m
  sidewalk, so they are flush, not over. It counted as 90 hits until the
  profile was read.
- The first tool call of the district step was interrupted, but it had already
  run to completion. Check state before repeating a call.

## What the black patches and ripples were

- The black blocks are most likely the parking district's dark asphalt, not a
  defect: they are gone from the textured views, which show it as a lot. The
  first unlit renders were not compared tile by tile.
- The terrain ripple beside the roads was the old terrain showing between road
  grading and the levelled blocks. It is gone with the terrain levelling.
- Where a road end meets a hillside the grading cuts a faceted skirt, and some
  road ends show a retaining face. That is `road_conform`, and it is still
  visible from the air at the far ends of the grid.

## Lessons, now in the plugin

The fixes above were done with scripts at the time. The plugin now does them,
so none are needed:

- `city_fill` sinks the terrain under every ground it writes (rotated quads
  included) and seats each building on the lowest ground under it.
- `road_grid` and `city_grid` set graded crossing heights from the terrain, so
  there is no draping and no hand-written height table.
- `plugin_report` `roads` warns about roads crossing 3 to 5.5 m apart, the
  silent no-network case.
- `road_interchange` fits `reach` and `spread` to the roads, and says how much
  cross road it needs.
- The built-in prop models are the defaults, with no placeholder warnings.

`city_grid` with `lines: [5, 5]`, `spacing: 90`, `main_x: [0]`, `main_z: [0]`,
`junction: "signals"` and `roundabouts: [[0, 0]]` builds this town in one call.
