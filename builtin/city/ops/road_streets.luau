-- The `road_streets` op: streets laid out by a field (grid, radial, along
-- shores and lines, following the terrain's contours, bent by noise), graded
-- over the land as one network; see lib/ops/streets.luau.
--   {"op": "road_streets", "id": "old", "terrain": "land", "size": 600,
--    "elements": [{"kind": "radial", "at": [0, 0], "decay": 200}], "noise": {"amount": 20, "scale": 200}}
local streets = require("ops/streets")
local conform = require("ops/conform")

return function(args)
	streets.roads(args)
	if args.max_block and args.max_block > 0 then
		streets.split(args)
	end
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin, bridge = args.bridge, tunnel = args.tunnel or 1000 })
	end
end
