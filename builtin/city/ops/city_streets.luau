-- The `city_streets` op: a whole town whose streets bend, ring a centre and
-- follow the land, in one call. Streets as `road_streets`, the terrain
-- levelled under them, and every block filled as `city_grid` fills its own.
--   {"op": "city_streets", "id": "old", "terrain": "land", "size": 600,
--    "elements": [{"kind": "radial", "at": [0, 0], "decay": 200}], "noise": {"amount": 20, "scale": 200}}
local streets = require("ops/streets")
local conform = require("ops/conform")
local town = require("ops/town")

return function(given)
	-- A town ends at its last street: dead ends are cut back to their last
	-- crossing so every street bounds a block.
	local args = table.clone(given)
	if args.stub == nil then
		args.stub = 100000
	end
	streets.roads(args)
	if args.max_block ~= 0 then
		streets.split(args)
	end
	if args.terrain and args.conform ~= false then
		conform({ terrain = args.terrain, margin = args.margin, bridge = args.bridge, tunnel = args.tunnel or 1000 })
	end
	local centre = args.centre
	if centre == nil then
		centre = args.center or { 0, 0 }
		for _, e in args.elements or {} do
			if e.kind == "radial" and e.at then
				centre = e.at
				break
			end
		end
	end
	town(args, centre)
end
