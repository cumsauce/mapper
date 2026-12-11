-- The `waterfront` district of `city_fill`, for blocks beside water: ground of
-- surface `water` on the map (the `river` op's), or terrain under the op's
-- `water_level` (terrain.contour). The land is the block less the water
-- grown by 1.5 m (geo.offset, geo.boolean): a quay runs along every side of
-- it that is not the block's edge, so it follows any shore, an inlet, a loop
-- or a pond inside the block (the grounds then have `holes`); the promenade
-- is the land within its width of the quay (the water grown again). Water
-- that stays off the block gets a promenade along the side facing it and no
-- quay. Quay pieces are mitred at the bends (lib/lot/models); a railing,
-- bollards, benches, lamps and trees run along the promenade, a walk down
-- its middle ends on the block's edge, and low mixed buildings stand behind.
-- A block with no water near gets the buildings only.
--
-- Each shore meets the water in a style: `quay` (the wall, railing and
-- bollards), `beach` (a sand ground shelving from the promenade's edge to
-- a meter and a half under the water, so the waterline is soft) or
-- `natural` (a grass bank shelving to just under it, no wall). The fill's
-- `shore` sets it (default quay); a water ground's own `shore` wins along
-- it. A shelf is a ground of its own, its outline's heights sloping; over a
-- terrain the terrain is graded to it (terrain.level) and then sunk under
-- it with the rest. With `jetties` (meters apart) wooden jetties reach out
-- from the shore on piles (the `jetty` kind), `jetty_length` long; with
-- `marina` longer, with finger piers both sides. Their walks go in the
-- promenade's `walks`: a footpath from the promenade's middle to the
-- jetty's root, the deck and the fingers, their points over the water at
-- the deck's height (the walk's `deck`).
--   require("lot/waterfront").layout(F, ring)    F: the helpers lib/ops/fill passes
--   require("lot/waterfront").side(ring, waters, level)
--       -> { dir, line, inside } or nil: the way to the water, the offset
--          along it where the land ends, and whether the water reaches in
local v = require("vec")
local plan = require("lot/plan")
local spacing = require("spacing")
local shore = require("lot/shore")
local net = require("ops/net")
local landing = require("lot/landing")

local M = {}

-- How far past the block to look for water, and the least land to keep.
local LOOK, LEAST = 40, 25
-- Meters the quay may stray from the water's edge as it is simplified.
local TOLERANCE = 0.1
-- Meters the quay keeps back from the water.
local SHORT = shore.SHORT
local function wet(p, waters, level)
	for _, w in waters do
		if geo.inside(p, w.ring) then
			return true
		end
	end
	if level then
		local g = terrain.ground(p[1], p[2])
		if g and g < level then
			return true
		end
	end
	return false
end

function M.side(ring, waters, level)
	if #waters == 0 and level == nil then
		return nil
	end
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	lo = v.sub(lo, { LOOK, LOOK })
	hi = v.add(hi, { LOOK, LOOK })
	local step = math.max(3, math.max(hi[1] - lo[1], hi[2] - lo[2]) / 60)
	local found = {}
	local x = lo[1]
	while x <= hi[1] do
		local z = lo[2]
		while z <= hi[2] do
			if wet({ x, z }, waters, level) then
				found[#found + 1] = { x, z }
			end
			z += step
		end
		x += step
	end
	if #found == 0 then
		return nil
	end
	local centre = plan.middle(ring)
	local mean = plan.middle(found)
	local within = true
	for _, p in found do
		if not geo.inside(p, ring) then
			within = false
			break
		end
	end
	if within or v.length(v.sub(mean, centre)) < 1 then
		-- Water wholly inside the block, wherever it sits (a pond), or all
		-- round the middle (the block an island).
		return { dir = { 0, 1 }, line = 0, inside = true }
	end
	local dir = v.unit(v.sub(mean, centre))
	local reach, first = math.huge, nil
	for _, p in found do
		if v.dot(p, dir) < reach then
			reach, first = v.dot(p, dir), p
		end
	end
	-- The samples are coarse: step back toward the land while still wet.
	local back = 0.25
	while back <= step * 1.5 and wet(v.sub(first, v.scale(dir, back)), waters, level) do
		reach = v.dot(first, dir) - back
		back += 0.25
	end
	local low, high = math.huge, -math.huge
	for _, p in ring do
		low = math.min(low, v.dot(p, dir))
		high = math.max(high, v.dot(p, dir))
	end
	local line = math.min(reach - 1.5, high)
	if line - low < LEAST then
		return nil
	end
	return { dir = dir, line = line, inside = line < high - 0.5 }
end

-- Low mixed buildings round a ring, clear of its holes.
local function buildings(F, ring, holes)
	local blocked = {}
	for _, h in holes or {} do
		local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
		for _, p in h do
			lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
			hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
		end
		blocked[#blocked + 1] = { lo, { hi[1], lo[2] }, hi, { lo[1], hi[2] } }
	end
	for _, lot in plan.lots(ring, "waterfront", blocked, F.height) do
		local point, rect = F.frame(lot)
		local footprint = rect(0, lot.width, 0, lot.depth * plan.range(0.75, 1))
		F.building(footprint, plan.facade("waterfront", F.lit), point(lot.width / 2, 0))
	end
end

-- A polyline moved `back` meters to its left (away from the water on its
-- right), mitred at the bends, a point for each of its points: for the
-- railing just behind the quay. The promenade uses shore.offset.
local function offset(points, back)
	local out = {}
	for i, p in points do
		local before = if i > 1 then v.right(v.unit(v.sub(p, points[i - 1]))) else nil
		local after = if i < #points then v.right(v.unit(v.sub(points[i + 1], p))) else nil
		local n = v.unit(v.add(before or after, after or before))
		local c = math.max(v.dot(n, after or before), 0.5)
		out[i] = v.sub(p, v.scale(n, back / c))
	end
	return out
end

-- A boolean's result as pieces {outer, holes}, largest first: each clockwise
-- ring is a hole of the outer ring it lies in.
local function pieces(rings)
	local out, holes = {}, {}
	for _, r in rings do
		local a = geo.area(r)
		if a > 1 then
			out[#out + 1] = { outer = r, holes = {}, area = a }
		elseif a < -1 then
			holes[#holes + 1] = r
		end
	end
	table.sort(out, function(a, b)
		return a.area > b.area
	end)
	for _, h in holes do
		for _, piece in out do
			if geo.inside(h[1], piece.outer) then
				table.insert(piece.holes, h)
				break
			end
		end
	end
	return out
end

-- The shore lines of a piece of land: the sides of its outline and holes
-- that are not the block's edge, as polylines with the water on their right.
local function shores(piece, ring)
	local out = {}
	local rings_ = { piece.outer }
	for _, h in piece.holes do
		rings_[#rings_ + 1] = h
	end
	for _, land in rings_ do
		local n = #land
		local street = {}
		local any = false
		for i = 1, n do
			local mid = v.scale(v.add(land[i], land[i % n + 1]), 0.5)
			street[i] = shore.to_ring(ring, mid) < 0.05
			any = any or street[i]
		end
		-- Start just after a street side, so a run is never cut in two.
		local first = 1
		if any then
			while not street[first] do
				first += 1
			end
			first = first % n + 1
		end
		local runs, run = {}, nil
		for k = 0, n - 1 do
			local i = (first - 1 + k) % n + 1
			if street[i] then
				run = nil
			else
				if run == nil then
					run = { land[i] }
					runs[#runs + 1] = run
				end
				run[#run + 1] = land[i % n + 1]
			end
		end
		-- Outlines run counter-clockwise and holes clockwise, the land on
		-- their right (vec.right): turn them round.
		for _, r in runs do
			local back = {}
			for k = #r, 1, -1 do
				back[#back + 1] = r[k]
			end
			if not any then
				-- A closed shore (a pond): simplified in two halves, as a
				-- line that ends where it starts has no chord to measure from.
				local half = #back // 2 + 1
				local a = shore.simplify(table.move(back, 1, half, 1, {}), TOLERANCE)
				local b = shore.simplify(table.move(back, half, #back, 1, {}), TOLERANCE)
				for k = 2, #b do
					a[#a + 1] = b[k]
				end
				back = a
			else
				back = shore.simplify(back, TOLERANCE)
			end
			if #back >= 2 and shore.length(back) > 2 then
				out[#out + 1] = back
			end
		end
	end
	return out
end

-- The water near the block as plan rings: water grounds, and where a
-- terrain lies under the water level.

local function water_rings(ring, waters, level)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	lo, hi = v.sub(lo, { LOOK, LOOK }), v.add(hi, { LOOK, LOOK })
	local area = { { lo, { hi[1], lo[2] }, hi, { lo[1], hi[2] } } }
	local out = {}
	for _, w in waters do
		-- Counter-clockwise, so an island (clockwise) cuts it.
		out[#out + 1] = if geo.area(w.ring) < 0 then shore.reversed(w.ring) else w.ring
	end
	if level then
		for _, t in map.list("terrain") do
			-- Lakes run counter-clockwise and the islands in them clockwise:
			-- filled by winding, the islands stay land.
			for _, r in terrain.contour(t.id, level, area) do
				out[#out + 1] = r
			end
		end
	end
	local all = geo.boolean(out, {}, "union")
	-- Water rings, and the islands in them as clockwise holes.
	return geo.boolean(all, area, "intersection")
end

-- Meters between the block and the water: 0 where they overlap.
local function gap(ring, water)
	local best = math.huge
	for _, w in water do
		-- An island is land.
		if geo.area(w) <= 0 then
			continue
		end
		for _, p in ring do
			if geo.inside(p, w) then
				return 0
			end
			best = math.min(best, shore.to_ring(w, p))
		end
		for _, p in w do
			if geo.inside(p, ring) then
				return 0
			end
			best = math.min(best, shore.to_ring(ring, p))
		end
	end
	return best
end

-- Lays the block out round the water; false when there is too little land.
local function round_water(F, ring, water, waters, level, promenade)
	-- Water off the block: the promenade's shore is the block's side facing
	-- it, and there is no quay.
	local apart = gap(ring, water)
	local reaches = apart < SHORT
	local grow = if reaches then SHORT else apart + 0.05
	local quayside = geo.offset(water, grow)
	-- The block's land, largest first; islands are the smaller pieces, with
	-- a quay and promenade round them but no buildings.
	local lands = pieces(geo.boolean({ ring }, quayside, "difference"))
	local land = lands[1]
	if not land then
		return false
	end
	local styled = landing.styled()
	local default = F.args.shore or "quay"
	local grades = {}
	local runs = {}
	for _, piece in lands do
		for _, run in shores(piece, ring) do
			runs[#runs + 1] = run
		end
	end
	if #runs == 0 then
		return false
	end
	local back = geo.offset(water, grow + promenade)
	local inner = pieces(geo.boolean({ land.outer }, back, "difference"))[1]
	if not inner or inner.area < 200 then
		return false
	end
	local outers = {}
	for _, piece in lands do
		outers[#outers + 1] = piece.outer
	end
	local strip = geo.boolean(outers, back, "intersection")
	if reaches then
		strip = geo.boolean(strip, quayside, "difference")
	end
	local grounds = {}
	for _, piece in pieces(strip) do
		grounds[#grounds + 1] = { piece = piece, items = {}, walks = {} }
	end
	if #grounds == 0 then
		return false
	end
	local function holds(g, p)
		if not geo.inside(p, g.piece.outer) then
			return false
		end
		for _, h in g.piece.holes do
			if geo.inside(p, h) then
				return false
			end
		end
		return true
	end
	local function ground_of(p)
		for _, g in grounds do
			if holds(g, p) then
				return g
			end
		end
		local best, near = grounds[1], math.huge
		for _, g in grounds do
			local d = shore.to_ring(g.piece.outer, p)
			for _, h in g.piece.holes do
				d = math.min(d, shore.to_ring(h, p))
			end
			if d < near then
				best, near = g, d
			end
		end
		return best
	end
	local room = spacing.new()
	local function put(kind, p, facing)
		if not room.keep(kind, p) then
			return
		end
		for _, g in grounds do
			if #g.items < 400 and holds(g, p) then
				g.items[#g.items + 1] = { kind = kind, at = p, facing = plan.degrees(facing) }
				return
			end
		end
	end
	for _, run in runs do
		local total = shore.length(run)
		local style = if reaches then landing.style_of(run, styled, default) else "quay"
		if reaches and landing.SHELF[style] then
			landing.shelf(F, ring, run, style, waters, level, grades, water, quayside)
		elseif reaches then
			-- The quay, its railing and bollards, on the ground beside each piece.
			local rail = offset(run, 0.35)
			for i = 1, #run - 1 do
				local a, b = run[i], run[i + 1]
				if v.length(v.sub(b, a)) > 0.2 then
					local middle = v.scale(v.add(a, b), 0.5)
					local g = ground_of(v.sub(middle, v.scale(v.right(v.unit(v.sub(b, a))), 0.5)))
					local top = F.height(middle) + 0.1
					local water_y = shore.surface_near(waters, level, middle) or (top - 2)
					local drop = math.clamp(top - water_y + 1, 1, 15)
					g.items[#g.items + 1] = { kind = "quay", at = a, to = b, size = drop }
					g.items[#g.items + 1] = { kind = "railing", at = rail[i], to = rail[i + 1] }
				end
			end
			local s = 3.5
			while s < total - 1 do
				local p, d = shore.along(run, s)
				put("bollard", v.sub(p, v.scale(v.right(d), 0.9)), v.right(d))
				s += 7
			end
		end
		-- Benches, lamps and trees in rows square to the quay.
		local function at(s, by)
			return shore.along(shore.offset(run, by), s)
		end
		local s = 6
		while s < total - 2 do
			local p, d = at(s, 3)
			put("bench", p, v.right(d))
			s += 12
		end
		s = 12
		while s < total - 2 do
			local p, d = at(s, 5.5)
			put("lamp", p, v.right(d))
			s += 18
		end
		if promenade > 8.5 then
			s = 9
			while s < total - 2 do
				local p, d = at(s, promenade - 2)
				put("tree", p, d)
				s += 12
			end
		end
		-- A walk down the promenade's middle: its ends on the block's edge,
		-- or round a pond, closed on itself.
		local closed = v.length(v.sub(run[1], run[#run])) < 0.01
		local middle
		if closed then
			-- Started and ended mid-side, so both ends are offset square to
			-- the same side and meet.
			local m = v.scale(v.add(run[1], run[2]), 0.5)
			local path = { m }
			for k = 2, #run do
				path[#path + 1] = run[k]
			end
			path[#path + 1] = m
			middle = shore.offset(path, promenade / 2)
			if middle and #middle >= 2 then
				middle[#middle] = middle[1]
			end
		else
			middle = shore.within(shore.offset(run, promenade / 2), ring)
		end
		local g = nil
		if middle and #middle >= 2 then
			g = ground_of(middle[math.max(1, #middle // 2)])
			g.walks[#g.walks + 1] = { points = middle, width = math.max(promenade - 5, 3), kind = "promenade" }
		else
			middle = nil
		end
		if reaches and (F.args.jetties or 0) > 0 then
			local p, d = shore.along(run, total / 2)
			landing.jetties(F, ring, run, water, waters, level, g or ground_of(v.sub(p, v.scale(v.right(d), 1))), middle)
		end
	end
	if #grades > 0 and F.land and map.has(F.land) then
		terrain.level(F.land, { margin = 2, pieces = grades, clear = 60, tunnel = 60 })
	end
	F.base(inner.outer, "paving", 0, 0, { holes = net.list(inner.holes) })
	for _, g in grounds do
		local extra = {
			items = if next(g.items) then g.items else nil,
			walks = if next(g.walks) then g.walks else nil,
			holes = net.list(g.piece.holes),
		}
		F.add(F.ground(g.piece.outer, 0.1, "plaza", 0, 0, 0, true, extra), "Promenade", 0)
	end
	buildings(F, inner.outer, inner.holes)
	return true
end

function M.layout(F, ring)
	local waters = F.waters()
	local level = F.args.water_level
	local side = M.side(ring, waters, level)
	if not side then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
		return
	end
	local promenade = plan.range(8, 11)
	local water = water_rings(ring, waters, level)
	if #water == 0 or not round_water(F, ring, water, waters, level, promenade) then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
	end
end

return M
