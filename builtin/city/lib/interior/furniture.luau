-- Placeholder furniture: a few boxes against the walls of each room
--. A box is kept only if it leaves doorways
-- and stairs clear and every place that could be walked to before can still
-- be walked to.
local v = require("vec")
local C = require("interior/consts")
local plan_lib = require("interior/plan")
local grid = require("interior/grid")
local data = require("interior/furniture_data")

local GAP = 0.02
-- How close to a doorway or stair a box may stand.
local CLEAR = 0.6
local M = {}

local function gap(r, p)
	local dx = math.max(math.max(r[1] - p[1], 0), p[1] - r[2])
	local dy = math.max(math.max(r[3] - p[2], 0), p[2] - r[4])
	return math.sqrt(dx * dx + dy * dy)
end

local function overlap(a, b, margin)
	return a[1] < b[2] + margin and a[2] > b[1] - margin and a[3] < b[4] + margin and a[4] > b[3] - margin
end

-- Where `item` goes in a room {u0, u1, v0, v1}, if it fits there.
local function spot(item, room)
	local len, depth = item.size[1], item.size[2]
	local inset = item.inset or 0.1
	local sideways = item.wall == "left" or item.wall == "right"
	local span, across
	if sideways then
		span, across = room[4] - room[3], room[2] - room[1]
	else
		span, across = room[2] - room[1], room[4] - room[3]
	end
	if len + 2 * inset > span or depth * 2 > across then
		return nil
	end
	local low, high
	if sideways then
		low, high = room[3], room[4]
	else
		low, high = room[1], room[2]
	end
	local start
	if item.along == "start" then
		start = low + inset
	elseif item.along == "end" then
		start = high - inset - len
	else
		start = (low + high - len) / 2
	end
	local a0, a1 = start, start + len
	local u0, u1, v0, v1 = room[1], room[2], room[3], room[4]
	if item.wall == "back" then
		return { a0, a1, v1 - depth - GAP, v1 - GAP }
	elseif item.wall == "front" then
		return { a0, a1, v0 + GAP, v0 + depth + GAP }
	elseif item.wall == "left" then
		return { u0 + GAP, u0 + depth + GAP, a0, a1 }
	elseif item.wall == "right" then
		return { u1 - depth - GAP, u1 - GAP, a0, a1 }
	end
	return nil
end

-- Furniture for the rooms of `plan`: a list of {rect, height}. `starts` and
-- `targets` are as for the walk check and `reached` what that found; `keep`
-- are rectangles that must stay empty, such as the openings of stairs.
function M.furnish(frame, plan, starts, targets, reached, keep)
	local stay = {}
	for _, k in ipairs(keep) do
		stay[#stay + 1] = k
	end
	for _, s in ipairs(plan.stairs or {}) do
		stay[#stay + 1] = { s[1], s[1] + C.SHAFT, s[2], frame.depth - C.SHELL }
	end
	-- Rooms are measured with their doorways closed.
	local closed = { walls = {}, stairs = plan.stairs or {}, rooms = {} }
	for _, w in ipairs(plan.walls or {}) do
		closed.walls[#closed.walls + 1] = { from = w.from, to = w.to, doors = {} }
	end
	local solid = {}
	for _, w in ipairs(plan.walls or {}) do
		for _, s in ipairs(plan_lib.solid(w)) do
			solid[#solid + 1] = s
		end
	end
	local doorways = {}
	for _, w in ipairs(plan.walls or {}) do
		local way = v.unit(v.sub(w.to, w.from))
		for _, d in ipairs(w.doors or {}) do
			for i = -6, 6 do
				doorways[#doorways + 1] = v.add(w.from, v.scale(way, d + C.DOOR[1] / 12 * i))
			end
		end
	end
	local seen = {}
	local placed = {}
	for _, room in ipairs(plan.rooms or {}) do
		local skip = false
		for _, r in ipairs(seen) do
			if gap(r, room) == 0 then
				skip = true
				break
			end
		end
		if skip then
			continue
		end
		local _, bounds = grid.walk(frame, closed, { room }, {}, {}, true)
		if not bounds then
			continue
		end
		seen[#seen + 1] = bounds
		local area = (bounds[2] - bounds[1]) * (bounds[4] - bounds[3])
		local set = nil
		for i = #data.rooms, 1, -1 do
			if area >= data.rooms[i].min_area then
				set = data.rooms[i]
				break
			end
		end
		if not set then
			continue
		end
		for _, item in ipairs(set.items) do
			local rect = spot(item, bounds)
			if not rect then
				continue
			end
			local free = true
			for _, p in ipairs(placed) do
				if overlap(p.rect, rect, 0.05) then
					free = false
					break
				end
			end
			if free then
				for _, k in ipairs(stay) do
					if overlap(k, rect, 0.4) then
						free = false
						break
					end
				end
			end
			if free then
				for _, q in ipairs(doorways) do
					if gap(rect, q) < CLEAR then
						free = false
						break
					end
				end
			end
			if free then
				for _, s in ipairs(solid) do
					local a, b = s[1], s[2]
					local steps = math.max(math.ceil(v.length(v.sub(b, a)) / 0.1), 1)
					for i = 0, steps do
						local p = v.add(a, v.scale(v.sub(b, a), i / steps))
						if gap(rect, p) <= C.WALL / 2 then
							free = false
							break
						end
					end
					if not free then
						break
					end
				end
			end
			if not free then
				continue
			end
			local blocks = {}
			for _, p in ipairs(placed) do
				blocks[#blocks + 1] = p.rect
			end
			blocks[#blocks + 1] = rect
			local now = grid.walk(frame, plan, starts, targets, blocks)
			local ok = true
			for i, was in ipairs(reached) do
				if was and not now[i] then
					ok = false
					break
				end
			end
			if ok then
				placed[#placed + 1] = { rect = rect, height = item.size[3] }
			end
		end
	end
	return placed
end

return M
