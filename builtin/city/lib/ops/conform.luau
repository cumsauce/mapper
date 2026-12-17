-- The `road_conform` op (`ops/road_conform.luau` is this): level a terrain under the roads, easing back over
-- `margin` meters. A road more than `bridge` meters (default 3) above the ground is a bridge and leaves it
-- alone; one more than `tunnel` meters (default 6) under it tunnels and opens the ground there. The levelling
-- is the generic `terrain.level` native; this says where the roads are.
local network = require("road/network")
local presets = require("road/presets")
local ax = require("road/axis")
local pit = require("road/pit")
local v = require("@std/vec")

local function at(p, y)
	return { p[1], y, p[2] }
end

-- Level the terrain `terrain` under the roads, easing back over `margin` meters.
return function(args)
	local net = network.new(require("ops/mapctx")())
	local pieces = {}
	local function piece(a, b, half)
		pieces[#pieces + 1] = { a = a, b = b, half = half }
	end
	for _, road in net.roads do
		local wide = presets.width(road.profile)
		local half = wide / 2 + road.profile.sidewalk + 0.5
		local stations = road.axis.stations
		for i = 1, #stations - 1 do
			piece(at(stations[i].p, stations[i].y), at(stations[i + 1].p, stations[i + 1].y), half)
		end
		-- A ramp's far end is not a node; its lane runs on beside the road.
		for e, id in { road.from, road.to } do
			local node = net.nodes[id]
			if node then
				local p = at(node.p, node.y)
				local reach = math.max(road.setback[e] + road.profile.sidewalk, node.ring)
				piece(p, p, math.max(half, reach))
			end
		end
		for _, slip in { road.slip or false, road.branch or false } do
			if slip then
				local host = net.roads[slip.host]
				local far = slip.s + slip.way * (slip.lane + slip.taper)
				local first, last = math.min(slip.s, far), math.max(slip.s, far)
				local out = slip.side * (presets.width(host.profile) + wide) / 2
				local points = {}
				for _, x in ax.span(host.axis, math.max(first, 0), math.min(last, host.axis.length)) do
					points[#points + 1] = at(v.add(x.p, v.scale(v.right(x.d), out)), x.y)
				end
				for i = 1, #points - 1 do
					piece(points[i], points[i + 1], half)
				end
			end
		end
	end
	-- Each road's stretches, for the ones that go under.
	local corridors = {}
	for _, road in net.roads do
		local half = presets.width(road.profile) / 2 + road.profile.sidewalk + 0.4
		local stations = road.axis.stations
		local run = {}
		for i = 1, #stations - 1 do
			run[#run + 1] = { a = at(stations[i].p, stations[i].y), b = at(stations[i + 1].p, stations[i + 1].y), half = half }
		end
		corridors[#corridors + 1] = run
	end
	-- Pits cut in the roads open the ground under them.
	local openings = pit.rings(net)
	terrain.level(args.terrain, {
		margin = args.margin or 6, clear = args.bridge or 3, tunnel = args.tunnel or 6,
		-- (An empty table reads as a map, not a list: left out when no road has a pit.)
		pieces = pieces, corridors = corridors, openings = if #openings > 0 then openings else nil,
	})
end
