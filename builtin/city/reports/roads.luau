-- The `roads` report (`plugin_report`): each road's length, width, tightest
-- curve and steepest grade (and bus lanes, trams, rail, speed bumps), the
-- intersections (control, level crossings), the blocks the roads enclose,
-- the lane count, the counts of the roads' walk segments (and crosswalks),
-- street parking bays, stops and routes, and the generators' warnings.
local network = require("road/network")
local presets = require("road/presets")
local ax = require("road/axis")
local util = require("road/util")
local bumps = require("road/bumps")
local net = require("ops/net")

-- A road crossing another this far apart in height or more passes over it
-- without meeting (`net.CLEAR`); under `LOW` it is too low for a bridge, so
-- it is more likely an intersection whose roads were left at different heights.
local LOW = 5.5

-- Warnings for roads that cross without meeting at a height gap under `LOW`.
local function low_crossings()
	local found, paths = {}, net.paths()
	for i = 1, #paths do
		for j = i + 1, #paths do
			local a, b = paths[i], paths[j]
			local gap = nil
			for p = 1, #a.points - 1 do
				for q = 1, #b.points - 1 do
					local t, u = net.crossing(net.flat(a.points[p]), net.flat(a.points[p + 1]), net.flat(b.points[q]), net.flat(b.points[q + 1]))
					if t then
						local mine = a.points[p][2] + (a.points[p + 1][2] - a.points[p][2]) * t
						local theirs = b.points[q][2] + (b.points[q + 1][2] - b.points[q][2]) * u
						gap = math.abs(mine - theirs)
					end
				end
			end
			if gap and gap >= net.CLEAR and gap < LOW then
				found[#found + 1] = string.format(
					"`%s` and `%s` cross %.1f m apart in height, so they pass over each other without meeting; "
						.. "give both the same height where they cross for an intersection, or at least %.1f m apart for a bridge",
					a.id, b.id, gap, LOW
				)
			end
		end
	end
	return found
end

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
			-- Only what is set: what runs on it besides traffic.
			rail = road.profile.rail or nil,
			traffic = if road.profile.traffic == false then false else nil,
			bus_lane = if road.profile.bus_lane ~= false and road.profile.bus_lane ~= 0 then road.profile.bus_lane else nil,
			tram = road.profile.tram or nil,
			speed_bumps = if #bumps.places(road) > 0 then #bumps.places(road) else nil,
		}
	end
	local intersections = {}
	for _, id in roadnet.order do
		local node = roadnet.nodes[id]
		intersections[#intersections + 1] = {
			id = id,
			at = { node.p[1], node.y, node.p[2] },
			roads = #node.legs,
			control = node.control,
			level_crossing = node.level_crossing or nil,
		}
	end
	local blocks = net.blocks()
	local lanes = generated.data("lanes")
	-- The game data the road generator publishes (walks and parking also
	-- hold what lots and buildings add).
	local function count(name, keep)
		local n = 0
		for _, item in generated.data(name) or {} do
			if keep == nil or keep(item) then
				n += 1
			end
		end
		return n
	end
	local roads_by_id = {}
	for _, road in roadnet.roads do
		roads_by_id[road.id] = true
	end
	local function ours(item)
		return roads_by_id[item.owner] == true or roadnet.nodes[item.owner] ~= nil
	end
	return {
		roads = util.array(roads),
		intersections = util.array(intersections),
		blocks = util.array(blocks),
		lane_count = if lanes then #lanes else 0,
		walk_count = count("walks", ours),
		crossing_count = count("walks", function(w)
			return w.kind == "crossing" and ours(w)
		end),
		bay_count = count("parking", function(b)
			return b.kind == "street"
		end),
		stop_count = count("stops"),
		route_count = count("routes"),
		warnings = util.array((function()
			local all = {}
			for _, text in generated.warnings() do
				all[#all + 1] = text
			end
			for _, text in low_crossings() do
				all[#all + 1] = text
			end
			return all
		end)()),
	}
end
