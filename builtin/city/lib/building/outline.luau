-- Outlines of a building: insets, tiers and the front.
local v = require("@std/vec")
local M = {}

-- The ring moved `by` meters inwards, if it keeps its shape (native).
function M.inset(ring, by)
	return geo.inset(ring, by)
end

-- The floor ranges of a building and the outline of each: a list of
-- {from, to, ring}.
function M.tiers(ctx, e, facade, ring)
	local steps = {}
	for i, s in ipairs(facade.setbacks) do
		steps[i] = { floor = s.floor or 0, inset = s.inset or 0, at = i }
	end
	table.sort(steps, function(a, b)
		if a.floor ~= b.floor then
			return a.floor < b.floor
		end
		return a.at < b.at
	end)
	local out = { { from = 0, to = facade.floors, ring = ring } }
	for _, step in ipairs(steps) do
		if step.floor == 0 or step.floor >= facade.floors then
			continue
		end
		local last = out[#out]
		local smaller = M.inset(last.ring, step.inset)
		if smaller then
			if step.floor == last.from then
				last.ring = smaller
			else
				last.to = step.floor
				out[#out + 1] = { from = step.floor, to = facade.floors, ring = smaller }
			end
		else
			ctx.out.warn(string.format("%s: no room to set floor %d back %s m", e.id, step.floor, tostring(step.inset)))
		end
	end
	return out
end

-- The longest wall (0-based edge), which gets the door.
function M.front(ring)
	return geo.longest(ring) - 1
end

return M
