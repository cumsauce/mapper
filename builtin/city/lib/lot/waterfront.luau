-- The `waterfront` district of `city_fill`, for blocks beside water: ground of
-- surface `water` on the map (the `river` op's), or terrain under the op's
-- `water_level`. Where the water reaches into the block it is cut off along a
-- straight quay wall; a paved promenade with a railing, bollards, benches,
-- lamps and trees runs along the water side, and low mixed buildings stand
-- behind it. A block with no water near gets the buildings only.
--   require("lot/waterfront").layout(F, ring)    F: the helpers lib/ops/fill passes
--   require("lot/waterfront").side(ring, waters, level)
--       -> { dir, line, inside } or nil: the way to the water, the offset
--          along it where the land ends, and whether the water reaches in
local v = require("vec")
local plan = require("lot/plan")

local M = {}

-- How far past the block to look for water, and the least land to keep.
local LOOK, LEAST = 40, 25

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

function M.layout(F, ring)
	local waters = F.waters()
	local level = F.args.water_level
	local side = M.side(ring, waters, level)
	if not side then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
		return
	end
	local dir = side.dir
	local promenade = plan.range(8, 11)
	local land = plan.clip(ring, dir, side.line, false)
	local inner = plan.clip(land, dir, side.line - promenade, false)
	local walk = plan.clip(land, dir, side.line - promenade, true)
	if #inner < 3 or #walk < 3 then
		F.base(ring, "paving", 0, 0)
		buildings(F, ring)
		return
	end
	-- The water edge of the promenade, run so the water lies to its right.
	local across = v.right(dir)
	local from, to = nil, nil
	local tolerance = if side.inside then 0.3 else 2
	for _, p in walk do
		if v.dot(p, dir) >= side.line - tolerance then
			local t = v.dot(p, across)
			if from == nil or t > v.dot(from, across) then
				from = p
			end
			if to == nil or t < v.dot(to, across) then
				to = p
			end
		end
	end
	local items = {}
	local function put(kind, p, facing)
		if #items < 400 and plan.inside(walk, p) then
			items[#items + 1] = { kind = kind, at = p, facing = plan.degrees(facing) }
		end
	end
	if from and to and v.length(v.sub(to, from)) > 4 then
		local run = v.unit(v.sub(to, from))
		local length = v.length(v.sub(to, from))
		local function at(s, back)
			return v.sub(v.add(from, v.scale(run, s)), v.scale(dir, back))
		end
		if side.inside then
			local middle = at(length / 2, 0)
			local top = F.height(middle) + 0.1
			local water = surface_near(waters, level, middle) or (top - 2)
			local drop = math.clamp(top - water + 1, 1, 15)
			items[#items + 1] = { kind = "quay", at = from, to = to, size = drop }
			items[#items + 1] = { kind = "railing", at = at(0.4, 0.35), to = at(length - 0.4, 0.35) }
			local s = 3.5
			while s < length - 1 do
				put("bollard", at(s, 0.9), dir)
				s += 7
			end
		end
		local s = 6
		while s < length - 2 do
			put("bench", at(s, 3), dir)
			s += 12
		end
		s = 12
		while s < length - 2 do
			put("lamp", at(s, 5.5), dir)
			s += 18
		end
		if promenade > 8.5 then
			s = 9
			while s < length - 2 do
				put("tree", at(s, promenade - 2), run)
				s += 12
			end
		end
	end
	local extra = nil
	if next(items) then
		extra = { items = items }
	end
	F.base(inner, "paving", 0, 0)
	F.add(F.ground(walk, 0.1, "plaza", 0, 0, 0, true, extra), "Promenade", 0)
	buildings(F, inner)
end

return M
