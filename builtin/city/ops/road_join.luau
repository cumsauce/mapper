-- The `road_join` op: join the two roads at an intersection into one road,
-- removing the intersection. The first road (the one running into it) keeps
-- its ID and fields.
--   {"op": "road_join", "node": "main-node-1"}
local net = require("ops/net")
local edit = require("ops/edit")

return function(args)
	local node = args.node
	if node == nil then
		if args.at == nil then
			net.fail("give node or at")
		end
		node = edit.nearest_node(args.at)
	end
	edit.join(node, { force = args.force == true })
end
