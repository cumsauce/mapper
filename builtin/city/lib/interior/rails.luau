-- Placeholder handrails along the open sides of the stairs and the openings
-- they leave in the floors.
local v = require("@std/vec")
local C = require("interior/consts")
local S = require("interior/solids")

local HEIGHT = 0.9
local BAR = 0.025
local POST = 0.03
local SPACING = 1.1
local M = { DROP = 1.0 }

-- A square bar between two {u, v, y} points.
local function bar(drawing, frame, a, b, half)
	local way = v.unit({ b[1] - a[1], b[2] - a[2] })
	if v.length(way) < 0.5 then
		way = { 0, 1 }
	end
	local side = v.scale(v.right(way), half)
	local function c(e, x, y)
		local at = e == 0 and a or b
		return frame.at(at[1] + side[1] * x, at[2] + side[2] * x, at[3] + y * half)
	end
	local centre = frame.at((a[1] + b[1]) / 2, (a[2] + b[2]) / 2, (a[3] + b[3]) / 2)
	local faces = {
		{ c(0, -1, -1), c(1, -1, -1), c(1, 1, -1), c(0, 1, -1) },
		{ c(0, -1, 1), c(1, -1, 1), c(1, 1, 1), c(0, 1, 1) },
		{ c(0, -1, -1), c(1, -1, -1), c(1, -1, 1), c(0, -1, 1) },
		{ c(0, 1, -1), c(1, 1, -1), c(1, 1, 1), c(0, 1, 1) },
		{ c(0, -1, -1), c(0, 1, -1), c(0, 1, 1), c(0, -1, 1) },
		{ c(1, -1, -1), c(1, 1, -1), c(1, 1, 1), c(1, -1, 1) },
	}
	for _, quad in ipairs(faces) do
		local m = { 0, 0, 0 }
		for _, p in ipairs(quad) do
			m = { m[1] + p[1] / 4, m[2] + p[2] / 4, m[3] + p[3] / 4 }
		end
		drawing:quad(C.RAIL, quad, { m[1] - centre[1], m[2] - centre[2], m[3] - centre[3] })
	end
end

-- A rail whose top follows `a` to `b`, with a post about every meter.
local function run(drawing, frame, a, b)
	bar(drawing, frame, a, b, BAR)
	local posts = math.max(math.ceil(v.length({ b[1] - a[1], b[2] - a[2] }) / SPACING), 1)
	for i = 0, posts do
		local t = i / posts
		local p = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t, a[3] + (b[3] - a[3]) * t }
		S.block(drawing, frame, C.RAIL, { p[1] - POST, p[1] + POST, p[2] - POST, p[2] + POST }, p[3] - HEIGHT - 0.1, p[3] - BAR)
	end
end

-- Whether a wall of the plan already stands along `u` over `[v0, v1]`.
local function walled(plan, u, v0, v1)
	for _, w in ipairs(plan.walls or {}) do
		if
			math.abs(w.from[1] - u) < 0.2
			and math.abs(w.to[1] - u) < 0.2
			and math.min(w.from[2], w.to[2]) < v1
			and math.max(w.from[2], w.to[2]) > v0
		then
			return true
		end
	end
	return false
end

-- Rails on the open sides of one stair, whose landing runs to `back` (the
-- frame's back wall if nil).
function M.stair(drawing, frame, plan, at, base, height, back)
	local u, w = at[1], at[2]
	local steps = math.ceil(height / 2 / C.RISE)
	local rise = height / 2 / steps
	local start, last = w + C.LANDING, w + C.LANDING + steps * C.TREAD
	local half = base + height / 2
	back = back or frame.depth - C.SHELL
	local left, far = u + POST, u + C.SHAFT - POST
	if not walled(plan, u, start, back) then
		local function level_at(x)
			return base + HEIGHT + rise * ((x - start) / C.TREAD + 1)
		end
		local top = last - C.TREAD
		run(drawing, frame, { left, start, level_at(start) }, { left, top, level_at(top) })
		if height / 2 > M.DROP then
			local level = half + HEIGHT
			run(drawing, frame, { left, top, level }, { left, back, level })
		end
	end
	if not walled(plan, u + C.SHAFT, start, back) then
		local function level_at(x)
			return half + HEIGHT + rise * (last - x) / C.TREAD
		end
		run(drawing, frame, { far, last, level_at(last) }, { far, start, level_at(start) })
		if height / 2 > M.DROP then
			local level = half + HEIGHT
			run(drawing, frame, { far, last, level }, { far, back, level })
		end
	end
end

-- Rails along the sides of the opening a stair leaves in the floor above,
-- `hole` being {u0, u1, v0, v1} and `floor` the floor's top.
function M.opening(drawing, frame, plan, hole, floor)
	local level = floor + HEIGHT
	for _, s in ipairs({ { hole[1] - POST, hole[1] }, { hole[2] + POST, hole[2] } }) do
		if not walled(plan, s[2], hole[3], hole[4]) then
			run(drawing, frame, { s[1], hole[3], level }, { s[1], hole[4], level })
		end
	end
end

return M
