-- The `start_grid` kind: slot positions and the white boxes that mark them.
-- Local frame: the entity's origin is the middle of the front row, +Z along
-- travel; later rows lie behind it (negative z).
local M = {}

local LINE = "#f2f2ee"
-- Marks stand 8 mm off the road and are 12 mm thick: the road's own layers
-- are painted into its surface, so no face of theirs is within 2 mm.
local Y0, Y1 = 0.008, 0.02
local WIDTH, LENGTH, STROKE = 2.4, 5, 0.12

-- Where slot `i` (1 = pole) sits: {x, z} in the grid's frame.
function M.slot(k, i)
	local columns = k.columns
	local row = (i - 1) // columns
	local col = (i - 1) % columns
	local x = ((columns - 1) / 2 - col) * k.gap
	local z = -row * k.spacing - (if col % 2 == 1 then k.stagger else 0)
	return x, z
end

function M.build(ctx, e, marks)
	local k = e.kind
	local d = draw.new()
	local m = marks.new(d, e.transform)
	local heading = marks.heading(e.transform)
	local slots = {}
	local tilt = k.tilt or 0
	for i = 1, k.slots do
		local x, z = M.slot(k, i)
		local x0, x1 = x - WIDTH / 2, x + WIDTH / 2
		local z0, z1 = z - LENGTH / 2, z + LENGTH / 2
		m.box(LINE, x0, x1, Y0, Y1, z1 - STROKE, z1, tilt)
		m.box(LINE, x0, x1, Y0, Y1, z0, z0 + STROKE, tilt)
		m.box(LINE, x0, x0 + STROKE, Y0, Y1, z0 + STROKE, z1 - STROKE, tilt)
		m.box(LINE, x1 - STROKE, x1, Y0, Y1, z0 + STROKE, z1 - STROKE, tilt)
		local at = m.point(x, tilt * x, z)
		slots[i] = { index = i, at = at, heading = heading }
	end
	d:emit(e.id, e.name, e.group)
	return { kind = "grid", id = e.id, slots = slots }
end

return M
