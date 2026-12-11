-- Lay-bys: a paved bay beside the carriageway on the right (traffic keeps
-- right) every `profile.laybys.spacing` meters, tapered at both ends, with a
-- solid white edge line and a flat edge with no kerb.
--
--   local layby = require("road/layby")
--   layby.settings(profile) -> {spacing, length, depth} | nil
--   layby.places(net, index) -> {{s, from, to, taper, depth}}
--       where the road's bays are: middle, ends and taper length along it
--   layby.draw(net, index, road, d)      draw them into `d`
--
-- A road gets bays when `profile.laybys` is set and it has no sidewalk (the
-- bay takes the strip the verge or shoulder would). The first bay's middle
-- is `spacing / 2` along the road, the rest every `spacing`. A bay keeps
-- 40 m clear of an intersection, and of a stretch of bridge, tunnel, slip
-- lane or ramp mouth. The bay's top lies 6 mm over the road plane, clear of
-- the verge face (which starts level with the road).
local ax = require("road/axis")
local network = require("road/network")
local place = require("road/place")
local pgeo = require("road/profile_geo")

local M = {}

M.CLEAR = 40
-- How far above the road plane the bay's top is, and its paint over that.
M.RISE = 0.006
M.LINE_RISE = 0.012
M.LINE = 0.15
-- A tapered end is this long, or a quarter of a short bay.
M.TAPER = 6
-- Bridges and tunnels: this far over or under the ground.
local OFF_GROUND = 1

function M.settings(profile)
	local l = profile.laybys
	if type(l) ~= "table" or profile.sidewalk > 0 or profile.traffic == false or profile.rail then
		return nil
	end
	local spacing = math.max(l.spacing or 400, 20)
	local length = math.clamp(l.length or 30, 8, math.max(spacing - 10, 8))
	local depth = math.clamp(l.depth or 3, 1, 8)
	return { spacing = spacing, length = length, depth = depth }
end

-- Whether the road at `s` lies on a bridge or in a tunnel.
local function off_ground(road, s)
	local x = ax.sample(road.axis, s)
	local g = place.ground(x.p)
	return g ~= nil and math.abs(x.y - g) >= OFF_GROUND
end

function M.places(net, index)
	local road = net.roads[index]
	local out = {}
	local cfg = M.settings(road.profile)
	if cfg == nil or road.slip or road.branch then
		return out
	end
	local ends = network.ends(net, road)
	local from = road.setback[1] + (if ends[1] == "open" then 1 else M.CLEAR)
	local to = road.axis.length - road.setback[2] - (if ends[2] == "open" then 1 else M.CLEAR)
	local blocked = {}
	for _, o in network.openings(net, index) do
		local sp = place.span(o.slip)
		local g = o.gap or sp
		table.insert(blocked, { math.min(sp[1], g[1]) - 3, math.max(sp[2], g[2]) + 3 })
	end
	local taper = math.min(M.TAPER, cfg.length / 4)
	local start = road.setback[1] + cfg.spacing / 2
	local s = start
	while s + cfg.length / 2 <= to do
		local a, b = s - cfg.length / 2, s + cfg.length / 2
		local ok = a >= from
		for _, r in blocked do
			if ok and b > r[1] and a < r[2] then
				ok = false
			end
		end
		if ok then
			-- Sampled every few meters: a bridge or tunnel anywhere under it.
			local steps = math.ceil(cfg.length / 4)
			for i = 0, steps do
				if ok and off_ground(road, a + (b - a) * i / steps) then
					ok = false
				end
			end
		end
		if ok then
			table.insert(out, { s = s, from = a, to = b, taper = taper, depth = cfg.depth })
		end
		s += cfg.spacing
	end
	return out
end

-- The distances along a bay where its edge changes.
local function stops(bay)
	local len = bay.to - bay.from
	local list = { 0, bay.taper / 2, bay.taper }
	local mid = len - 2 * bay.taper
	local n = math.max(math.ceil(mid / 4), 1)
	for i = 1, n - 1 do
		table.insert(list, bay.taper + mid * i / n)
	end
	for _, u in { len - bay.taper, len - bay.taper / 2, len } do
		table.insert(list, u)
	end
	return list
end

-- How far out the bay's edge stands `u` meters along it.
local function reach(bay, u)
	local len = bay.to - bay.from
	return bay.depth * math.min(1, u / bay.taper, (len - u) / bay.taper)
end

function M.draw(net, index, road, d)
	local profile = road.profile
	local half = pgeo.width(profile) / 2
	local up = { 0, 1, 0 }
	for _, bay in M.places(net, index) do
		local list = stops(bay)
		local rows = {}
		for _, u in list do
			local x = ax.sample(road.axis, bay.from + u)
			local w = reach(bay, u)
			rows[#rows + 1] = { x = x, w = if w < 1e-3 then 0 else w }
		end
		for k = 1, #rows - 1 do
			local a, b = rows[k], rows[k + 1]
			local function pt(r, off, rise)
				return ax.point(r.x, half + off, rise)
			end
			-- The paved top, a triangle where an end comes to a point.
			if a.w == 0 then
				d:triangle(profile.asphalt, { pt(a, 0, M.RISE), pt(b, 0, M.RISE), pt(b, b.w, M.RISE) }, up)
			elseif b.w == 0 then
				d:triangle(profile.asphalt, { pt(a, 0, M.RISE), pt(b, 0, M.RISE), pt(a, a.w, M.RISE) }, up)
			else
				d:quad(profile.asphalt, {
					pt(a, 0, M.RISE),
					pt(b, 0, M.RISE),
					pt(b, b.w, M.RISE),
					pt(a, a.w, M.RISE),
				}, up)
				-- The solid white edge line along the bay's outer edge.
				local ia, ib = math.max(a.w - M.LINE - 0.05, 0), math.max(b.w - M.LINE - 0.05, 0)
				d:quad(profile.white, {
					pt(a, ia, M.LINE_RISE),
					pt(b, ib, M.LINE_RISE),
					pt(b, ib + M.LINE, M.LINE_RISE),
					pt(a, ia + M.LINE, M.LINE_RISE),
				}, up)
			end
		end
	end
end

return M
