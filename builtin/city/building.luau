-- Generator for the building kind; see docs/generators.md.
local shell = require("building/shell")

return function(ctx)
	for _, e in ipairs(ctx.entities("building")) do
		if not e.hidden then
			shell.build(ctx, e)
		end
	end
end
