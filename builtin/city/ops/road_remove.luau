-- The `road_remove` op: remove roads, then tidy up after them. Intersections
-- no road uses go, two matching roads left meeting at one join into one (the
-- first keeps its ID), and ramps hanging off a removed road go with it.
--   {"op": "road_remove", "ids": ["main-2"]}
--   {"op": "road_remove", "at": [40, 0]}
local net = require("ops/net")
local edit = require("ops/edit")

return function(args)
	local ids = args.ids
	if ids == nil or next(ids) == nil then
		if args.at == nil then
			net.fail("give ids or at")
		end
		ids = { edit.nearest_road(args.at) }
	end
	edit.tidy(edit.remove(ids))
end
