-- Buildings round one: their footprints, which give way where two
-- overlap, and whether a point lies on or inside another's outline.
local v = require("@std/vec")

-- How near another building's outline a wall is to stand against it: two
-- cornices' overhangs and a little, so trims in a narrow gap never meet.
local TOUCH = 0.3

local M = {}
M.TOUCH = TOUCH

-- Every visible building's footprint in the world with its bounds, for
-- finding where buildings touch.
function M.footprints(buildings)
	local out = {}
	for _, e in ipairs(buildings) do
		if e.hidden or type(e.kind.footprint) ~= "table" then
			continue
		end
		local ring = {}
		local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
		for i, p in ipairs(e.kind.footprint) do
			local q = geo.transform({ p[1], 0, p[2] }, e.transform)
			ring[i] = { q[1], q[3] }
			lo = { math.min(lo[1], q[1]), math.min(lo[2], q[3]) }
			hi = { math.max(hi[1], q[1]), math.max(hi[2], q[3]) }
		end
		out[#out + 1] = { id = e.id, ring = ring, lo = lo, hi = hi }
	end
	return out
end

-- The footprints of the buildings round `e` (its own among them).
function M.neighbours(ctx, e)
	local mine = M.footprints({ e })[1]
	if not mine then
		return {}
	end
	local pad = 1
	return M.footprints(
		ctx.near("building", { mine.lo[1] - pad, mine.lo[2] - pad, mine.hi[1] + pad, mine.hi[2] + pad })
	)
end

-- `ring` less where it overlaps the footprint of a neighbour in `others`
-- with an earlier ID, so of two lots that overlap a little (a lot splitter's
-- rounding) exactly one gives way and no floor, roof or wall is drawn twice.
-- A ring that would lose more than a tenth, or split in two, is kept as it is.
function M.yield(ring, id, others)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	local cut = {}
	for _, o in others or {} do
		if o.id < id and o.lo[1] < hi[1] and o.hi[1] > lo[1] and o.lo[2] < hi[2] and o.hi[2] > lo[2] then
			cut[#cut + 1] = o.ring
		end
	end
	if #cut == 0 then
		return ring
	end
	local left = geo.boolean({ ring }, cut, "difference")
	local whole = geo.area(ring)
	-- Slivers (a corner a millimetre over a slanted neighbour) are dropped;
	-- two real pieces mean the lot is split, which it keeps whole.
	local pieces = {}
	for _, piece in left do
		if math.abs(geo.area(piece)) > whole * 0.01 then
			pieces[#pieces + 1] = piece
		end
	end
	if #pieces ~= 1 then
		return ring
	end
	local kept = pieces[1]
	if geo.area(kept) < 0 then
		local flipped = {}
		for i = #kept, 1, -1 do
			flipped[#flipped + 1] = kept[i]
		end
		kept = flipped
	end
	local area = geo.area(kept)
	if area < whole * 0.9 or whole - area < 1e-4 then
		return ring
	end
	return kept
end

-- Whether `p` lies on the outline of a footprint in `others` but `id`'s:
-- a corner where a neighbour's wall carries on.
function M.touches(others, id, p)
	for _, o in ipairs(others or {}) do
		if o.id == id
			or p[1] < o.lo[1] - TOUCH
			or p[1] > o.hi[1] + TOUCH
			or p[2] < o.lo[2] - TOUCH
			or p[2] > o.hi[2] + TOUCH
		then
			continue
		end
		local r = o.ring
		for i = 1, #r do
			local a, b = r[i], r[i % #r + 1]
			local ab = v.sub(b, a)
			local t = math.clamp(v.dot(v.sub(p, a), ab) / math.max(v.dot(ab, ab), 1e-12), 0, 1)
			if v.length(v.sub(p, v.add(a, v.scale(ab, t)))) < TOUCH then
				return true
			end
		end
	end
	return false
end

-- Whether plan point `p` lies inside a footprint in `others` but `id`'s.
function M.within(others, id, p)
	for _, o in ipairs(others or {}) do
		if o.id ~= id and p[1] >= o.lo[1] and p[1] <= o.hi[1] and p[2] >= o.lo[2] and p[2] <= o.hi[2] and geo.inside(p, o.ring) then
			return true
		end
	end
	return false
end

-- The kind's `grade` (the ground's height over the floor at each footprint
-- corner) as the ground's world height at a plan point, weighted by
-- inverse squared distance to the corners; nil without one.
function M.ground_line(e, base)
	local grade, footprint = e.kind.grade, e.kind.footprint
	if type(grade) ~= "table" or #grade ~= #footprint then
		return nil
	end
	local corners = {}
	for i, p in ipairs(footprint) do
		local q = geo.transform({ p[1], 0, p[2] }, e.transform)
		corners[i] = { q[1], q[3], base + (tonumber(grade[i]) or 0) }
	end
	return function(p)
		local sum, weight = 0, 0
		for _, c in ipairs(corners) do
			local d2 = (c[1] - p[1]) ^ 2 + (c[2] - p[2]) ^ 2
			if d2 < 1e-6 then
				return c[3]
			end
			sum += c[3] / d2
			weight += 1 / d2
		end
		return sum / weight
	end
end

return M
