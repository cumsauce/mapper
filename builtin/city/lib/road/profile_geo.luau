-- What a road profile implies for its cross section: the width, the turn-lane
-- pocket side, where the lanes divide and what a slip lane takes.
--
--   local pgeo = require("road/profile_geo")
--   pgeo.width(profile)                 curb to curb
--   pgeo.pocket(profile) -> -1 | 1 | nil which side turn lanes approach on
--   pgeo.divide_of(profile, half, median) where traffic splits
--   pgeo.bus_width(profile)             an added bus lane each side, or 0
--   pgeo.inset(profile)                 curb to the traffic lanes: parking, bike, bus
--   pgeo.slip_span(slip) -> {a, b}      host stations a slip lane covers
--   pgeo.shift(opening, s)              how far an opening pushes the edge out
local axis = require("road/axis")
local marks = require("road/marks")


local M = {}

local function clamp(v, lo, hi)
	if v < lo then
		return lo
	elseif v > hi then
		return hi
	end
	return v
end

M.width = marks.width

function M.slip_span(slip)
	local e = slip.s + slip.way * (slip.lane + slip.taper)
	return { math.min(slip.s, e), math.max(slip.s, e) }
end

function M.shift(opening, s)
	local slip = opening.slip
	local span = M.slip_span(slip)
	if s < span[1] or s > span[2] then
		return 0
	end
	local u = (s - slip.s) * slip.way
	return opening.wide * (1 - clamp((u - slip.lane) / math.max(slip.taper, 0.1), 0, 1))
end

function M.pocket(profile)
	if profile.turn_lane <= 0 then
		return nil
	elseif profile.median >= 2.5 then
		return -1
	elseif profile.parking >= 2.2 then
		return 1
	end
	return nil
end

-- An added bus lane's width each side (`bus_lane` a number), else 0.
function M.bus_width(profile)
	local bus = profile.bus_lane
	return if type(bus) == "number" and bus > 0 then bus else 0
end

-- What lies between the curb and the traffic lanes on each side.
function M.inset(profile)
	return profile.parking + profile.bike + M.bus_width(profile)
end

function M.divide_of(profile, half, median)
	local x = -half + profile.parking
	x = x + profile.bike + M.bus_width(profile)
	x = x + (profile.lanes_back * profile.lane_width)
	return x + median
end

return M
