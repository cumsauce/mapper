-- Floor plans: the frame a building's plan is laid in, and the built-in
-- layout. Plans are in [u, v] meters: u along the front (longest) wall from
-- its left seen from outside, v inward, over the footprint's bounding
-- rectangle in that frame.
local v = require("@std/vec")
local C = require("interior/consts")
local shape = require("interior/shape")
local grid = require("interior/grid")
local M = {}

M.solid = shape.solid

-- The frame of a rectangle wound with positive area (2D points), whose
-- `front` edge (0-based) has the door. nil for other shapes.
local function rectangle(ring, front)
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
	return {
		origin = corner(0),
		along = along,
		into = v.right(along),
		width = geo.length(corner(0), corner(1)),
		depth = geo.length(corner(1), corner(2)),
		front_v = 0,
		shift = 0,
		rect = true,
	}
end

-- The frame of any footprint: along its front edge, over its bounding
-- rectangle in that direction.
local function bounded(ring, front)
	local n = #ring
	local o = ring[front + 1]
	local along = v.unit(v.sub(ring[(front + 1) % n + 1], o))
	local into = v.right(along)
	local u0, u1, v0, v1 = math.huge, -math.huge, math.huge, -math.huge
	for _, p in ipairs(ring) do
		local d = v.sub(p, o)
		local a, b = v.dot(d, along), v.dot(d, into)
		u0, u1 = math.min(u0, a), math.max(u1, a)
		v0, v1 = math.min(v0, b), math.max(v1, b)
	end
	return {
		origin = v.add(o, v.add(v.scale(along, u0), v.scale(into, v0))),
		along = along,
		into = into,
		width = u1 - u0,
		depth = v1 - v0,
		front_v = -v0,
		shift = -u0,
		rect = false,
	}
end

-- The frame of a building's plan (`ring` wound with positive area, the door
-- on its `front` edge, 0-based) and the outline of each of its `floors`
-- from `tiers` ({from, to, ring}): `frame.floors[f + 1]` is {ring, inner
-- (inside the outer walls), fit (where a stair may stand), deep (where a
-- body stands clear of the walls), segments (the outer walls' inner faces,
-- for the walk), tier, simple}. A floor is simple when it is the plain
-- rectangle of its frame. nil if a floor has no room inside its walls.
function M.frame(ring, front, tiers, floors)
	local frame = rectangle(ring, front) or bounded(ring, front)
	function frame.at(u, w, y)
		local p = v.add(frame.origin, v.add(v.scale(frame.along, u), v.scale(frame.into, w)))
		return { p[1], y, p[2] }
	end
	function frame.toward(u, w, y)
		local p = v.add(v.scale(frame.along, u), v.scale(frame.into, w))
		return { p[1], y, p[2] }
	end
	-- A world plan point in the frame.
	function frame.plan(p)
		local d = v.sub(p, frame.origin)
		return { v.dot(d, frame.along), v.dot(d, frame.into) }
	end
	frame.simple = frame.rect and #tiers == 1
	frame.floors = {}
	local w, d, S = frame.width, frame.depth, C.SHELL
	for f = 0, floors - 1 do
		local t = 1
		for i, tier in ipairs(tiers) do
			if f >= tier.from and f < tier.to then
				t = i
			end
		end
		local fl = { tier = t, simple = frame.simple, index = f + 1 }
		if frame.simple then
			fl.ring = { { 0, 0 }, { w, 0 }, { w, d }, { 0, d } }
			fl.inner = { { S, S }, { w - S, S }, { w - S, d - S }, { S, d - S } }
		else
			local plan = {}
			for i, p in ipairs(tiers[t].ring) do
				plan[i] = frame.plan(p)
			end
			fl.ring = plan
			fl.inner = geo.inset(plan, S)
			if not fl.inner then
				return nil
			end
			local face = geo.inset(plan, S - C.WALL / 2) or fl.inner
			fl.segments = {}
			for i = 1, #face do
				fl.segments[i] = { face[i], face[i % #face + 1] }
			end
		end
		fl.fit = geo.inset(fl.ring, S - 0.02) or fl.inner
		fl.deep = geo.inset(fl.ring, S + C.BODY + 0.15) or fl.inner
		frame.floors[f + 1] = fl
	end
	return frame
end

-- How far along the front wall its door is, as the facade puts it: the
-- middle of the middle bay.
function M.entrance(ring, front, facade)
	local width = geo.length(ring[front + 1], ring[(front + 1) % #ring + 1])
	local bays = math.max(1, math.floor(width / facade.bay))
	local bay = width / bays
	return math.floor(bays / 2) * bay + bay / 2
end

-- Where one stands just inside the front door at `door` along u.
function M.start(frame, door)
	return { door, frame.front_v + C.SHELL + C.BODY + 0.15 }
end

-- A room of a plan is a point or {at = point, use = ...}.
function M.point(room)
	return room.at or room
end

function M.use(room)
	if room.at then
		return room.use
	end
	return nil
end

function M.stair_length(height)
	local steps = math.ceil(height / 2 / C.RISE)
	return C.LANDING * 2 + steps * C.TREAD
end

-- Where the stair at `s` on floor `fl` ends at the back: the back wall of a
-- simple frame, else where its shaft first meets the walls of this floor
-- or any above that it stands under, so a stack of stairs ends alike.
function M.stair_back(frame, fl, s)
	if fl.simple then
		return frame.depth - C.SHELL
	end
	local back = math.huge
	for f = fl.index, #frame.floors do
		local ring = frame.floors[f].inner
		for _, x in ipairs({ s[1] + 0.05, s[1] + C.SHAFT / 2, s[1] + C.SHAFT - 0.05 }) do
			local reach = shape.reach(ring, x, s[2] + 0.01)
			if reach then
				back = math.min(back, reach)
			elseif f <= fl.index + 1 then
				back = math.min(back, s[2])
			end
		end
	end
	return back
end

-- Where the stair of the built-in layout goes in a simple frame, if there
-- is room.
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

-- Where the stair of the built-in layout goes in any other frame: in the
-- side away from the door if it can, as far out and back as it fits inside
-- every floor with room to step onto it.
local function find(frame, door, tallest)
	local long = M.stair_length(tallest)
	local floors = frame.floors
	local function fits(u, s)
		local r = { u, u + C.SHAFT, s, s + long }
		local before = { u + 0.2, u + C.SHAFT - 0.2, s - 1.2, s - 0.05 }
		for f = #floors, 1, -1 do
			if not shape.fits(r, floors[f].fit) or not shape.fits(before, floors[f].fit) then
				return false
			end
		end
		return true
	end
	local b = shape.bounds(floors[1].inner)
	local left = door - C.CORRIDOR / 2 - C.SHAFT
	local right = door + C.CORRIDOR / 2
	-- Each side: where to start, which way to step and where to stop.
	local sides = {
		{ b[1], 0.5, left },
		{ b[2] - C.SHAFT, -0.5, right },
	}
	if door < frame.width / 2 then
		sides = { sides[2], sides[1] }
	end
	local lowest = frame.front_v + C.SHELL + 1.5
	for _, side in ipairs(sides) do
		local u = side[1]
		while (side[2] > 0 and u <= side[3] + 1e-6) or (side[2] < 0 and u >= side[3] - 1e-6) do
			local s = b[4] - long
			while s >= lowest do
				if fits(u, s) then
					return { u, s }
				end
				s -= 0.5
			end
			u += side[2]
		end
	end
	return nil
end

local function wall(from, to, doors)
	return { from = from, to = to, doors = doors }
end

-- The built-in layout of one floor: a corridor in line with the front door,
-- rooms off both sides and a stair at the back running to `back`. Also,
-- for each room, {area, rect, divider (its wall towards the front), behind
-- (the one towards the back)} by wall index.
function M.layout(frame, door, stair, open, back)
	local w, d = frame.width, frame.depth
	local v0 = frame.front_v + C.SHELL
	local plan = { walls = {}, stairs = {}, rooms = {} }
	local meta = {}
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
		plan.walls[#plan.walls + 1] = wall({ inner, s }, { inner, back }, { C.LANDING / 2 })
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
		local deep = math.min(v0 + 2, frame.front_v + (d - frame.front_v) / 2)
		plan.rooms[#plan.rooms + 1] = { at = { door, deep } }
		meta[1] = { area = w * (d - frame.front_v), rect = { C.SHELL, w - C.SHELL, v0, d - C.SHELL } }
		return plan, meta
	end
	for _, side_ in ipairs({ { C.SHELL, left, left }, { right_side, w - C.SHELL, right_side } }) do
		local from, to, at = side_[1], side_[2], side_[3]
		local last = d - C.SHELL
		if stair and stair[1] + C.SHAFT / 2 > from and stair[1] + C.SHAFT / 2 < to then
			last = stair[2]
		end
		local count = math.max(math.floor((last - v0) / 4.5 + 0.5), 1)
		local each = (last - v0) / count
		local doors = {}
		local column = {}
		for i = 0, count - 1 do
			local a = v0 + each * i
			doors[#doors + 1] = each * i + each / 2
			plan.rooms[#plan.rooms + 1] = { at = { (from + to) / 2, a + each / 2 } }
			local m = { area = (to - from) * each, rect = { from, to, a, a + each } }
			if i > 0 then
				plan.walls[#plan.walls + 1] = wall({ from, a }, { to, a }, {})
				m.divider = #plan.walls
				column[#column].behind = #plan.walls
			end
			column[#column + 1] = m
			meta[#plan.rooms] = m
		end
		plan.walls[#plan.walls + 1] = wall({ at, v0 }, { at, last }, doors)
	end
	return plan, meta
end

-- Uses for the rooms of a built-in floor: a shop where the ground floor is
-- open, else the largest a living room, the smallest a bathroom and the one
-- before it a kitchen (with three and four rooms or more), bedrooms between
-- and storage for any under 5 m2.
function M.assign(plan, meta, open)
	local rooms = plan.rooms
	local n = #rooms
	if open then
		for _, r in ipairs(rooms) do
			r.use = "shop"
		end
		return
	end
	local order = {}
	for i = 1, n do
		order[i] = i
	end
	table.sort(order, function(a, b)
		if meta[a].area ~= meta[b].area then
			return meta[a].area > meta[b].area
		end
		return a < b
	end)
	for rank, i in ipairs(order) do
		local use = "bedroom"
		if rank == 1 then
			use = "living"
		elseif n >= 3 and rank == n then
			use = "bathroom"
		elseif n >= 4 and rank == n - 1 then
			use = "kitchen"
		end
		if use ~= "living" and meta[i].area < 5 then
			use = "storage"
		end
		rooms[i].use = use
	end
end

-- Fits a built-in floor to its outline `fl`: rooms with no part inside are
-- dropped and the others' points moved inside, then, walking from `starts`,
-- a room that cannot be reached loses the wall to its neighbour in its row,
-- one at a time, until every room is reached or no wall is left to take.
local function repair(frame, plan, meta, fl, starts, back)
	local rooms, kept = {}, {}
	for i, r in ipairs(plan.rooms) do
		local p = r.at
		if not geo.inside(p, fl.deep) then
			p = shape.spot(meta[i].rect, fl.deep)
		end
		if p then
			r.at = p
			rooms[#rooms + 1] = r
			kept[#kept + 1] = meta[i]
		end
	end
	plan.rooms = rooms
	if #starts > 0 then
		local stairs = {}
		for _, s in ipairs(plan.stairs) do
			stairs[#stairs + 1] = { s[1], s[2], back = back }
		end
		for _ = 1, #plan.walls do
			local view = { walls = {}, stairs = stairs }
			for _, w in ipairs(plan.walls) do
				if not w.gone then
					view.walls[#view.walls + 1] = w
				end
			end
			local targets = {}
			for i, r in ipairs(rooms) do
				targets[i] = r.at
			end
			local reached = grid.walk(frame, view, starts, targets, {}, false, fl)
			local changed = false
			for i, m in ipairs(kept) do
				if not reached[i] then
					for _, k in ipairs({ m.divider, m.behind }) do
						local w = plan.walls[k]
						if w and not w.gone then
							w.gone = true
							changed = true
							break
						end
					end
				end
				if changed then
					break
				end
			end
			if not changed then
				break
			end
		end
	end
	local walls = {}
	for _, w in ipairs(plan.walls) do
		if not w.gone then
			walls[#walls + 1] = w
		end
	end
	plan.walls = walls
	return kept
end

-- The plans a building is built from: its own, or the built-in layout (two
-- for a simple frame, the ground and the rest; one a floor otherwise).
-- `door` is the front door's u.
function M.plans(frame, facade, interior, door)
	if interior.plans and #interior.plans > 0 then
		return interior.plans
	end
	local tallest = math.max(facade.ground_height, facade.floor_height)
	if frame.simple then
		local stair = nil
		if facade.floors > 1 then
			stair = corner(frame, door, tallest)
		end
		local back = frame.depth - C.SHELL
		local ground, gm = M.layout(frame, door, stair, facade.shopfront, back)
		M.assign(ground, gm, facade.shopfront)
		if facade.floors == 1 then
			return { ground }
		end
		local upper, um = M.layout(frame, door, stair, false, back)
		M.assign(upper, um, false)
		return { ground, upper }
	end
	local stair = nil
	if facade.floors > 1 then
		stair = find(frame, door, tallest)
	end
	local back = stair and M.stair_back(frame, frame.floors[1], stair) or frame.depth - C.SHELL
	local out = {}
	for f = 0, facade.floors - 1 do
		local open = f == 0 and facade.shopfront
		local plan, meta = M.layout(frame, door, stair, open, back)
		local starts = {}
		if f == 0 then
			starts = { M.start(frame, door) }
		elseif stair then
			starts = { { stair[1] + C.FLIGHT / 2, stair[2] + C.LANDING / 2 } }
		end
		meta = repair(frame, plan, meta, frame.floors[f + 1], starts, back)
		M.assign(plan, meta, open)
		out[f + 1] = plan
	end
	return out
end

return M
