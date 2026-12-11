-- An axis-aligned box in model space, drawn as six quads with outward
-- normals (nothing generic about it: stand-in art is boxes).
--
--   box.add(d, color, min, max)   `min` and `max` are {x, y, z} corners
local M = {}

function M.add(d, color, min, max)
	local x0, y0, z0 = min[1], min[2], min[3]
	local x1, y1, z1 = max[1], max[2], max[3]
	d:quad(color, { { x1, y0, z1 }, { x1, y0, z0 }, { x1, y1, z0 }, { x1, y1, z1 } }, { 1, 0, 0 })
	d:quad(color, { { x0, y0, z0 }, { x0, y0, z1 }, { x0, y1, z1 }, { x0, y1, z0 } }, { -1, 0, 0 })
	d:quad(color, { { x0, y1, z1 }, { x1, y1, z1 }, { x1, y1, z0 }, { x0, y1, z0 } }, { 0, 1, 0 })
	d:quad(color, { { x0, y0, z0 }, { x1, y0, z0 }, { x1, y0, z1 }, { x0, y0, z1 } }, { 0, -1, 0 })
	d:quad(color, { { x0, y0, z1 }, { x1, y0, z1 }, { x1, y1, z1 }, { x0, y1, z1 } }, { 0, 0, 1 })
	d:quad(color, { { x1, y0, z0 }, { x0, y0, z0 }, { x0, y1, z0 }, { x1, y1, z0 } }, { 0, 0, -1 })
end

return M
