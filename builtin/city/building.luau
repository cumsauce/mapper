-- Generator for the building kind; see docs/generators.md.
local shell = require("building/shell")
local data = require("building/data")

return function(ctx)
	local cols = {}
	for _, e in ipairs(ctx.entities("building")) do
		if not e.hidden then
			local col = data.new(e.id)
			shell.build(ctx, e, col, shell.neighbours(ctx, e))
			cols[#cols + 1] = col
		end
	end
	data.publish(ctx, cols)
end
