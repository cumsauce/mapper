-- Helpers for the road, junction and interchange tests: the road network as
-- the generators see it, the lanes they publish, and small measures.
local common = require("test/common")
local network = require("road/network")
local ax = require("road/axis")

local M = {}

-- A plain road op through points.
function M.road(id, points)
	return { op = "road", id = id, points = points }
end

-- The road network: roads (id, setback, length, max_grade, min_radius,
-- stations, slip, branch, axis), the degree of each node and warnings.
function M.network()
	local net = network.new(require("ops/mapctx")())
	local roads, nodes = {}, {}
	for _, road in net.roads do
		local radius = road.axis.min_radius
		table.insert(roads, {
			id = road.id,
			setback = road.setback,
			length = road.axis.length,
			max_grade = ax.max_grade(road.axis),
			min_radius = if radius < math.huge then radius else nil,
			stations = road.axis.stations,
			slip = road.slip,
			branch = road.branch,
			axis = road.axis,
		})
	end
	for _, id in net.order do
		table.insert(nodes, #net.nodes[id].legs)
	end
	return { roads = roads, nodes = nodes, warnings = net.warnings or {} }
end

-- The published lanes. `next`, `beside` and `leaves` index the list from 0,
-- as in the JSON; use `M.lane(lanes, n)` to follow one.
function M.lanes()
	return generated.data("lanes") or {}
end

function M.lane(lanes, n)
	return lanes[n + 1]
end

-- The highest y of a list of meshes.
function M.top(meshes)
	local top = 0
	for _, m in meshes do
		for _, p in m.positions do
			top = math.max(top, p[2])
		end
	end
	return top
end

function M.count(list, keep)
	local n = 0
	for _, x in list do
		if keep(x) then
			n += 1
		end
	end
	return n
end

-- Shared with the other test helpers.
M.shape = common.shape
M.show = common.show
M.sample = common.sample
M.point = common.point

return M
