# Stunt pieces on roads

The `stunt` plugin draws kickers, loops, corkscrews and half pipes (the
[city guide](cities.md#stunt-pieces) lists their fields). A `stunt` entity
starts at its own origin heading +Z; the ops here put one where a road is, so
it meets the road's surface and runs along it.

## Placing pieces on roads

`stunt_place` writes one `stunt` entity:

```json
{"op": "stunt_place", "id": "jump", "road": "track-1", "at": "end", "piece": {"shape": "kicker", "length": 12, "height": 3}}
```

- `road` is a road entity id. The `road` op adds `-1` to the id it is given
  (`track` becomes `track-1`).
- `at` is `"end"` (default), `"start"` or meters from the road's start.
  - `end`: the piece starts at the road's last axis point and continues the
    road, +Z along the direction of travel.
  - `start`: it starts at the first axis point and heads away from the road
    (+Z points back along the road's reverse).
  - a distance: it starts there and heads the way the road goes.
- `gap` (default 0) starts the piece that many meters on from that point in
  its heading; past an end the road is carried straight on.
- Refused when `road` is not a road, `at` is off the road, or `id` is in use.

The entity's translation is the axis point at the surface height (the point
on the centre line, `y` including the lift that keeps a banked road's low edge
down). Its rotation is the road's own: yaw for the heading, pitch for the grade
at the point, roll for the bank. A road banks only on its curves (`profile.bank`
degrees, easing in and out), so a piece on a straight, or at an end, has no
roll; on a banked bend the roll matches the cross slope, with the inner edge
low. At `start` the pitch and roll are mirrored, because the piece faces the
other way over the same surface.

A piece put at a distance lies 6 mm above the road's surface, so its flat
faces and the road's do not z-fight (the audit flags faces within 2 mm). At
`end` and `start` it only continues the road, with no lift.

What the caller leaves out of `piece` comes from the road: `width` is the
drivable width (curb to curb; a half pipe's `flat` is that less its two walls, `radius` each, at least 1 m, so the whole piece is as wide as the road), `material` the road's
asphalt colour (`profile.asphalt`) so the surface carries on, and `trim` its
curb colour (`profile.curb`). Anything given wins.

## Chains

`stunt_chain` places several pieces end to end, `<id>-1` to `<id>-n`:

```json
{"op": "stunt_chain", "id": "run", "road": "track-1", "at": "end", "gap": 8, "pieces": [{"shape": "half_pipe", "length": 20, "radius": 4, "flat": 6}, {"shape": "corkscrew", "length": 40, "radius": 5, "turns": 1}, {"shape": "kicker", "length": 12, "height": 3}]}
```

Each piece starts where the one before ends, and by default every piece keeps
the first piece's rotation: a chain is a straight line in the road's frame at
the first point. With `"follow": true` (and `at` in meters) the chain follows
the road instead: piece *n* starts at the road's own point as far along as
the pieces before it, turned, graded and banked like the road there, so a
chain on a bend curves with it. Each piece is still straight, so a long one
on a tight bend leaves a wedge gap on the outside (about the road width times
the turn in radians) and fans out: use short pieces there, and `max_turn`
(degrees) to refuse any piece the road turns more than that along. A loop's sideways step carries on to the pieces after
it. It is refused past an end (`at` `start` or `end`: there is no road to
follow) and when the chain is longer than the road from `at`.

| Shape | Ends at (local) | Chains |
| --- | --- | --- |
| `half_pipe` | `(0, 0, length)`, level, +Z | yes |
| `corkscrew` | `(0, 0, length)`, upright after whole `turns` | whole turns; a fraction ends rolled, so last only |
| `loop` | `(shift, 0, 0)` (default: its half width, the wider of the pieces on either side's half width and a meter, to the left), +Z | yes: it comes out beside where it went in |
| `kicker` | the lip, `(0, height, length)`, rising | it launches: the next piece starts at road level, `gap` meters on, `gap` over 0 |

`start_gap` moves the first piece away from the road point like `gap` in
`stunt_place`. The refusals are the same as for `stunt_place`, plus a fractional
corkscrew or a kicker with `gap` 0 before another piece.
