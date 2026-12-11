-- The `road_footbridge` op: a pedestrian footbridge over a road, written as
-- plain additive brushes in a group (see lib/ops/footbridge for the layout).
--   {"op": "road_footbridge", "id": "fb", "over": "main", "width": 3}
local net = require("ops/net")
local footbridge = require("ops/footbridge")

return function(args)
	if args.id == nil or args.over == nil then
		net.fail("give id and over")
	end
	if map.has(args.id) or #map.find({ group = args.id }) > 0 then
		net.fail(`\`{args.id}\` is already in use`)
	end
	local parts = footbridge.build(args)
	for _, part in parts do
		map.put(part)
	end
end
