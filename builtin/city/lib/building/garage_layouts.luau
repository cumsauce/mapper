-- How a car park climbs: each ramp layout finds room for itself in the plan
-- and says what the decks, walls and bays round it are. A layout is a table:
--   levels   storeys of parking above the ground
--   slabs    {holes, y}: decks above the ground, the plan less `holes`
--   storeys  {lo, hi, vlo?, vhi?}: between two decks, for columns
--   floors   {y, vlo?, vhi?, ground?, gaps?, rows?}: decks with a low wall
--            round them and bays; `gaps[i]` are {from, to} meters along
--            edge i left open, `rows` where rows of stalls start across v
--            (else every 16 m from the front)
--   full     {vlo, vhi}: bands of the outline walled from the ground up
--   clear    plan rectangles kept free of columns and bays
--   draw(d)  the ramps and their walls
-- and for the game data (building/garage_data):
--   paths    {points = {{u, v, y}}, kind}: walks along the ramps ("ramp",
--            bottom first) and through the helix tower's doors ("deck")
--   ports    {u, v, y}: where those paths meet a deck
--   blocks   plan rectangles no walk on any deck crosses (ramp strips and
--            their walls, the helix tower)
--   tower    the helix tower's plan rectangle when it stands outside the plan
-- `G` is what garage.build knows of the building (see there).
-- How far a ramp stands inside the walls beside it.
local TUCK = 0.02
local S = require("interior/solids")
local shape = require("interior/shape")
local M = {}

local K = {
	CONCRETE = "#8d8b85",
	SLAB = 0.3,
	WALL = 0.2,
	PARAPET = 1.1,
	-- Meters of ramp per meter of rise.
	GRADE = 7,
	-- Stall depth, and the aisle between two rows.
	STALL = 5,
	AISLE = 6,
	COLUMN = 0.5,
	LINE = 0.1,
	-- The helix: its core's radius, segments per turn and the level landing
	-- each side of its door, in segments.
	CORE = 2,
	SEGMENTS = 36,
	LANDING = 3,
}
M.K = K
local SLAB, WALL, PARAPET = K.SLAB, K.WALL, K.PARAPET

local function overlap(a, b)
	return a[1] < b[2] and a[2] > b[1] and a[3] < b[4] and a[4] > b[3]
end
M.overlap = overlap

-- Where a strip of ramps goes in the plan (inside `inner`, bounds `b`): a
-- strip `width` wide whose ramps run `run` with `approach` of level deck
-- before and after. Along u at the back first, then along v at the far side.
-- {axis, r0, s0, s1, approach} or nil.
local function place(inner, b, run, width)
	for _, approach in ipairs({ 6, 3 }) do
		for _, axis in ipairs({ "u", "v" }) do
			-- r runs along the ramp, s across it.
			local r_lo, r_hi, s_lo, s_hi = b[1], b[2], b[3], b[4]
			if axis == "v" then
				r_lo, r_hi, s_lo, s_hi = b[3], b[4], b[1], b[2]
			end
			local s = s_hi - WALL - 0.2 - width
			while s >= s_lo + WALL do
				local middle = (r_lo + r_hi - run) / 2
				local shift = 0
				while middle - shift >= r_lo or middle + shift <= r_hi do
					for _, r0 in ipairs({ middle - shift, middle + shift }) do
						local zone = { r0 - approach, r0 + run + approach, s, s + width }
						if axis == "v" then
							zone = { s, s + width, r0 - approach, r0 + run + approach }
						end
						if shape.fits(zone, inner) then
							return { axis = axis, r0 = r0, s0 = s, s1 = s + width, approach = approach }
						end
					end
					shift += 1
				end
				s -= 1
			end
		end
	end
	return nil
end

-- A rectangle given along (r) and across (s) ramps on `axis`, in the plan.
local function rs(axis, r0, r1, s0, s1)
	if axis == "u" then
		return { r0, r1, s0, s1 }
	end
	return { s0, s1, r0, r1 }
end

-- A point given along (r) and across (s) ramps on `axis`, with a height.
local function pt(axis, r, s, y)
	if axis == "u" then
		return { r, s, y }
	end
	return { s, r, y }
end

-- A ramp's walk from `a` up to `b`, both ends ports onto their decks.
local function ramp_walk(lay, a, b)
	lay.paths[#lay.paths + 1] = { points = { a, b }, kind = "ramp" }
	lay.ports[#lay.ports + 1] = a
	lay.ports[#lay.ports + 1] = b
end

-- A sloped slab over the rectangle r0..r1 by s0..s1 on `axis`, at `y0` at
-- r0 and `y1` at r1, `run` long.
local function slope(d, G, axis, r0, r1, s0, s1, y0, y1, run)
	-- A little inside the walls beside it, so its sides never lie on their
	-- faces.
	s0, s1 = s0 + TUCK, s1 - TUCK
	local frame = G.frame
	local function p(r, s, y)
		local r_, s_ = r, s
		if axis == "v" then
			r_, s_ = s, r
		end
		return frame.at(r_, s_, y)
	end
	local function dir(r, s, y)
		if axis == "v" then
			return frame.toward(s, r, y)
		end
		return frame.toward(r, s, y)
	end
	local concrete = G.concrete
	local t = { p(r0, s0, y0), p(r1, s0, y1), p(r1, s1, y1), p(r0, s1, y0) }
	local u = { p(r0, s0, y0 - SLAB), p(r1, s0, y1 - SLAB), p(r1, s1, y1 - SLAB), p(r0, s1, y0 - SLAB) }
	local up = dir(-(y1 - y0) / run, 0, 1)
	d:quad(concrete, t, up)
	d:quad(concrete, u, { -up[1], -up[2], -up[3] })
	d:quad(concrete, { t[1], t[2], u[2], u[1] }, dir(0, -1, 0))
	d:quad(concrete, { t[4], t[3], u[3], u[4] }, dir(0, 1, 0))
	d:quad(concrete, { t[1], t[4], u[4], u[1] }, dir(-1, 0, 0))
	d:quad(concrete, { t[2], t[3], u[3], u[2] }, dir(1, 0, 0))
end

-- Decks one above another over the whole plan, each but the ground less
-- `holes(k)`; the ground's low wall open at the entry.
local function uniform(G, levels, holes)
	local lay = {
		levels = levels,
		slabs = {},
		storeys = {},
		floors = {},
		full = {},
		clear = {},
		paths = {},
		ports = {},
		blocks = {},
	}
	for k = 1, levels do
		lay.slabs[k] = { holes = holes(k), y = G.deck(k) }
	end
	for k = 0, levels - 1 do
		lay.storeys[#lay.storeys + 1] = { lo = G.deck(k), hi = G.deck(k + 1) }
	end
	for k = 0, levels do
		local fl = { y = G.deck(k), ground = k == 0 }
		if k == 0 then
			fl.gaps = { [G.front + 1] = { G.gap } }
		end
		lay.floors[#lay.floors + 1] = fl
	end
	return lay
end
M.uniform = uniform

-- No ramps: one deck on the roof.
function M.none(G)
	return uniform(G, 1, function()
		return {}
	end)
end

-- Straight ramps stacked in one strip, each from one deck to the next, all
-- climbing the same way: off a ramp, round the deck and onto the next.
function M.straight(G)
	local run, levels = G.run, G.levels
	local ramp = place(G.inner, G.b, run, G.width)
	if not ramp then
		return nil,
			string.format(
				"the footprint has no room for a %.0f m ramp %.0f m wide with level deck at each end",
				run,
				G.width
			)
	end
	local axis = ramp.axis
	local r0, r1, s0, s1 = ramp.r0, ramp.r0 + run, ramp.s0, ramp.s1
	-- The decks are open over the ramp and its walls, so a deck's edge never
	-- lies on a wall's face.
	local strip = rs(axis, r0, r1, s0 - WALL, s1 + WALL)
	local lay = uniform(G, levels, function()
		return { strip }
	end)
	lay.clear = { rs(axis, r0 - ramp.approach, r1 + ramp.approach, s0 - 1, s1 + 1) }
	lay.blocks = { rs(axis, r0, r1, s0 - WALL, s1 + WALL) }
	for k = 0, levels - 1 do
		local sm = (s0 + s1) / 2
		ramp_walk(lay, pt(axis, r0, sm, G.deck(k)), pt(axis, r1, sm, G.deck(k + 1)))
	end
	function lay.draw(d)
		for k = 0, levels - 1 do
			slope(d, G, axis, r0, r1, s0, s1, G.deck(k), G.deck(k + 1), run)
		end
		local top = G.deck(levels)
		for _, side in ipairs({ { s0 - WALL, s0 }, { s1, s1 + WALL } }) do
			S.block(d, G.frame, G.concrete, rs(axis, r0, r1, side[1], side[2]), G.base, top + PARAPET)
		end
		S.block(d, G.frame, G.concrete, rs(axis, r0 - WALL, r0, s0 - WALL, s1 + WALL), top, top + PARAPET)
	end
	return lay
end

-- Scissor ramps: two strips side by side, a wall between, climbing turn
-- about. Off one ramp at a deck's end, a U-turn into the other strip and up
-- the way one came, without circling the deck.
function M.switchback(G)
	local run, levels, width = G.run, G.levels, G.width
	local ramp = place(G.inner, G.b, run, 2 * width + WALL)
	if not ramp then
		return nil,
			string.format(
				"the footprint has no room for two %.0f m switchback ramps %.0f m wide side by side with level deck at each end",
				run,
				width
			)
	end
	local axis = ramp.axis
	local r0, r1, s0, s1 = ramp.r0, ramp.r0 + run, ramp.s0, ramp.s1
	-- Strip a climbs toward r1 from even decks, strip b toward r0 from odd.
	local a = { s0, s0 + width }
	local bb = { s1 - width, s1 }
	local function strip(st)
		return rs(axis, r0, r1, st[1], st[2])
	end
	-- The decks are open over the ramps and their walls (the middle one
	-- too), so a deck's edge never lies on a wall's face.
	local lay = uniform(G, levels, function(k)
		if k < levels then
			return { strip({ s0 - WALL, s1 + WALL }) }
		end
		-- The roof covers the strip no ramp reaches it by.
		if (levels - 1) % 2 == 0 then
			return { strip({ s0 - WALL, bb[1] }) }
		end
		return { strip({ a[2], s1 + WALL }) }
	end)
	lay.clear = { rs(axis, r0 - ramp.approach, r1 + ramp.approach, s0 - 1, s1 + 1) }
	lay.blocks = { rs(axis, r0, r1, s0 - WALL, s1 + WALL) }
	for k = 0, levels - 1 do
		if k % 2 == 0 then
			local sm = (a[1] + a[2]) / 2
			ramp_walk(lay, pt(axis, r0, sm, G.deck(k)), pt(axis, r1, sm, G.deck(k + 1)))
		else
			local sm = (bb[1] + bb[2]) / 2
			ramp_walk(lay, pt(axis, r1, sm, G.deck(k)), pt(axis, r0, sm, G.deck(k + 1)))
		end
	end
	function lay.draw(d)
		for k = 0, levels - 1 do
			if k % 2 == 0 then
				slope(d, G, axis, r0, r1, a[1], a[2], G.deck(k), G.deck(k + 1), run)
			else
				slope(d, G, axis, r0, r1, bb[1], bb[2], G.deck(k + 1), G.deck(k), run)
			end
		end
		local top = G.deck(levels)
		for _, side in ipairs({ { s0 - WALL, s0 }, { a[2], bb[1] }, { s1, s1 + WALL } }) do
			S.block(d, G.frame, G.concrete, rs(axis, r0, r1, side[1], side[2]), G.base, top + PARAPET)
		end
		-- On each deck the end where no ramp meets it is a drop: walled.
		for k = 1, levels do
			local y = G.deck(k)
			local across = rs(axis, r0 - WALL, r0, s0 - WALL, s1 + WALL)
			if k % 2 == 0 then
				across = rs(axis, r1, r1 + WALL, s0 - WALL, s1 + WALL)
			end
			S.block(d, G.frame, G.concrete, across, y, y + PARAPET)
		end
	end
	return lay
end

-- Split level: the plan's front and back halves half a storey apart, a gap
-- between them crossed by short ramps at both ends, one climbing from the
-- front to the back and the other from the back to the front.
function M.split(G)
	local b, h, levels, width = G.b, G.h, G.levels, G.width
	local run = h / 2 * K.GRADE
	local need = K.STALL + K.AISLE
	local middle = (b[3] + b[4] - run) / 2
	local found = nil
	for _, approach in ipairs({ 6, 3 }) do
		for shift = 0, 6 do
			for _, g0 in ipairs({ middle - shift, middle + shift }) do
				local g1 = g0 + run
				if found or g0 - b[3] - WALL < need or b[4] - WALL - g1 < need then
					continue
				end
				local function fits(u0)
					return shape.fits({ u0, u0 + width, g0 - approach, g1 + approach }, G.inner)
				end
				local left, right = nil, nil
				local u = b[1] + WALL + 0.2
				while u + width <= b[2] do
					if fits(u) then
						left = u
						break
					end
					u += 1
				end
				u = b[2] - WALL - 0.2 - width
				while u >= b[1] do
					if fits(u) then
						right = u
						break
					end
					u -= 1
				end
				if left and right and right - (left + width) >= K.AISLE then
					found = { g0 = g0, g1 = g1, left = left, right = right, approach = approach }
				end
			end
		end
		if found then
			break
		end
	end
	if not found then
		return nil,
			string.format(
				"the footprint has no room for a split level: each half needs %.0f m of depth beside %.1f m ramps, with ramps at both ends",
				need,
				run
			)
	end
	local g0, g1, approach = found.g0, found.g1, found.approach
	local left = { found.left, found.left + width }
	local right = { found.right, found.right + width }
	local function front(k)
		return G.deck(k)
	end
	local function back(j)
		return G.base + (j + 0.5) * h
	end
	local fronts = { { b[1] - 1, b[2] + 1, g0, b[4] + 1 } }
	local backs = { { b[1] - 1, b[2] + 1, b[3] - 1, g1 } }
	local lay = {
		levels = levels,
		slabs = {},
		storeys = {},
		floors = {},
		full = { { g0, g1 } },
		paths = {},
		ports = {},
		blocks = {},
	}
	for k = 1, levels do
		lay.slabs[#lay.slabs + 1] = { holes = fronts, y = front(k) }
	end
	for j = 0, levels - 1 do
		lay.slabs[#lay.slabs + 1] = { holes = backs, y = back(j) }
	end
	for k = 0, levels - 1 do
		lay.storeys[#lay.storeys + 1] = { lo = front(k), hi = front(k + 1), vhi = g0 }
	end
	for j = 0, levels - 1 do
		local lo = G.deck(0)
		if j > 0 then
			lo = back(j - 1)
		end
		lay.storeys[#lay.storeys + 1] = { lo = lo, hi = back(j), vlo = g1 }
	end
	-- Rows of stalls from each half's outer wall inward, an aisle kept
	-- along the gap for the ramps.
	local stall, aisle = K.STALL, K.AISLE
	-- Which way each row faces its aisle (+1 toward +v) rides along in
	-- `sides`.
	local front_rows, back_rows = {}, {}
	local front_sides, back_sides = {}, {}
	local start = b[3] + WALL + 0.1
	while start < g0 do
		for i, rv in ipairs({ start, start + stall + aisle }) do
			if rv + stall <= g0 - aisle then
				front_rows[#front_rows + 1] = rv
				front_sides[#front_rows] = i == 1 and 1 or -1
			end
		end
		start += 2 * stall + aisle
	end
	-- A hair further in than the front's rows, so the last stall's back
	-- is not left on the inset outline by rounding (and dropped).
	start = b[4] - WALL - 0.15 - stall
	while start > g1 do
		for i, rv in ipairs({ start, start - stall - aisle }) do
			if rv >= g1 + aisle then
				back_rows[#back_rows + 1] = rv
				back_sides[#back_rows] = i == 1 and -1 or 1
			end
		end
		start -= 2 * stall + aisle
	end
	for k = 0, levels do
		local fl = { y = front(k), vhi = g0, ground = k == 0, rows = front_rows, sides = front_sides }
		if k == 0 then
			fl.gaps = { [G.front + 1] = { G.gap } }
		end
		lay.floors[#lay.floors + 1] = fl
	end
	for j = 0, levels - 1 do
		lay.floors[#lay.floors + 1] = { y = back(j), vlo = g1, rows = back_rows, sides = back_sides }
	end
	-- Up the left ramp from the front to the back half, up the right from
	-- the back to the front a storey higher.
	local lm, rm = (left[1] + left[2]) / 2, (right[1] + right[2]) / 2
	for k = 0, levels - 1 do
		ramp_walk(lay, { lm, g0, front(k) }, { lm, g1, back(k) })
		ramp_walk(lay, { rm, g1, back(k) }, { rm, g0, front(k + 1) })
	end
	lay.clear = {
		{ b[1] - 1, b[2] + 1, g0, g1 },
		{ left[1] - 1, left[2] + 1, g0 - approach, g1 + approach },
		{ right[1] - 1, right[2] + 1, g0 - approach, g1 + approach },
	}
	function lay.draw(d)
		local frame, concrete = G.frame, G.concrete
		for k = 0, levels - 1 do
			slope(d, G, "v", g0, g1, left[1], left[2], front(k), back(k), run)
			slope(d, G, "v", g0, g1, right[1], right[2], front(k + 1), back(k), run)
		end
		local top = front(levels)
		for _, side in ipairs({
			{ left[1] - WALL, left[1] },
			{ left[2], left[2] + WALL },
			{ right[1] - WALL, right[1] },
			{ right[2], right[2] + WALL },
		}) do
			-- The outline's own wall (lay.full) stands where a side meets it.
			if side[1] > b[1] + 1e-3 and side[2] < b[2] - 1e-3 then
				S.block(d, frame, concrete, { side[1], side[2], g0, g1 }, G.base, top + PARAPET)
			end
		end
		-- A low wall along each half's edge over the gap, between the ramps,
		-- open where a stair core in the gap has its doors (`lay.gap.doors`,
		-- u ranges).
		local u0, u1 = left[2] + WALL, right[1] - WALL
		local function edge(v0, v1, y)
			local from = u0
			for _, door in ipairs(lay.gap.doors) do
				if door[1] > from then
					S.block(d, frame, concrete, { from, math.min(door[1], u1), v0, v1 }, y, y + PARAPET)
				end
				from = math.max(from, door[2])
			end
			if u1 > from then
				S.block(d, frame, concrete, { from, u1, v0, v1 }, y, y + PARAPET)
			end
		end
		for k = 0, levels do
			edge(g0 - WALL, g0, front(k))
		end
		for j = 0, levels - 1 do
			edge(g1, g1 + WALL, back(j))
		end
	end
	-- The gap between the halves, for a stair core that serves both.
	lay.gap = { g0 = g0, g1 = g1, u0 = left[2] + WALL, u1 = right[1] - WALL, front = front, back = back, doors = {} }
	return lay
end

-- The helix: a square tower round a circular ramp of one turn a storey,
-- climbing round a solid core, level for a stretch either side of a door
-- in the tower's side at every deck. In a back corner of the plan if one
-- holds it, else against a flat end of the plan, outside it.
function M.helix(G)
	local b, inner, width = G.b, G.inner, G.width
	local r_out = K.CORE + width
	local T = r_out + WALL
	local D = 2 * T
	local alpha = 2 * math.pi * K.LANDING / K.SEGMENTS
	local half = r_out * math.sin(alpha)
	local found = nil
	-- Inside, its door facing along u into the plan.
	for _, approach in ipairs({ 6, 3 }) do
		local v0 = b[4] - WALL - 0.3 - D
		while not found and v0 >= b[3] + WALL do
			for _, o in ipairs({ -1, 1 }) do
				if found then
					break
				end
				local u0 = b[2] - WALL - 0.3 - D
				local step = -1
				if o == 1 then
					u0, step = b[1] + WALL + 0.3, 1
				end
				while not found and u0 >= b[1] and u0 + D <= b[2] do
					local sq = { u0, u0 + D, v0, v0 + D }
					local lane = { u0 - approach, u0, v0, v0 + D }
					if o == 1 then
						lane = { u0 + D, u0 + D + approach, v0, v0 + D }
					end
					local zone = { math.min(sq[1], lane[1]), math.max(sq[2], lane[2]), v0, v0 + D }
					if shape.fits(zone, inner) and not overlap(zone, G.entry) then
						found = { c = { u0 + T, v0 + T }, o = o, square = sq, clear = { sq, lane }, inside = true }
					end
					u0 += step
				end
			end
			v0 -= 1
		end
		if found then
			break
		end
	end
	-- Outside, against an end of the plan that is flat round its door.
	if not found then
		local n = #G.plan
		for _, approach in ipairs({ 6, 3 }) do
			local cv = b[4] - half - 1
			while not found and cv >= b[3] + half + 1 do
				for _, o in ipairs({ -1, 1 }) do
					if found then
						break
					end
					local edge_u = b[2]
					if o == 1 then
						edge_u = b[1]
					end
					local edge = nil
					for i = 1, n do
						local p, q = G.plan[i], G.plan[i % n + 1]
						local lo, hi = math.min(p[2], q[2]), math.max(p[2], q[2])
						if
							math.abs(p[1] - edge_u) < 0.05
							and math.abs(q[1] - edge_u) < 0.05
							and lo <= cv - half - 0.5
							and hi >= cv + half + 0.5
						then
							edge = i
						end
					end
					local lane = { edge_u - WALL - 0.1 - approach, edge_u - WALL - 0.1, cv - half - 1, cv + half + 1 }
					if o == 1 then
						lane = { edge_u + WALL + 0.1, edge_u + WALL + 0.1 + approach, cv - half - 1, cv + half + 1 }
					end
					if edge and shape.fits(lane, inner) then
						local p, q = G.plan[edge], G.plan[edge % n + 1]
						local len = math.sqrt((q[1] - p[1]) ^ 2 + (q[2] - p[2]) ^ 2)
						local function along(vv)
							return (vv - p[2]) / (q[2] - p[2]) * len
						end
						local a1, a2 = along(cv - half), along(cv + half)
						found = {
							c = { edge_u - o * T, cv },
							o = o,
							clear = { lane },
							edge = edge,
							door = { math.min(a1, a2), math.max(a1, a2) },
						}
					end
				end
				cv -= 1
			end
			if found then
				break
			end
		end
	end
	if not found then
		return nil,
			string.format(
				"the footprint has no room for a helix tower %.0f m square, in a back corner or against a flat end",
				D
			)
	end
	local levels = G.levels
	local c, o = found.c, found.o
	local holes = {}
	if found.inside then
		holes = { found.square }
	end
	local lay = uniform(G, levels, function()
		return holes
	end)
	lay.clear = found.clear
	if found.inside then
		lay.blocks = { found.square }
	else
		lay.tower = { c[1] - T, c[1] + T, c[2] - T, c[2] + T }
	end
	do
		-- The walk: out of the tower's door onto each deck, and round the
		-- lane's middle a turn a storey from one door to the next.
		local N, L = K.SEGMENTS, K.LANDING
		local theta0 = o == 1 and 0 or math.pi
		local middle = K.CORE + width / 2
		local function on_lane(j)
			local k = j // N
			local m = j - k * N
			local y = G.deck(k)
			if m > 2 * L and k < levels then
				y = G.deck(k) + (G.deck(k + 1) - G.deck(k)) * (m - 2 * L) / (N - 2 * L)
			end
			local theta = theta0 + (j - L) * 2 * math.pi / N
			return { c[1] + middle * math.cos(theta), c[2] + middle * math.sin(theta), y }
		end
		for k = 0, levels do
			local out = { c[1] + o * (T + 1), c[2], G.deck(k) }
			lay.paths[#lay.paths + 1] = { points = { out, on_lane(k * N + L) }, kind = "deck" }
			lay.ports[#lay.ports + 1] = out
			if k < levels then
				local turn = {}
				for j = k * N + L, (k + 1) * N + L do
					turn[#turn + 1] = on_lane(j)
				end
				lay.paths[#lay.paths + 1] = { points = turn, kind = "ramp" }
			end
		end
	end
	if found.edge then
		for _, fl in ipairs(lay.floors) do
			fl.gaps = fl.gaps or {}
			local list = fl.gaps[found.edge] or {}
			list[#list + 1] = found.door
			fl.gaps[found.edge] = list
		end
	end
	function lay.draw(d)
		local frame, concrete = G.frame, G.concrete
		local top = G.deck(levels)
		local N, L = K.SEGMENTS, K.LANDING
		-- The door faces o along u: angle theta0 from the centre.
		local theta0 = math.pi
		if o == 1 then
			theta0 = 0
		end
		local function at(r, theta)
			return { c[1] + r * math.cos(theta), c[2] + r * math.sin(theta) }
		end
		local function angle(j)
			return theta0 + (j - L) * 2 * math.pi / N
		end
		local function height(j)
			local k = j // N
			local m = j - k * N
			if m <= 2 * L or k >= levels then
				return G.deck(k)
			end
			return G.deck(k) + (G.deck(k + 1) - G.deck(k)) * (m - 2 * L) / (N - 2 * L)
		end
		local function P(q, y)
			return frame.at(q[1], q[2], y)
		end
		local function T3(q)
			return frame.toward(q[1], q[2], 0)
		end
		-- The lane, its guard wall where it climbs.
		local last = levels * N + 2 * L
		local first = 0
		if found.inside then
			first = 2 * L
		end
		for j = first, last - 1 do
			local t0, t1 = angle(j), angle(j + 1)
			local y0, y1 = height(j), height(j + 1)
			local i0, i1 = at(K.CORE, t0), at(K.CORE, t1)
			local o0, o1 = at(r_out, t0), at(r_out, t1)
			local out = { math.cos((t0 + t1) / 2), math.sin((t0 + t1) / 2) }
			local back = { -out[1], -out[2] }
			d:quad(concrete, { P(i0, y0), P(o0, y0), P(o1, y1), P(i1, y1) }, { 0, 1, 0 })
			d:quad(concrete, { P(i0, y0 - SLAB), P(o0, y0 - SLAB), P(o1, y1 - SLAB), P(i1, y1 - SLAB) }, { 0, -1, 0 })
			d:quad(concrete, { P(o0, y0 - SLAB), P(o1, y1 - SLAB), P(o1, y1), P(o0, y0) }, T3(out))
			d:quad(concrete, { P(i0, y0 - SLAB), P(i1, y1 - SLAB), P(i1, y1), P(i0, y0) }, T3(back))
			if j % N >= 2 * L then
				local g0, g1 = at(r_out - WALL, t0), at(r_out - WALL, t1)
				d:quad(concrete, { P(g0, y0), P(g1, y1), P(g1, y1 + PARAPET), P(g0, y0 + PARAPET) }, T3(back))
				d:quad(concrete, { P(o0, y0), P(o1, y1), P(o1, y1 + PARAPET), P(o0, y0 + PARAPET) }, T3(out))
				d:quad(concrete, { P(g0, y0 + PARAPET), P(o0, y0 + PARAPET), P(o1, y1 + PARAPET), P(g1, y1 + PARAPET) }, { 0, 1, 0 })
			end
		end
		-- The core.
		for j = 0, N - 1 do
			local t0, t1 = angle(j), angle(j + 1)
			local q0, q1 = at(K.CORE, t0), at(K.CORE, t1)
			local mid = { math.cos((t0 + t1) / 2), math.sin((t0 + t1) / 2) }
			d:quad(concrete, { P(q0, G.base), P(q1, G.base), P(q1, top + PARAPET), P(q0, top + PARAPET) }, T3(mid))
			d:triangle(concrete, { P(c, top + PARAPET), P(q0, top + PARAPET), P(q1, top + PARAPET) }, { 0, 1, 0 })
		end
		-- Landings from the lane to the tower's side at every deck.
		local side = c[1] + o * T
		for k = 0, levels do
			if k == 0 and found.inside then
				continue
			end
			local y = G.deck(k)
			for j = 0, 2 * L - 1 do
				local p0, p1 = at(r_out, angle(j)), at(r_out, angle(j + 1))
				local ring = { p0, p1, { side, p1[2] }, { side, p0[2] } }
				local area = 0
				for i = 1, 4 do
					local a, bq = ring[i], ring[i % 4 + 1]
					area += a[1] * bq[2] - bq[1] * a[2]
				end
				if area < 0 then
					ring = { ring[4], ring[3], ring[2], ring[1] }
				end
				S.prism(d, frame, concrete, ring, y - SLAB, y)
			end
		end
		-- The tower's walls, a slot for the door in the side facing the plan.
		local u0, u1, v0, v1 = c[1] - T, c[1] + T, c[2] - T, c[2] + T
		local walls = {
			{ u0, u1, v0, v0 + WALL },
			{ u0, u1, v1 - WALL, v1 },
		}
		local door_side = { u0, u0 + WALL }
		local far_side = { u1 - WALL, u1 }
		if o == 1 then
			door_side, far_side = far_side, door_side
		end
		walls[#walls + 1] = { far_side[1], far_side[2], v0 + WALL, v1 - WALL }
		walls[#walls + 1] = { door_side[1], door_side[2], v0 + WALL, c[2] - half }
		walls[#walls + 1] = { door_side[1], door_side[2], c[2] + half, v1 - WALL }
		for _, r in ipairs(walls) do
			S.block(d, frame, concrete, r, G.base, top + PARAPET)
		end
	end
	return lay
end

M.ORDER = { "straight", "switchback", "split", "helix" }

return M
