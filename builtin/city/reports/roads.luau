-- The `roads` report (`plugin_report`): each road's length, width, tightest
-- curve and steepest grade, the intersections, the blocks the roads enclose,
-- the lane count and the generators' warnings.
local network = require("road/network")
local presets = require("road/presets")
local ax = require("road/axis")
local util = require("road/util")
local net = require("ops/net")

return function()
	local ctx = require("ops/mapctx")()
	local roadnet = network.new(ctx)
	local roads = {}
	for _, road in roadnet.roads do
		local radius = road.axis.min_radius
		roads[#roads + 1] = {
			id = road.id,
			from = road.from,
			to = road.to,
			length_m = road.axis.length,
			width_m = presets.width(road.profile),
			min_radius_m = if radius < math.huge then radius else nil,
			max_grade_percent = ax.max_grade(road.axis) * 100,
		}
	end
	local intersections = {}
	for _, id in roadnet.order do
		local node = roadnet.nodes[id]
		intersections[#intersections + 1] = {
			id = id,
			at = { node.p[1], node.y, node.p[2] },
			roads = #node.legs,
		}
	end
	local blocks = net.blocks()
	local lanes = generated.data("lanes")
	return {
		roads = util.array(roads),
		intersections = util.array(intersections),
		blocks = util.array(blocks),
		lane_count = if lanes then #lanes else 0,
		warnings = util.array(generated.warnings()),
	}
end
