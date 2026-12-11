-- Generator for the racing kinds. A `start_grid` paints its slots and a
-- `checkpoint` draws its gate; both publish `race` entries. A `race_course`
-- draws nothing: it publishes the course (laps, checkpoint ids in order, length)
-- and warns when its checkpoints are out of order or off the road.
local marks = require("race/marks")
local grids = require("race/grid")
local gates = require("race/gate")
local course = require("race/course")

return function(ctx)
	local out = {}
	for _, e in ipairs(ctx.entities("start_grid")) do
		if not e.hidden then
			out[#out + 1] = grids.build(ctx, e, marks)
		end
	end
	for _, e in ipairs(ctx.entities("checkpoint")) do
		if not e.hidden then
			out[#out + 1] = gates.build(ctx, e, marks)
		end
	end
	for _, e in ipairs(ctx.entities("race_course")) do
		if not e.hidden then
			out[#out + 1] = course.build(ctx, e)
		end
	end
	if #out > 0 then
		ctx.out.data("race", out)
	end
end
