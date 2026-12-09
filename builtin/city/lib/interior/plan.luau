-- Floor plans: the frame of a rectangular building, the solid stretches of a
-- wall, and the built-in layout.
local v = require("vec")
local C = require("interior/consts")
local M = {}

-- For a rectangle wound with positive area (2D points), whose `front` edge
-- (0-based) has the door. nil for other shapes.
function M.frame(ring, front)
	if #ring ~= 4 then
		return nil
	end
	local function corner(i)
		return ring[(front + i) % 4 + 1]
	end
	for i = 0, 3 do
		local a, b, c = corner(i), corner(i + 1), corner(i + 2)
		if math.abs(v.dot(v.unit(v.sub(b, a)), v.unit(v.sub(c, b)))) >= 0.05 then
			return nil
		end
	end
	local along = v.unit(v.sub(corner(1), corner(0)))
	local frame = {
		origin = corner(0),
		along = along,
		into = v.right(along),
		width = geo.length(corner(0), corner(1)),
		depth = geo.length(corner(1), corner(2)),
	}
	-- A plan point `u, v` at height `y`.
	function frame.at(u, w, y)
		local p = v.add(frame.origin, v.add(v.scale(frame.along, u), v.scale(frame.into, w)))
		return { p[1], y, p[2] }
	end
	-- A direction in plan as a 3D vector.
	function frame.toward(u, w, y)
		local p = v.add(v.scale(frame.along, u), v.scale(frame.into, w))
		return { p[1], y, p[2] }
	end
	return frame
end

-- The solid stretches of a wall between doorways, as end points.
function M.solid(wall)
	local total = v.length(v.sub(wall.to, wall.from))
	local way = v.unit(v.sub(wall.to, wall.from))
	local function along(s)
		return v.add(wall.from, v.scale(way, s))
	end
	local doors = {}
	for i, d in ipairs(wall.doors or {}) do
		doors[i] = d
	end
	table.sort(doors)
	doors[#doors + 1] = total + C.DOOR[1] / 2
	local out = {}
	local from = 0
	for _, d in ipairs(doors) do
		local to = math.min(d - C.DOOR[1] / 2, total)
		if to - from > 0.02 then
			out[#out + 1] = { along(from), along(to) }
		end
		from = math.max(from, d + C.DOOR[1] / 2)
	end
	return out
end

function M.stair_length(height)
	local steps = math.ceil(height / 2 / C.RISE)
	return C.LANDING * 2 + steps * C.TREAD
end

-- Where the stair of the built-in layout goes, if there is room.
local function corner(frame, door, tallest)
	local w, d = frame.width, frame.depth
	local long = M.stair_length(tallest)
	local u
	if door < w / 2 then
		u = w - C.SHELL - C.SHAFT
	else
		u = C.SHELL
	end
	if d - C.SHELL - long > C.SHELL + 1.5 and w >= C.SHAFT + 2 * C.SHELL + 1.5 then
		return { u, d - C.SHELL - long }
	end
	return nil
end

local function wall(from, to, doors)
	return { from = from, to = to, doors = doors }
end

-- The built-in layout of one floor: a corridor in line with the front door,
-- rooms off both sides and a stair at the back.
function M.layout(frame, door, stair, open)
	local w, d = frame.width, frame.depth
	local plan = { walls = {}, stairs = {}, rooms = {} }
	local left = door - C.CORRIDOR / 2
	local right_side = door + C.CORRIDOR / 2
	local function side(on_left)
		if on_left then
			return left - C.SHELL
		end
		return w - C.SHELL - right_side
	end
	local halls = not open
		and side(true) >= 2.4
		and side(false) >= 2.4
		and (stair == nil or side(stair[1] < door) >= C.SHAFT)
	if stair then
		local u, s = stair[1], stair[2]
		plan.stairs[#plan.stairs + 1] = { u, s }
		local on_left = u < door
		local inner = on_left and u + C.SHAFT or u
		plan.walls[#plan.walls + 1] = wall({ inner, s }, { inner, d - C.SHELL }, { C.LANDING / 2 })
		local from, to, doors
		if halls then
			if on_left then
				from, to, doors = C.SHELL, left, {}
			else
				from, to, doors = right_side, w - C.SHELL, {}
			end
		else
			from, to, doors = u, u + C.SHAFT, { C.SHAFT / 2 }
		end
		plan.walls[#plan.walls + 1] = wall({ from, s }, { to, s }, doors)
	end
	if not halls then
		plan.rooms[#plan.rooms + 1] = { door, math.min(C.SHELL + 2, d / 2) }
		return plan
	end
	for _, side_ in ipairs({ { C.SHELL, left, left }, { right_side, w - C.SHELL, right_side } }) do
		local from, to, at = side_[1], side_[2], side_[3]
		local last = d - C.SHELL
		if stair and stair[1] + C.SHAFT / 2 > from and stair[1] + C.SHAFT / 2 < to then
			last = stair[2]
		end
		local count = math.max(math.floor((last - C.SHELL) / 4.5 + 0.5), 1)
		local each = (last - C.SHELL) / count
		local doors = {}
		for i = 0, count - 1 do
			local a = C.SHELL + each * i
			doors[#doors + 1] = each * i + each / 2
			plan.rooms[#plan.rooms + 1] = { (from + to) / 2, a + each / 2 }
			if i > 0 then
				plan.walls[#plan.walls + 1] = wall({ from, a }, { to, a }, {})
			end
		end
		plan.walls[#plan.walls + 1] = wall({ at, C.SHELL }, { at, last }, doors)
	end
	return plan
end

-- The plans a building is built from: its own, or the built-in layout.
function M.plans(frame, facade, interior, door)
	if interior.plans and #interior.plans > 0 then
		return interior.plans
	end
	local tallest = math.max(facade.ground_height, facade.floor_height)
	local stair = nil
	if facade.floors > 1 then
		stair = corner(frame, door, tallest)
	end
	local ground = M.layout(frame, door, stair, facade.shopfront)
	if facade.floors == 1 then
		return { ground }
	end
	return { ground, M.layout(frame, door, stair, false) }
end

return M
