-- Small placement helpers shared by what stands on roads and at their
-- intersections.
--
--   place.at(p, y)         {x, z} and a height -> {x, y, z}
--   place.flat(p)          {x, y, z} -> {x, z}
--   place.ground(p)        terrain height under a {x, z}, or nil
--   place.floor_at(p)      the same, or 0
--   place.bit(side)        1 for a positive side, else 0
--   place.span(slip)       host stations a slip lane covers, in order
--   place.shift(o, s)      how far an opening's lane pushes the road's edge out at `s`
local util = require("road/util")

local M = {}

function M.at(p, y)
	return { p[1], y, p[2] }
end

function M.flat(p)
	return { p[1], p[3] }
end

function M.ground(p)
	return terrain.ground(p[1], p[2])
end

function M.floor_at(p)
	return M.ground(p) or 0
end

function M.bit(side)
	return if side > 0 then 1 else 0
end

-- Host stations a slip lane covers, in order.
local function span(slip)
	local e = slip.s + slip.way * (slip.lane + slip.taper)
	return { math.min(slip.s, e), math.max(slip.s, e) }
end
M.span = span

-- How far an opening's lane pushes the road's edge out at `s`.
function M.shift(o, s)
	local slip = o.slip
	local sp = span(slip)
	if s < sp[1] or s > sp[2] then
		return 0
	end
	local u = (s - slip.s) * slip.way
	return o.wide * (1 - util.clamp((u - slip.lane) / math.max(slip.taper, 0.1), 0, 1))
end

return M
