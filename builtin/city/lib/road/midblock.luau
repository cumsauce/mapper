-- Mid-block crosswalks: zebra crossings part way along a road, between two
-- intersections, where people cross a long block.
--
--   local midblock = require("road/midblock")
--   midblock.settings(profile) -> {spacing, min_gap} | nil
--   midblock.stations(net, road) -> {s...}   where its crosswalks lie
--
-- A road gets them when `profile.midblock` is an object `{spacing, min_gap}`
-- (default unset: none; spacing 120 m and min_gap 30 m when left out). The
-- first station is `spacing / 2` along the road, the rest every `spacing`.
-- A station keeps `min_gap` clear of both ends of the road and of a slip
-- lane or ramp mouth, and is skipped on a bridge or in a tunnel. Roads with
-- no sidewalk, no traffic, a tram, a railway, or that are slip lanes or
-- ramps have none. The stripes are painted in road/surface, the walk
-- segment is in road/walks and the island in road/refuge, each from this
-- list.
local ax = require("road/axis")
local network = require("road/network")
local place = require("road/place")

local M = {}

-- Bridges and tunnels: this far over or under the ground.
local OFF_GROUND = 1
-- A crosswalk is this long along the road (road/surface CROSSWALK).
M.LENGTH = 3
-- Clear of a ramp mouth's cut as well.
local MARGIN = 3

function M.settings(profile)
	local m = profile.midblock
	if type(m) ~= "table" or profile.sidewalk <= 0 or profile.traffic == false or profile.rail or profile.tram then
		return nil
	end
	return {
		spacing = math.max(m.spacing or 120, 20),
		min_gap = math.max(m.min_gap or 30, 0),
	}
end

local function off_ground(road, s)
	local x = ax.sample(road.axis, s)
	local g = place.ground(x.p)
	return g ~= nil and math.abs(x.y - g) >= OFF_GROUND
end

-- Stations worked out once per road.
local cache = setmetatable({}, { __mode = "k" })

function M.stations(net, road)
	local out = {}
	local cfg = M.settings(road.profile)
	if cfg == nil or road.slip or road.branch then
		return out
	end
	local known = cache[road]
	if known and known.net == net then
		return known.list
	end
	local index
	for i, r in net.roads do
		if r == road then
			index = i
		end
	end
	local half = M.LENGTH / 2
	local from = road.setback[1] + cfg.min_gap
	local to = road.axis.length - road.setback[2] - cfg.min_gap
	local blocked = {}
	if index then
		for _, o in network.openings(net, index) do
			local sp = place.span(o.slip)
			local g = o.gap or sp
			table.insert(blocked, { math.min(sp[1], g[1]) - MARGIN, math.max(sp[2], g[2]) + MARGIN })
		end
	end
	local s = road.setback[1] + cfg.spacing / 2
	while s <= to do
		local a, b = s - half, s + half
		local ok = s >= from
		for _, r in blocked do
			if ok and b > r[1] and a < r[2] then
				ok = false
			end
		end
		if ok then
			for i = 0, 2 do
				if ok and off_ground(road, a + (b - a) * i / 2) then
					ok = false
				end
			end
		end
		if ok then
			table.insert(out, s)
		end
		s += cfg.spacing
	end
	cache[road] = { net = net, list = out }
	return out
end

return M
