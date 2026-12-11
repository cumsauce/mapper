-- Thin placeholder boxes for racing kinds, drawn in an entity's local frame
-- (+Z along travel, +X to the left of it) and emitted in the world.
--
--   local marks = require("race/marks")
--   local m = marks.new(d, e.transform)
--   m.box(color, x0, x1, y0, y1, z0, z1, tilt)   a box; its y follows the road's
--                                                cross fall `tilt` (meters of
--                                                height per meter of local x)
--   m.point(x, y, z) -> {x, y, z}                a local point in the world
--   marks.heading(transform) -> degrees from +Z toward +X the entity faces
local M = {}

function M.heading(t)
	local o = geo.transform({ 0, 0, 0 }, t)
	local a = geo.transform({ 0, 0, 1 }, t)
	return math.deg(math.atan2(a[1] - o[1], a[3] - o[3]))
end

function M.new(d, t)
	local origin = geo.transform({ 0, 0, 0 }, t)
	local m = {}
	function m.point(x, y, z)
		return geo.transform({ x, y, z }, t)
	end
	local function dir(x, y, z)
		local p = geo.transform({ x, y, z }, t)
		local n = { p[1] - origin[1], p[2] - origin[2], p[3] - origin[3] }
		local size = math.max(math.sqrt(n[1] * n[1] + n[2] * n[2] + n[3] * n[3]), 1e-6)
		return { n[1] / size, n[2] / size, n[3] / size }
	end
	function m.box(color, x0, x1, y0, y1, z0, z1, tilt)
		tilt = tilt or 0
		local function P(x, y, z)
			return m.point(x, y + tilt * x, z)
		end
		local up = math.sqrt(tilt * tilt + 1)
		d:quad(color, { P(x1, y0, z1), P(x1, y0, z0), P(x1, y1, z0), P(x1, y1, z1) }, dir(1, 0, 0))
		d:quad(color, { P(x0, y0, z0), P(x0, y0, z1), P(x0, y1, z1), P(x0, y1, z0) }, dir(-1, 0, 0))
		d:quad(color, { P(x0, y1, z1), P(x1, y1, z1), P(x1, y1, z0), P(x0, y1, z0) }, dir(-tilt / up, 1 / up, 0))
		d:quad(color, { P(x0, y0, z0), P(x1, y0, z0), P(x1, y0, z1), P(x0, y0, z1) }, dir(tilt / up, -1 / up, 0))
		d:quad(color, { P(x0, y0, z1), P(x1, y0, z1), P(x1, y1, z1), P(x0, y1, z1) }, dir(0, 0, 1))
		d:quad(color, { P(x1, y0, z0), P(x0, y0, z0), P(x0, y1, z0), P(x1, y1, z0) }, dir(0, 0, -1))
	end
	return m
end

return M
