-- Draws each bollard_row entity: boxes along its +X axis.
local box = require("@std/box")

return function(ctx)
	for _, e in ipairs(ctx.entities("bollard_row")) do
		if not e.hidden then
			local k = e.kind
			local d = draw.new()
			for i = 0, (k.count or 5) - 1 do
				local x = i * (k.spacing or 2)
				local h = k.height or 0.9
				local lo = geo.transform({ x - 0.1, 0, -0.1 }, e.transform)
				local hi = geo.transform({ x + 0.1, h, 0.1 }, e.transform)
				box.add(d, k.color or "#d8d2c6", lo, hi)
			end
			d:emit(e.id, e.name, e.group)
		end
	end
end
