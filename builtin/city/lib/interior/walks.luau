-- The walk graph of an interior for games (the `walks` data): on each floor
-- a graph from where one arrives (the front door, the stair heads) through
-- the doorways to every room and stair, and each stair as a chain of
-- segments from its foot to the floor above. A place the straight graph
-- cannot reach is walked to along the walk check's own grid
-- (`geo.flood_trace`), straightened, so no segment cuts a wall. Also each
-- room's outline, traced round a flood from its point with the doors shut.
-- All in [u, v] plan meters of the frame; build.luau puts them in the world.
local v = require("@std/vec")
local C = require("interior/consts")
local shape = require("interior/shape")
local M = {}

-- How far a walk keeps from a wall, and how far in front of a doorway the
-- walk turns through it.
local CLEAR = 0.25
local APPROACH = 0.6

local function to_segment(p, a, b)
	local ab = v.sub(b, a)
	local l2 = v.dot(ab, ab)
	local t = 0
	if l2 > 1e-12 then
		t = math.clamp(v.dot(v.sub(p, a), ab) / l2, 0, 1)
	end
	return v.length(v.sub(p, v.add(a, v.scale(ab, t))))
end

local function crosses(a, b, c, d)
	local ab, cd = v.sub(b, a), v.sub(d, c)
	local d1, d2 = v.cross(ab, v.sub(c, a)), v.cross(ab, v.sub(d, a))
	local d3, d4 = v.cross(cd, v.sub(a, c)), v.cross(cd, v.sub(b, c))
	return d1 * d2 < 0 and d3 * d4 < 0
end

-- The least distance between segments a..b and c..d.
local function gap(a, b, c, d)
	if crosses(a, b, c, d) then
		return 0
	end
	return math.min(to_segment(a, c, d), to_segment(b, c, d), to_segment(c, a, b), to_segment(d, a, b))
end

-- What a walk on floor `fl` must keep clear of: the solid stretches of the
-- plan's walls, the outer walls and each stair's shaft.
local function obstacles(frame, plan, fl)
	local out = shape.spans(plan, fl)
	if fl.simple then
		local S, w, d = C.SHELL, frame.width, frame.depth
		local r = { { S, S }, { w - S, S }, { w - S, d - S }, { S, d - S } }
		for i = 1, 4 do
			out[#out + 1] = { r[i], r[i % 4 + 1] }
		end
	else
		for _, s in ipairs(fl.segments) do
			out[#out + 1] = s
		end
	end
	for _, s in ipairs(plan.stairs or {}) do
		local back = s.back or frame.depth - C.SHELL
		local u0, u1, v0, v1 = s[1], s[1] + C.SHAFT, s[2] + C.LANDING, back
		local r = { { u0, v0 }, { u1, v0 }, { u1, v1 }, { u0, v1 } }
		for i = 1, 4 do
			out[#out + 1] = { r[i], r[i % 4 + 1] }
		end
	end
	return out
end

local function clear_of(a, b, walls, least)
	for _, s in ipairs(walls) do
		if gap(a, b, s[1], s[2]) < least then
			return false
		end
	end
	return true
end

-- The walk check's grid (as interior/grid builds it) for geo.flood_trace.
local function grid_spec(frame, plan, fl)
	local segments = shape.spans(plan, fl)
	if not (fl == nil or fl.simple) then
		for _, s in ipairs(fl.segments) do
			segments[#segments + 1] = s
		end
	end
	local boxes = {}
	for _, s in ipairs(plan.stairs or {}) do
		local far = 1e30
		if not fl.simple and s.back then
			far = s.back + C.BODY
		end
		boxes[#boxes + 1] = { s[1] - C.BODY, s[1] + C.SHAFT + C.BODY, s[2] + C.LANDING + C.BODY, far }
	end
	return {
		width = frame.width,
		depth = frame.depth,
		cell = 0.15,
		edge = C.SHELL + C.BODY,
		clear = C.BODY + C.WALL / 2,
		segments = segments,
		boxes = boxes,
	}
end

-- Whether a plan point is on floor `fl`, away from its outer walls.
local function on_floor(frame, fl, p)
	if fl.simple then
		local lo = C.SHELL + 0.2
		return p[1] >= lo and p[1] <= frame.width - lo and p[2] >= lo and p[2] <= frame.depth - lo
	end
	return geo.inside(p, fl.fit)
end

-- The walk of one floor: edges {a, b, kind, width} in plan from `starts` to
-- each of `targets` that `reached` says the walk check reached; the first
-- `rooms` targets are rooms, the rest stair landings.
function M.floor(frame, plan, fl, starts, targets, reached, rooms)
	local walls = obstacles(frame, plan, fl)
	local nodes = {}
	local function node(p, what)
		for i, n in ipairs(nodes) do
			if math.abs(n.p[1] - p[1]) < 0.01 and math.abs(n.p[2] - p[2]) < 0.01 then
				for k, x in pairs(what) do
					n[k] = x
				end
				return i
			end
		end
		local n = { p = p }
		for k, x in pairs(what) do
			n[k] = x
		end
		nodes[#nodes + 1] = n
		return #nodes
	end
	for _, p in ipairs(starts) do
		node(p, { start = true })
	end
	local goal = {}
	for i, p in ipairs(targets) do
		if reached[i] then
			goal[#goal + 1] = node(p, { room = i <= rooms })
		end
	end
	-- Each doorway, and a point in front of it each side.
	for wi, wall in ipairs(plan.walls or {}) do
		local way = v.unit(v.sub(wall.to, wall.from))
		local side = v.right(way)
		for di, at in ipairs(wall.doors or {}) do
			local m = v.add(wall.from, v.scale(way, at))
			if fl.simple or geo.inside(m, fl.ring) then
				local tag = wi .. "/" .. di
				local fronts = {}
				for _, sign in ipairs({ -1, 1 }) do
					local q = v.add(m, v.scale(side, sign * APPROACH))
					if on_floor(frame, fl, q) and clear_of(q, q, walls, CLEAR) then
						fronts[#fronts + 1] = node(q, { front = tag })
					end
				end
				if #fronts == 2 then
					node(m, { door = tag })
				end
			end
		end
	end
	-- Places to turn: round each end of a stretch of wall, round each
	-- stair's shaft and in each corner of the floor.
	local function turn(q)
		if on_floor(frame, fl, q) and clear_of(q, q, walls, CLEAR + 0.05) then
			node(q, {})
		end
	end
	for _, s in ipairs(shape.spans(plan, fl)) do
		for _, ends in ipairs({ { s[1], s[2] }, { s[2], s[1] } }) do
			local p = ends[1]
			local out = v.unit(v.sub(ends[1], ends[2]))
			local side = v.right(out)
			for _, sign in ipairs({ -1, 1 }) do
				turn(v.add(p, v.add(v.scale(out, APPROACH), v.scale(side, sign * APPROACH))))
			end
		end
	end
	for _, s in ipairs(plan.stairs or {}) do
		local back = s.back or frame.depth - C.SHELL
		local u0, u1, v0, v1 = s[1], s[1] + C.SHAFT, s[2] + C.LANDING, back
		for _, c in ipairs({ { u0, v0, -1, -1 }, { u1, v0, 1, -1 }, { u1, v1, 1, 1 }, { u0, v1, -1, 1 } }) do
			turn({ c[1] + c[3] * APPROACH, c[2] + c[4] * APPROACH })
		end
	end
	for _, p in ipairs(fl.deep) do
		turn(p)
	end
	-- Which pairs can be walked straight: a doorway only to its own fronts.
	local n = #nodes
	local function linked(i, j)
		local a, b = nodes[i], nodes[j]
		if a.door or b.door then
			local d, other = a.door, b
			if not d then
				d, other = b.door, a
			end
			if other.door or other.front ~= d then
				return false
			end
		end
		return clear_of(a.p, b.p, walls, CLEAR)
	end
	local cost, from, done = {}, {}, {}
	for i = 1, n do
		cost[i] = nodes[i].start and 0 or math.huge
	end
	for _ = 1, n do
		local best = nil
		for i = 1, n do
			if not done[i] and cost[i] < math.huge and (best == nil or cost[i] < cost[best]) then
				best = i
			end
		end
		if not best then
			break
		end
		done[best] = true
		for j = 1, n do
			if not done[j] then
				local c = cost[best] + v.length(v.sub(nodes[j].p, nodes[best].p))
				if c < cost[j] and linked(best, j) then
					cost[j], from[j] = c, best
				end
			end
		end
	end
	local edges, seen = {}, {}
	local function edge(i, j)
		local key = math.min(i, j) .. "-" .. math.max(i, j)
		if seen[key] then
			return
		end
		seen[key] = true
		local a, b = nodes[i], nodes[j]
		local kind, width = "corridor", C.CORRIDOR
		if a.room or b.room then
			kind, width = "room", 1.5
		end
		if a.door or b.door then
			width = C.DOOR[1]
		end
		edges[#edges + 1] = { a = a.p, b = b.p, kind = kind, width = width }
	end
	local missed = {}
	for _, g in ipairs(goal) do
		if cost[g] == math.huge then
			missed[#missed + 1] = g
		else
			local i = g
			while from[i] do
				edge(from[i], i)
				i = from[i]
			end
		end
	end
	if #missed == 0 then
		return edges
	end
	-- The walk check reached them some way this graph misses: follow its
	-- grid from the starts, cutting corners only where the walk stays clear.
	local spec = grid_spec(frame, plan, fl)
	spec.starts, spec.targets = starts, {}
	for i, g in ipairs(missed) do
		spec.targets[i] = nodes[g].p
	end
	local traced = geo.flood_trace(spec)
	for _, path in ipairs(traced.paths) do
		local g = missed[path.target]
		local way = {}
		for _, p in ipairs(path.points) do
			way[#way + 1] = p
		end
		way[#way + 1] = nodes[g].p
		-- From the start the grid set out from: the one nearest its first cell.
		local first, near = nil, math.huge
		for _, p in ipairs(starts) do
			local d = v.length(v.sub(p, way[1]))
			if d < near then
				first, near = p, d
			end
		end
		if first then
			table.insert(way, 1, first)
		end
		local i = 1
		while i < #way do
			local j = #way
			while j > i + 1 and not clear_of(way[i], way[j], walls, CLEAR) do
				j -= 1
			end
			local last = j == #way
			local kind, width = "corridor", C.CORRIDOR
			if last and nodes[g].room then
				kind, width = "room", 1.5
			end
			edges[#edges + 1] = { a = way[i], b = way[j], kind = kind, width = width }
			i = j
		end
	end
	return edges
end

-- The rooms of a floor: {use, ring, area} for each room point, its ring
-- the outline of a flood from the point with every door shut, grown back
-- out to about the walls' middles and simplified within 0.15 m: an L-shaped
-- room is an L.
function M.rooms(frame, plan, fl, uses)
	local shut = { walls = {}, stairs = plan.stairs }
	for i, w in ipairs(plan.walls or {}) do
		shut.walls[i] = { from = w.from, to = w.to }
	end
	local spec = grid_spec(frame, shut, fl)
	spec.outline, spec.grow, spec.simplify = true, C.BODY, 0.15
	local out = {}
	for i, p in ipairs(plan.rooms or {}) do
		spec.starts = { p }
		local ring = geo.flood_trace(spec).rings[1]
		if ring and #ring >= 3 then
			local area = geo.area(ring)
			if area < 0 then
				local flipped = {}
				for k = #ring, 1, -1 do
					flipped[#flipped + 1] = ring[k]
				end
				ring, area = flipped, -area
			end
			out[#out + 1] = { use = uses[i] or "room", ring = ring, area = area }
		end
	end
	return out
end

-- The walk up the stair at `s` ({u, v}, its near-left corner) from a floor
-- at `low` to the one `height` above: plan points with heights {u, v, y},
-- from its landing up the first flight, across the half landing that runs
-- to `back`, up the second and onto the landing above.
function M.stair(s, back, low, height)
	local u, sv = s[1], s[2]
	local steps = math.ceil(height / 2 / C.RISE)
	local start = sv + C.LANDING
	local last = start + steps * C.TREAD
	local middle = (last + back) / 2
	local a, b = u + C.FLIGHT / 2, u + C.SHAFT - C.FLIGHT / 2
	local half, top = low + height / 2, low + height
	local foot = sv + C.LANDING / 2
	return {
		{ a, foot, low },
		{ a, start, low },
		{ a, last, half },
		{ a, middle, half },
		{ b, middle, half },
		{ b, last, half },
		{ b, start, top },
		{ a, foot, top },
	}
end

return M
