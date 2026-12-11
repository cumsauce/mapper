# Racing

The `stunt` plugin holds racing as well as stunts. It adds three kinds, one op
and `race` game data; a track is an ordinary road with the `race` preset, and
the stunt pieces (see [Stunt pieces](cities.md#stunt-pieces)) stand beside it.
Everything is placeholder art made of thin boxes; a game replaces it and reads
the data.

## A course in one op

```json
{"op": "road", "id": "track", "preset": "race", "points": [[0, 0, 0], [600, 0, 0]]}
{"op": "race_course", "id": "gp", "road": "track-1", "checkpoints": 6, "laps": 3, "grid": 8}
```

`race_course` takes `road` (one road ID, or several in order of travel; the
`road` op's `track` is the entity `track-1`, and either spelling works),
`checkpoints` (default 6), `laps` (default 3), `grid` (cars, default 8, 0 for
none), `start_line` (default true) and `width` of each gate (default 12). It
writes entities in the group `id`: `gp-grid` just after the road's start,
`gp-cp-0` (the start line, `start = true`, just ahead of the grid's front row;
a lap does not end there), `gp-cp-1` to `gp-cp-n` evenly spaced by length with
the last, `lap = true`, at the end of the road, and `gp-course`, whose gates
begin with the start line. They follow the road's banking. A gate that would stand on a stunt piece already
placed on the road (including a kicker's 12 m of air time) moves on past it;
run `race_course` after placing the pieces. It refuses an `id` already in use,
a road that is not between two intersections, and a road too short for the grid.
Edit or move any of them afterwards like any entity; the course names its
checkpoints, so a hand-placed gate joins it by being listed in `checkpoints`.

## Kinds

- `start_grid`: `slots` (8), `columns` (2), `spacing` (8 m between rows),
  `stagger` (2 m, every second column set back), `gap` (4 m between columns),
  `tilt`. The origin is the middle of the front row, +Z the way cars face, rows
  behind. Each slot is outlined in white boxes 12 mm thick, 8 mm off the road.
- `checkpoint`: `index` (required, 0 up; 0 is the start line), `width` (12 m),
  `lap`, `start`, `tilt`. Two
  posts and a banner over the road. With `lap` the banner is black and white and
  a chequered strip of 0.5 m boxes lies across the road: the finish (and the
  lap line of a circuit). With `start` the strip is the same but the banner is
  green and a lap does not end there: the start line of a point-to-point race.
- `race_course`: `laps`, `checkpoints` (IDs in the order cars cross them),
  `roads`. Draws nothing.

## Published data

All three publish into one list, `race` (`generated.data("race")`), whose entries
are told apart by `kind`. Positions are world meters, headings degrees from +Z
toward +X.

- `{kind: "grid", id, slots: [{index, at: [x, y, z], heading}]}`: slot 1 is the
  pole, then along the front row, then the next rows. `at` is the middle of the
  slot on the road.
- `{kind: "checkpoint", id, index, at, heading, width, lap, start}`: `at` is on the
  road's axis, `heading` the direction of travel. The gate is the line through
  `at` square to `heading`, `width` long.
- `{kind: "course", id, laps, checkpoints: [ids], length}`: `length` is the
  roads' total in meters (the distance through the checkpoints when `roads` is
  empty).

A game spawns cars at the grid slots, sorts checkpoints by `index` (the `start`
line is 0), counts a lap each time a car crosses the `lap` gate after the rest,
and ends the race after `laps`.

## Warnings

A course warns (in `generated.warnings()` and the roads report) when its
checkpoint indexes do not strictly increase along `checkpoints`, when an entry
is not a checkpoint, or when a checkpoint stands more than half its width off
the roads it lists.
