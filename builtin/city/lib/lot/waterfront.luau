-- The `waterfront` district of `city_fill`, for blocks beside water: ground of
-- surface `water` on the map (the `river` op's), or terrain under the op's
-- `water_level`. Where the water reaches into the block it is cut off along a
-- quay wall that follows the water's edge 1.5 m back (lib/lot/shore, simplified
-- to within 0.3 m), its pieces mitred at the bends (lib/lot/models); a paved
-- promenade of even width (its back the quay line moved square to each
-- piece) with a railing, bollards, benches, lamps and trees runs along the
-- water side, a walk down its middle, and low mixed buildings stand behind. A block with no water near
-- gets the buildings only.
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
	-- The land's edge, following the water where it reaches into the block.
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
