-- The `checkpoint` kind: a gate across the road of two posts and a banner, and
-- on a finish line a chequered strip. Local frame: the origin is on the road's
-- axis, +Z along travel.
local M = {}

local POST, POST_TOP = 0.4, 6.6
local BANNER_LO, BANNER_HI, BANNER_DEEP = 5.0, 6.2, 0.3
local Y0, Y1 = 0.008, 0.02
local CELL = 0.5

function M.build(ctx, e, marks)
	local k = e.kind
	local lap = k.lap
	local start = k.start == true
	local chequered = lap or start
	local half = k.width / 2
	local tilt = k.tilt or 0
	local posts = if chequered then "#1a1a1a" else "#3b3d40"
	local banner = if lap then "#f2f2ee" elseif start then "#3f9d5a" else "#e07b22"
	local d = draw.new()
	local m = marks.new(d, e.transform)
	for _, side in { -1, 1 } do
		local near = half + 0.1
		local x0, x1 = side * near, side * (near + POST)
		if side < 0 then
			x0, x1 = x1, x0
		end
		-- Level tops; the foot is sunk 0.3 m under the road's lower edge there.
		local foot = math.min(tilt * x0, tilt * x1) - 0.3
		m.box(posts, x0, x1, foot, POST_TOP, -POST / 2, POST / 2, 0)
	end
	m.box(banner, -half - 0.1, half + 0.1, BANNER_LO, BANNER_HI, -BANNER_DEEP / 2, BANNER_DEEP / 2, 0)
	if chequered then
		local cells = math.floor(k.width / CELL)
		local x0 = -cells * CELL / 2
		for row = 0, 1 do
			for i = 0, cells - 1 do
				local color = if (i + row) % 2 == 0 then "#f2f2ee" else "#1a1a1a"
				local z0 = (row - 1) * CELL
				m.box(color, x0 + i * CELL, x0 + (i + 1) * CELL, Y0, Y1, z0, z0 + CELL, tilt)
			end
		end
	end
	d:emit(e.id, e.name, e.group)
	return {
		kind = "checkpoint",
		id = e.id,
		index = k.index,
		at = m.point(0, 0, 0),
		heading = marks.heading(e.transform),
		width = k.width,
		lap = lap,
		start = start,
	}
end

return M
