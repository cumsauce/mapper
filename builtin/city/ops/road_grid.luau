-- The `road_grid` op: a grid of streets whose heights follow the terrain, one
-- network with level intersections; see lib/ops/grid.luau.
--   {"op": "road_grid", "id": "town", "center": [0, 0], "lines": [5, 5], "spacing": 90,
--    "terrain": "land", "main_x": [0], "main_z": [0], "junction": "signals"}
local grid = require("ops/grid")
local conform = require("ops/conform")

return function(args)
	grid.roads(args)
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin, bridge = args.bridge, tunnel = args.tunnel })
	end
end
