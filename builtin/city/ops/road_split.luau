-- The `road_split` op: cut a road in two at a new intersection on its axis,
-- nearest a point. The first piece keeps the road's ID.
--   {"op": "road_split", "id": "main-1", "at": [10, 0]}
local net = require("ops/net")
local edit = require("ops/edit")

return function(args)
	local road = edit.road(args.id)
	if road.kind.merge then
		net.fail(`\`{road.id}\` is a ramp; ramps are not split`)
	end
	local points = net.path(road.id) or net.fail(`\`{road.id}\` is not a road between intersections`)
	local at = args.at
	if type(at) ~= "table" or #at < 2 then
		net.fail("`at` is a world [x, z] or [x, y, z]")
	end
	local p = edit.on_axis(road.id, { at[1], at[#at] })
	local snap = args.snap or 1
	for _, e in { points[1], points[#points] } do
		if math.sqrt((e[1] - p[1]) ^ 2 + (e[3] - p[3]) ^ 2) <= math.max(snap, 1) then
			net.fail(`that point is at an end of \`{road.id}\`; split it farther along`)
		end
	end
	local node = net.add_node(edit.base(road.id), p)
	if args.control ~= nil then
		local entity = map.get(node)
		entity.kind.control = args.control
		map.put(entity)
	end
	local _, t = geo.nearest(points, { p[1], p[3] })
	net.cut(road, points, t, node, snap)
end
