-- The walk check: a flood over a grid of the floor (the generic `grid.flood`
-- native, cells of 0.15 m).
local shape = require("interior/shape")
local C = require("interior/consts")
local M = {}

local BODY, WALL, SHELL, LANDING, SHAFT = C.BODY, C.WALL, C.SHELL, C.LANDING, C.SHAFT
local HIGH = 1e30

-- Whether a body can walk from any of `starts` to each of `targets`, around
-- the walls, stairs and `blocks` ({u0, u1, v0, v1}). With `want_bounds` also
-- the plan area the reached cells cover, from `starts` (nil if none). `fl`
-- is the floor (see plan.frame): walls are clipped to its outline and its
-- outer walls hold the body in, unless it is a simple rectangle.
function M.walk(frame, plan, starts, targets, blocks, want_bounds, fl)
	local segments = shape.spans(plan, fl)
	local simple = fl == nil or fl.simple
	if not simple then
		for _, s in ipairs(fl.segments) do
			segments[#segments + 1] = s
		end
	end
	local boxes = {}
	-- The flights fill each shaft past its near landing.
	for _, s in ipairs(plan.stairs or {}) do
		local far = HIGH
		if not simple and s.back then
			far = s.back + BODY
		end
		boxes[#boxes + 1] = { s[1] - BODY, s[1] + SHAFT + BODY, s[2] + LANDING + BODY, far }
	end
	for _, b in ipairs(blocks or {}) do
		boxes[#boxes + 1] = { b[1] - BODY, b[2] + BODY, b[3] - BODY, b[4] + BODY }
	end
	local made = grid.flood({
		width = frame.width,
		depth = frame.depth,
		cell = 0.15,
		edge = SHELL + BODY,
		clear = BODY + WALL / 2,
		margin = BODY,
		segments = segments,
		boxes = boxes,
		starts = starts,
		targets = targets,
		bounds = want_bounds or false,
	})
	return made.reached, made.bounds
end

return M
