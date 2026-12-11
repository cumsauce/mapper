-- A building kind's `plinth`: a wall from the floor down that many meters
-- round the footprint, so a building seated at its front on a slope stands
-- on it rather than in the air.
local v = require("@std/vec")

local M = {}

-- Draws `e`'s plinth round `ring` (plan points) below `base` in `color`;
-- none along a side where `blind(middle)` (a neighbour stands against it).
function M.draw(d, e, color, ring, base, blind)
	local depth = tonumber(e.kind.plinth) or 0
	if depth <= 0 then
		return
	end
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		if geo.length(a, b) >= 0.05 and not (blind and blind(v.scale(v.add(a, b), 0.5))) then
			local outward = v.scale(v.right(v.unit(v.sub(b, a))), -1)
			d:wall(color, a, b, base - depth, base, outward)
		end
	end
end

return M
