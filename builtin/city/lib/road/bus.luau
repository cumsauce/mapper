-- Bus lanes: where they lie across a road and the paint that marks them.
--
--   local bus = require("road/bus")
--   bus.spans(profile, half, divide, median) -> {{x0, x1, travel}}
--       across the road (meters right of the axis), travel 1 forward, -1 back.
--       `bus_lane = true` takes the outermost lane each way; a width adds a
--       lane that wide each way between the curb side (parking, bike) and
--       the traffic lanes.
--   bus.marks(profile, spans, {from, to}) -> {Mark}
--       red-brown over each span, with BUS lettered every LETTERING meters.
local marks = require("road/marks")
local pgeo = require("road/profile_geo")
local font = require("@std/font")

local M = {}

M.COLOR = "#8c3a2b"
M.LETTERING = 60
-- Letters this long along the road.
M.TALL = 2.4

function M.on(profile)
	local b = profile.bus_lane
	return b == true or (type(b) == "number" and b > 0)
end

function M.spans(profile, half, divide, median)
	local out = {}
	if not M.on(profile) or profile.traffic == false then
		return out
	end
	local added = pgeo.bus_width(profile)
	local lw = profile.lane_width
	if added > 0 then
		local kerb = profile.parking + profile.bike
		table.insert(out, { half - kerb - added, half - kerb, 1 })
		table.insert(out, { -half + kerb, -half + kerb + added, -1 })
		return out
	end
	local f, b = profile.lanes_forward, profile.lanes_back
	if f > 0 then
		local x0 = divide + median + (f - 1) * lw
		table.insert(out, { x0, x0 + lw, 1 })
	end
	if b > 0 then
		local x1 = divide - median - (b - 1) * lw
		table.insert(out, { x1 - lw, x1, -1 })
	end
	return out
end

function M.marks(profile, spans, range)
	local from, to = range[1], range[2]
	local out = {}
	if to - from < 1 then
		return out
	end
	for _, span in spans do
		local x0, x1, travel = span[1], span[2], span[3]
		local fill = marks.paint(M.COLOR, { x0 + 0.05, x1 - 0.05 }, { from, to })
		fill.color[4] = 0.85
		fill.height = 0.002
		table.insert(out, fill)
		local wide, rects = font.blocks("BUS")
		local lane = x1 - x0
		-- Letters as wide as fits, at most 1 m to a capital's height.
		local across = math.min(1, (lane - 0.5) / math.max(wide, 0.1))
		if across <= 0.2 then
			continue
		end
		local middle = (x0 + x1) / 2
		local s = from + 12
		while s + M.TALL < to - 4 do
			-- Read by drivers travelling `travel`: their right is +x when
			-- going forward and -x when going back.
			for _, r in rects do
				local a = middle + travel * (r[1] - wide / 2) * across
				local b = middle + travel * (r[3] - wide / 2) * across
				local p = s + (if travel > 0 then r[2] else 1 - r[4]) * M.TALL
				local q = s + (if travel > 0 then r[4] else 1 - r[2]) * M.TALL
				table.insert(out, marks.paint(profile.white, { math.min(a, b), math.max(a, b) }, { p, q }))
			end
			s += M.LETTERING
		end
	end
	return out
end

return M
