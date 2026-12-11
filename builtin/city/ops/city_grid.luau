-- The `city_grid` op: a whole town in one call. A graded street grid like
-- `road_grid`, the terrain levelled under it, and every block filled like
-- `city_fill`: towers in the middle, then midtown, then houses, industry, parks
-- and parking round the edge (or the `edge` mix given). With `waterfront`,
-- blocks beside water are waterfront. Filling again with the same `id`
-- replaces it.
--   {"op": "city_grid", "id": "town", "terrain": "land", "lines": [5, 5], "spacing": 90,
--    "main_x": [0], "main_z": [0], "junction": "signals", "roundabouts": [[0, 0]], "seed": 3}
local grid = require("ops/grid")
local conform = require("ops/conform")
local town = require("ops/town")

return function(args)
	local xs, zs = grid.roads(args)
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin, bridge = args.bridge, tunnel = args.tunnel })
	end
	town(args, { (xs[1] + xs[#xs]) / 2, (zs[1] + zs[#zs]) / 2 })
end
