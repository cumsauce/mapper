-- The `road_junction` op (`ops/road_junction.luau` is this): set how an intersection is governed.
--   {"op": "road_junction", "at": [0, 0], "control": "signals"}
local net = require("ops/net")

return function(args)
	local id = args.node
	if id == nil then
		if args.at == nil then
			net.fail("give node or at")
		end
		local x, z = args.at[1], args.at[2]
		local nearest = nil
		for _, e in map.list("road_node") do
			local t = e.transform.translation
			local d = math.sqrt((t[1] - x) ^ 2 + (t[3] - z) ^ 2)
			if nearest == nil or d < nearest then
				id, nearest = e.id, d
			end
		end
		if id == nil then
			net.fail("there are no intersections")
		end
	end
	local node = map.get(id) or net.fail(`no entity \`{id}\``)
	if node.kind.type ~= "road_node" then
		net.fail(`\`{id}\` is not a road_node`)
	end
	node.kind.control = args.control
	if args.island_radius ~= nil then
		node.kind.island_radius = args.island_radius
	end
	if args.bulb_radius ~= nil then
		node.kind.bulb_radius = args.bulb_radius
	end
	if args.corner_radius ~= nil then
		node.kind.corner_radius = args.corner_radius
	end
	map.put(node)
end
