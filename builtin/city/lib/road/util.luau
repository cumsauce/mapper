-- Small helpers shared by the road network modules.
--
--   local util = require("road/util")
--   util.PI, util.TAU
--   util.clamp(x, lo, hi)          clamp
--   util.rem(x, m)                 remainder in [0, m) for m > 0
--   util.between(a, b)             angle from leg a to leg b toward a's right
--   util.meet(theta, wa, wb)       {along a, along b} where two leg edges meet
--   util.sort(list, less)          stable sort in place (ties keep their order)
--   util.copy(t)                   a deep copy of a list of numbers and lists
--   util.setup(ctx)                lets util.array make host arrays
--   util.array(t)                  t, or for an empty t a host array that reaches JSON as []
--   util.fmt1(x)                   one decimal place
--   util.maxf(list, key)           the item with the greatest key: the last of equal maxima
local vec = require("@std/vec")

local M = {}

M.PI = math.pi
M.TAU = 2 * math.pi

function M.clamp(x, lo, hi)
	if x < lo then
		return lo
	elseif x > hi then
		return hi
	end
	return x
end

function M.rem(x, m)
	local r = x % m
	if r < 0 then
		r += m
	end
	return r
end

function M.between(a, b)
	return M.rem(math.atan2(vec.cross(a, b), vec.dot(a, b)), M.TAU)
end

function M.meet(theta, wa, wb)
	local s, c = math.sin(theta), math.cos(theta)
	return { (wb + wa * c) / s, (wa + wb * c) / s }
end

function M.sort(list, less)
	local n = #list
	-- Insertion sort: stable, and lists here are short.
	for i = 2, n do
		local v = list[i]
		local j = i - 1
		while j >= 1 and less(v, list[j]) do
			list[j + 1] = list[j]
			j -= 1
		end
		list[j + 1] = v
	end
	return list
end

-- A deep copy of a list (and lists of lists).
function M.copy(t)
	local out = {}
	for k, v in t do
		if type(v) == "table" then
			out[k] = M.copy(v)
		else
			out[k] = v
		end
	end
	return out
end

-- The host's empty arrays carry a protected metatable that makes them reach
-- JSON as [] rather than {}; a fresh one stands in for any empty list.
local empty = nil

function M.setup(ctx)
	empty = function()
		return ctx.entities("\0none")
	end
end

-- `t`, or when it is empty a host array, so it reaches JSON as []. Use the
-- result: an empty table cannot be marked in place.
function M.array(t)
	if empty and next(t) == nil then
		return empty()
	end
	return t
end

function M.fmt1(x)
	return string.format("%.1f", x)
end

-- The item with the greatest key: on ties the last wins.
function M.maxf(list, key)
	local best, value = nil, nil
	for _, item in list do
		local k = key(item)
		if best == nil or k >= value then
			best, value = item, k
		end
	end
	return best
end

-- The item with the least key: on ties the first wins.
function M.minf(list, key)
	local best, value = nil, nil
	for _, item in list do
		local k = key(item)
		if best == nil or k < value then
			best, value = item, k
		end
	end
	return best
end

return M
