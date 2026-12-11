-- Where a ramp cuts its host road's sidewalk: the host stations over which
-- the ramp's paving (its kerb lines and between, sampled every 0.5 m along
-- and 0.4 m across) overlaps the host's sidewalk band, which a slip lane
-- pushes out; with half a meter's margin each end. The drawn sidewalk
-- (road/cross) and the sidewalk walk (road/walks) both stop there, so
-- neither lies on the ramp.
--
--   local ramp_gap = require("road/ramp_gap")
--   ramp_gap.gap(host, ramp, slip) -> {a, b} or nil
--       host, ramp: network roads; slip: the ramp's slip or branch on host
local vec = require("@std/vec")
local util = require("road/util")
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local place = require("road/place")

local sub, right, dot, length = vec.sub, vec.right, vec.dot, vec.length

local M = {}

M.MARGIN = 0.5
M.ALONG = 0.5

-- Gaps worked out once per slip.
local cache = setmetatable({}, { __mode = "k" })

function M.gap(host, ramp, slip)
	local known = cache[slip]
	if known ~= nil then
		return known or nil
	end
	local half = pgeo.width(host.profile) / 2
	local reach = half + host.profile.sidewalk
	local wide = pgeo.width(ramp.profile)
	local opening = { slip = slip, wide = wide }
	local anchor = ax.sample(host.axis, slip.s).p
	local guess = slip.s
	-- How far out from the host's axis q lies on the slip's side, the host
	-- station there and the host's height.
	local function across(q)
		local target = { q[1], q[3] }
		local s = guess
		for _ = 1, 5 do
			local x = ax.sample(host.axis, s)
			s = util.clamp(x.s + dot(sub(target, x.p), x.d), 0, host.axis.length)
		end
		local x = ax.sample(host.axis, s)
		return dot(sub(target, x.p), right(x.d)) * slip.side, s, x.y
	end
	local a0, a1 = ramp.setback[1], ramp.axis.length - ramp.setback[2]
	local steps = math.max(math.ceil((a1 - a0) / M.ALONG), 1)
	local across_n = math.max(math.ceil(wide / 0.4), 2)
	local lo, hi = nil, nil
	for k = 0, steps do
		local x = ax.sample(ramp.axis, a0 + (a1 - a0) * k / steps)
		if length(sub(x.p, anchor)) > 150 then
			continue
		end
		local outs, ss = {}, {}
		local level = true
		for j = 0, across_n do
			local q = ax.point(x, (j / across_n - 0.5) * wide, 0)
			local out, s, y = across(q)
			if math.abs(y - q[2]) >= 3 then
				level = false
				break
			end
			table.insert(outs, out)
			table.insert(ss, s)
		end
		if not level then
			continue
		end
		guess = ss[math.floor(#ss / 2) + 1]
		local push = place.shift(opening, guess)
		local least, most = math.min(table.unpack(outs)), math.max(table.unpack(outs))
		if least < reach + push - 0.05 and most > half + push + 0.05 then
			for _, s in ss do
				lo = if lo == nil then s else math.min(lo, s)
				hi = if hi == nil then s else math.max(hi, s)
			end
		end
	end
	local gap = if lo == nil then nil else { lo - M.MARGIN, hi + M.MARGIN }
	cache[slip] = gap or false
	return gap
end

return M
