-- The `waterfront` district of `city_fill`, for blocks beside water: ground of
-- surface `water` on the map (the `river` op's), or terrain under the op's
-- `water_level`. Beside water grounds the land is the block less the water
-- grown by 1.5 m (geo.offset, geo.boolean): the quay runs along every side of
-- it that is not the block's edge, so it follows any shore, an inlet or a
-- loop; the promenade is the land within its width of the quay (the water
-- grown again). Under a water level only, the land's edge is sampled across
-- the block (lib/lot/shore) and the promenade is its offset. Quay pieces are
-- mitred at the bends (lib/lot/models); a railing, bollards, benches, lamps
-- and trees run along the promenade, a walk down its middle ends on the
-- block's edge, and low mixed buildings stand behind. A block with no water
-- near gets the buildings only.
--   require("lot/waterfront").layout(F, ring)    F: the helpers lib/ops/fill passes
--   require("lot/waterfront").side(ring, waters, level)
--       -> { dir, line, inside } or nil: the way to the water, the offset
--          along it where the land ends, and whether the water reaches in
local v = require("vec")
local plan = require("lot/plan")
local shore = require("lot/shore")

local M = {}

-- How far past the block to look for water, and the least land to keep.
local LOOK, LEAST = 40, 25
-- Meters the quay may stray from the water's edge as it is simplified.
local TOLERANCE = 0.3
-- Meters the quay keeps back from the water.
local SHORT = 1.5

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
	if v.length(v.sub(mean, centre)) < 1 then
		return nil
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

-- Low mixed buildings round a ring.
local function buildings(F, ring)
	for _, lot in plan.lots(ring, "waterfront") do
		local point, rect = F.frame(lot)
		local footprint = rect(0, lot.width, 0, lot.depth * plan.range(0.75, 1))
		F.building(footprint, plan.facade("waterfront", F.lit), point(lot.width / 2, 0))
	end
end

-- The water's surface height nearest a point.
local function surface_near(waters, level, p)
	if level then
		return level
	end
	local best, y = nil, nil
	for _, w in waters do
		local d, _, q = geo.nearest(w.points, p)
		if best == nil or d < best then
			best, y = d, q[2]
		end
	end
	return y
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

local function length(points)
	local total = 0
	for i = 1, #points - 1 do
		total += v.length(v.sub(points[i + 1], points[i]))
	end
	return total
end

-- The point and direction `s` meters along a polyline.
local function along(points, s)
	for i = 1, #points - 1 do
		local a, b = points[i], points[i + 1]
		local side = v.length(v.sub(b, a))
		if s <= side or i == #points - 1 then
			local d = v.unit(v.sub(b, a))
			return v.add(a, v.scale(d, math.clamp(s, 0, side))), d
		end
		s -= side
	end
	return points[1], { 1, 0 }
end

-- Meters from a plan point to the nearest side of a ring.
local function to_ring(ring, p)
	local best = math.huge
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		local ab = v.sub(b, a)
		local t = math.clamp(v.dot(v.sub(p, a), ab) / math.max(v.dot(ab, ab), 1e-12), 0, 1)
		best = math.min(best, v.length(v.sub(p, v.add(a, v.scale(ab, t)))))
	end
	return best
end

-- The outer rings of a boolean's result (holes left out), largest first.
local function outers(rings)
	local out = {}
	for _, r in rings do
		if geo.area(r) > 1 then
			out[#out + 1] = r
		end
	end
	table.sort(out, function(a, b)
		return geo.area(a) > geo.area(b)
	end)
	return out
end

-- The quay lines: the sides of the land that are not the block's edge, as
-- polylines run with the water on their right.
local function shores(land, ring)
	local n = #land
	local street = {}
	local any = false
	for i = 1, n do
		local mid = v.scale(v.add(land[i], land[i % n + 1]), 0.5)
		street[i] = to_ring(ring, mid) < 0.05
		any = any or street[i]
	end
	local runs, run = {}, nil
	-- Start just after a street side, so a run is never cut in two.
	local first = 1
	if any then
		while not street[first] do
			first += 1
		end
		first = first % n + 1
	end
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
	-- The land lies to the right of a counter-clockwise ring's sides.
	local turn = geo.area(land) > 0
	local out = {}
	for _, r in runs do
		if turn then
			local back = {}
			for k = #r, 1, -1 do
				back[#back + 1] = r[k]
			end
			r = back
		end
		r = shore.simplify(r, 0.1)
		if #r >= 2 and length(r) > 2 then
			out[#out + 1] = r
		end
	end
	return out
end

-- Beside water grounds: the land is the block less the water grown by the
-- quay's 1.5 m (geo.boolean, geo.offset), so the quay follows the water's
-- edge round any bend, an inlet or a loop; the promenade is the land within
-- its width of the quay. False when the water does not reach the block.
local function contour(F, ring, waters, level, promenade)
	local water = {}
	for _, w in waters do
		water[#water + 1] = w.ring
	end
	local quayside = geo.offset(water, SHORT)
	local land = outers(geo.boolean({ ring }, quayside, "difference"))[1]
	if not land then
		return false
	end
	local runs = shores(land, ring)
	if #runs == 0 then
		return false
	end
	local back = geo.offset(water, SHORT + promenade)
	local inner = outers(geo.boolean({ land }, back, "difference"))[1]
	local walks_ = outers(geo.boolean({ land }, back, "intersection"))
	if not inner or math.abs(geo.area(inner)) < 200 or #walks_ == 0 then
		return false
	end
	-- Every item and walk goes on the promenade ground it lies on.
	local grounds = {}
	for k, r in walks_ do
		grounds[k] = { ring = r, items = {}, walks = {} }
	end
	local function ground_of(p)
		for _, g in grounds do
			if geo.inside(p, g.ring) then
				return g
			end
		end
		local best, near = grounds[1], math.huge
		for _, g in grounds do
			local d = to_ring(g.ring, p)
			if d < near then
				best, near = g, d
			end
		end
		return best
	end
	local function put(kind, p, facing)
		for _, g in grounds do
			if #g.items < 400 and geo.inside(p, g.ring) then
				g.items[#g.items + 1] = { kind = kind, at = p, facing = plan.degrees(facing) }
				return
			end
		end
	end
	for _, run in runs do
		-- The quay, its railing and bollards; on the ground beside each piece.
		local rail = offset(run, 0.35)
		for i = 1, #run - 1 do
			local a, b = run[i], run[i + 1]
			if v.length(v.sub(b, a)) > 0.2 then
				local middle = v.scale(v.add(a, b), 0.5)
				local g = ground_of(v.sub(middle, v.scale(v.right(v.unit(v.sub(b, a))), 0.5)))
				local top = F.height(middle) + 0.1
				local water_y = surface_near(waters, level, middle) or (top - 2)
				local drop = math.clamp(top - water_y + 1, 1, 15)
				g.items[#g.items + 1] = { kind = "quay", at = a, to = b, size = drop }
				g.items[#g.items + 1] = { kind = "railing", at = rail[i], to = rail[i + 1] }
			end
		end
		local total = length(run)
		local s = 3.5
		while s < total - 1 do
			local p, d = along(run, s)
			put("bollard", v.sub(p, v.scale(v.right(d), 0.9)), v.right(d))
			s += 7
		end
		-- Benches, lamps and trees in rows square to the quay.
		local function at(s, by)
			return along(shore.offset(run, by), s)
		end
		s = 6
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
		-- A walk down the promenade's middle, its ends on the block's edge.
		local middle = shore.within(shore.offset(run, promenade / 2), ring)
		if middle then
			local g = ground_of(middle[math.max(1, #middle // 2)])
			g.walks[#g.walks + 1] = { points = middle, width = math.max(promenade - 5, 3), kind = "promenade" }
		end
	end
	F.base(inner, "paving", 0, 0)
	for _, g in grounds do
		local extra = { items = if next(g.items) then g.items else nil, walks = if next(g.walks) then g.walks else nil }
		F.add(F.ground(g.ring, 0.1, "plaza", 0, 0, 0, true, extra), "Promenade", 0)
	end
	buildings(F, inner)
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
	-- Square to the block's side facing the water when nearly so: the
	-- sampled way to the water is a little off, and the quay should end on
	-- the side streets, not in a sliver at a corner.
	local dir = side.dir
	local centre, best = plan.middle(ring), math.cos(math.rad(15))
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		if v.length(v.sub(b, a)) >= 10 then
			local n = v.right(v.unit(v.sub(b, a)))
			if v.dot(n, v.sub(v.scale(v.add(a, b), 0.5), centre)) < 0 then
				n = v.scale(n, -1)
			end
			if v.dot(n, side.dir) > best then
				best, dir = v.dot(n, side.dir), n
			end
		end
	end
	local promenade = plan.range(8, 11)
	if #waters > 0 and contour(F, ring, waters, level, promenade) then
		return
	end
	-- Under a water level only: the land's edge sampled across the block,
	-- following the water where it reaches in.
	local function is_wet(p)
		return wet(p, waters, level)
	end
	local least = math.max(LEAST * 0.6, promenade + 4)
	local edge = shore.simplify(shore.edge(ring, dir, is_wet, LOOK, least), TOLERANCE)
	if #edge < 2 then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
		return
	end
	local land = shore.clip(ring, dir, edge, 0, false)
	-- The land's edge on the plan, and the promenade's back: that line moved
	-- square to each piece by the promenade's width: round at sharp outer
	-- bends, trimmed where the offsets of an inner bend cross.
	local line = {}
	for i, e in edge do
		line[i] = shore.plan(dir, { e[1], e[2] })
	end
	local back = shore.as_edge(dir, shore.offset(line, promenade))
	local inner = shore.clip(land, dir, back, 0, false)
	local walk = shore.clip(land, dir, back, 0, true)
	if #edge < 2 or #back < 2 or #inner < 3 or #walk < 3 then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
		return
	end
	local items = {}
	local function put(kind, p, facing)
		if #items < 400 and plan.inside(walk, p) then
			items[#items + 1] = { kind = kind, at = p, facing = plan.degrees(facing) }
		end
	end
	-- Quay walls where the water reaches in, run with the water on their
	-- right, a railing just behind and bollards along them.
	for _, run in shore.runs(dir, edge) do
		local rail = offset(run, 0.35)
		for i = 1, #run - 1 do
			local a, b = run[i], run[i + 1]
			if v.length(v.sub(b, a)) > 0.2 then
				local middle = v.scale(v.add(a, b), 0.5)
				local top = F.height(middle) + 0.1
				local water = surface_near(waters, level, middle) or (top - 2)
				local drop = math.clamp(top - water + 1, 1, 15)
				items[#items + 1] = { kind = "quay", at = a, to = b, size = drop }
				items[#items + 1] = { kind = "railing", at = rail[i], to = rail[i + 1] }
			end
		end
		local total = length(run)
		local s = 3.5
		while s < total - 1 do
			local p, d = along(run, s)
			put("bollard", v.sub(p, v.scale(v.right(d), 0.9)), v.right(d))
			s += 7
		end
	end
	-- Benches, lamps and trees along the whole promenade, facing the water,
	-- each row square to the quay.
	local total = length(line)
	local function at(s, back)
		return along(shore.offset(line, back), s)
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
	-- People walk down the promenade's middle, from one side street to the
	-- other: its ends lie on the block's edge.
	local middle = shore.within(shore.offset(line, promenade / 2), ring)
	local walks = if middle then { { points = middle, width = math.max(promenade - 5, 3), kind = "promenade" } } else nil
	F.base(inner, "paving", 0, 0)
	F.add(F.ground(walk, 0.1, "plaza", 0, 0, 0, true, { items = if next(items) then items else nil, walks = walks }), "Promenade", 0)
	buildings(F, inner)
end

return M
