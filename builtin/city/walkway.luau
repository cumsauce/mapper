-- Generator for the `walkway` kind: draws nothing, publishes its points as
-- `walks` segments (the same data roads and grounds publish), so a walk on a
-- footbridge or other elevated way joins the game's walk graph.
return function(ctx)
	local out = {}
	for _, e in ipairs(ctx.entities("walkway")) do
		local k = e.kind
		local points = k.points
		if not e.hidden and points then
			local wide = k.width or 2
			local kind = k.kind or "bridge"
			for i = 1, #points - 1 do
				out[#out + 1] = { a = points[i], b = points[i + 1], width = wide, kind = kind, owner = e.id }
			end
		end
	end
	if #out > 0 then
		ctx.out.data("walks", out)
	end
end
