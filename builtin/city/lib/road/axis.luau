--[[
The alignment of a road: straights, clothoids and arcs, with banking and
grades. The numeric work is the generic native `curve` (src/geom/curve.rs).

Types ( V2 = {x, z}, V3 = {x, y, z}, 1-based arrays):

  Station = {s, p: V2, y, d: V2, tilt, lift}
    s     distance along the axis
    p, y  plan position and height of the surface on the axis
    d     unit heading
    tilt  fall per meter to the right; lift: rise that keeps the low edge down

  Axis = {stations: {Station}, length, min_radius, pi: {number}, handle}
    min_radius is math.huge on a straight road. `handle` is the native axis:
    never edit `stations` by hand, use grade/bank (they refresh it).

Functions:

  axis.new(points: {V2}, radius, spiral) -> Axis        -- curve.new
  axis.sample(a: Axis, s) -> Station                    -- clamped
  axis.span(a: Axis, from, to) -> {Station}             -- with a station at each end
  axis.grade(a: Axis, heights: {number}, ends: {head, tail})  -- in place
  axis.bank(a: Axis, degrees, reach, ends: {head, tail})      -- in place
  axis.clone(a: Axis) -> Axis                           -- grading a copy leaves this one alone
  axis.max_grade(a: Axis) -> number
  axis.point(x: Station, offset, up) -> V3              -- a point beside and above the axis

Constants: axis.STEP = 4, axis.SAG = 0.02, axis.CREST = 20.
]]
local M = {}


M.STEP = 4
M.SAG = 0.02
M.CREST = 20


function M.new(points, radius, spiral)
	return curve.new(points, radius, spiral)
end

function M.sample(a, s)
	return curve.sample(a, s)
end

function M.span(a, from, to)
	return curve.span(a, from, to)
end

function M.grade(a, heights, ends)
	curve.grade(a, heights, ends)
end

function M.bank(a, degrees, reach, ends)
	curve.bank(a, degrees, reach, ends)
end

function M.clone(a)
	return curve.clone(a)
end

function M.max_grade(a)
	return curve.max_grade(a)
end

-- A point `offset` to the right of the axis and `up` from the surface.
function M.point(x, offset, up)
	local p, d = x.p, x.d
	-- right(d) = {-d[2], d[1]}
	return { p[1] - d[2] * offset, x.y + x.lift - offset * x.tilt + up, p[2] + d[1] * offset }
end

return M
