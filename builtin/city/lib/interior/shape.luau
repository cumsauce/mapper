-- Plan geometry of an interior on any footprint, in [u, v] meters: the solid
-- stretches of walls and their parts inside an outline, whether a rectangle
-- fits, how far a line runs inside, and floor pieces around openings.
local v = require("@std/vec")
local C = require("interior/consts")
local M = {}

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

-- The pieces of the segment from `a` to `b` inside `ring`, as {a, b} pairs.
function M.clip(a, b, ring)
	local d = v.sub(b, a)
	local total = v.length(d)
	local ts = { 0, 1 }
	local n = #ring
	for i = 1, n do
		local p, q = ring[i], ring[i % n + 1]
		local e = v.sub(q, p)
		local den = v.cross(d, e)
		if math.abs(den) > 1e-9 then
			local w = v.sub(p, a)
			local t = v.cross(w, e) / den
			local s = v.cross(w, d) / den
			if t > 0 and t < 1 and s >= 0 and s <= 1 then
				ts[#ts + 1] = t
			end
		end
	end
	table.sort(ts)
	local function at(t)
		if t <= 0 then
			return a
		elseif t >= 1 then
			return b
		end
		return v.add(a, v.scale(d, t))
	end
	local out = {}
	for i = 1, #ts - 1 do
		local t0, t1 = ts[i], ts[i + 1]
		if (t1 - t0) * total > 0.02 and geo.inside(at((t0 + t1) / 2), ring) then
			out[#out + 1] = { at(t0), at(t1) }
		end
	end
	return out
end

-- The solid stretches of one wall on a floor: clipped to the floor's
-- outline unless the floor is the plain rectangle of its frame.
function M.wall_spans(wall, fl)
	local spans = M.solid(wall)
	if fl == nil or fl.simple then
		return spans
	end
	local out = {}
	for _, s in ipairs(spans) do
		for _, piece in ipairs(M.clip(s[1], s[2], fl.ring)) do
			out[#out + 1] = piece
		end
	end
	return out
end

-- The solid stretches of every wall of a plan on a floor.
function M.spans(plan, fl)
	local out = {}
	for _, w in ipairs(plan.walls or {}) do
		for _, s in ipairs(M.wall_spans(w, fl)) do
			out[#out + 1] = s
		end
	end
	return out
end

-- Whether the rectangle {u0, u1, v0, v1} lies inside `ring`.
function M.fits(r, ring)
	local mu, mv = (r[1] + r[2]) / 2, (r[3] + r[4]) / 2
	local points = {
		{ r[1], r[3] },
		{ r[2], r[3] },
		{ r[2], r[4] },
		{ r[1], r[4] },
		{ mu, r[3] },
		{ r[2], mv },
		{ mu, r[4] },
		{ r[1], mv },
	}
	for _, p in ipairs(points) do
		if not geo.inside(p, ring) then
			return false
		end
	end
	for _, p in ipairs(ring) do
		if p[1] > r[1] + 1e-6 and p[1] < r[2] - 1e-6 and p[2] > r[3] + 1e-6 and p[2] < r[4] - 1e-6 then
			return false
		end
	end
	return true
end

-- Where the line u = `x` first leaves `ring` going up v from `from`, or nil
-- when `from` is outside.
function M.reach(ring, x, from)
	if not geo.inside({ x, from }, ring) then
		return nil
	end
	local best = math.huge
	local n = #ring
	for i = 1, n do
		local p, q = ring[i], ring[i % n + 1]
		if (p[1] <= x and q[1] > x) or (q[1] <= x and p[1] > x) then
			local y = p[2] + (q[2] - p[2]) * (x - p[1]) / (q[1] - p[1])
			if y > from then
				best = math.min(best, y)
			end
		end
	end
	if best == math.huge then
		return nil
	end
	return best
end

-- The bounding rectangle {u0, u1, v0, v1} of a ring.
function M.bounds(ring)
	local r = { math.huge, -math.huge, math.huge, -math.huge }
	for _, p in ipairs(ring) do
		r[1], r[2] = math.min(r[1], p[1]), math.max(r[2], p[1])
		r[3], r[4] = math.min(r[3], p[2]), math.max(r[4], p[2])
	end
	return r
end

-- A point of the rectangle {u0, u1, v0, v1} inside `ring`: its middle if
-- that is inside, else the first of a grid over it; nil if none is.
function M.spot(r, ring)
	local middle = { (r[1] + r[2]) / 2, (r[3] + r[4]) / 2 }
	if geo.inside(middle, ring) then
		return middle
	end
	for j = 1, 5 do
		for i = 1, 5 do
			local p = { r[1] + (r[2] - r[1]) * i / 6, r[3] + (r[4] - r[3]) * j / 6 }
			if geo.inside(p, ring) then
				return p
			end
		end
	end
	return nil
end

-- The area of `ring` (wound with positive area) less the axis-aligned
-- rectangles `holes` ({u0, u1, v0, v1}, standing inside it), as convex
-- four-cornered pieces wound the same way: the ring is cut into strips at
-- every corner and hole side, and each strip into trapezoids between the
-- edges that cross it.
function M.pieces(ring, holes)
	local xs = {}
	for _, p in ipairs(ring) do
		xs[#xs + 1] = p[1]
	end
	for _, h in ipairs(holes) do
		xs[#xs + 1] = h[1]
		xs[#xs + 1] = h[2]
	end
	table.sort(xs)
	local out = {}
	local n = #ring
	for i = 1, #xs - 1 do
		local x0, x1 = xs[i], xs[i + 1]
		if x1 - x0 < 1e-4 then
			continue
		end
		local xm = (x0 + x1) / 2
		local cuts = {}
		for k = 1, n do
			local p, q = ring[k], ring[k % n + 1]
			if (p[1] - xm) * (q[1] - xm) < 0 then
				local function y(x)
					return p[2] + (q[2] - p[2]) * (x - p[1]) / (q[1] - p[1])
				end
				cuts[#cuts + 1] = { m = y(xm), y0 = y(x0), y1 = y(x1) }
			end
		end
		table.sort(cuts, function(a, b)
			return a.m < b.m
		end)
		local bands = {}
		for _, h in ipairs(holes) do
			if h[1] <= xm and h[2] >= xm then
				bands[#bands + 1] = { h[3], h[4] }
			end
		end
		table.sort(bands, function(a, b)
			return a[1] < b[1]
		end)
		local function emit(b0, b1, t0, t1)
			t0, t1 = math.max(t0, b0), math.max(t1, b1)
			if (t0 - b0) + (t1 - b1) > 0.01 then
				out[#out + 1] = { { x0, b0 }, { x1, b1 }, { x1, t1 }, { x0, t0 } }
			end
		end
		for k = 1, #cuts - 1, 2 do
			local lo, hi = cuts[k], cuts[k + 1]
			local b0, b1 = lo.y0, lo.y1
			for _, band in ipairs(bands) do
				if band[2] <= math.min(b0, b1) or band[1] >= math.max(hi.y0, hi.y1) then
					continue
				end
				emit(b0, b1, math.min(band[1], hi.y0), math.min(band[1], hi.y1))
				b0, b1 = math.max(b0, band[2]), math.max(b1, band[2])
			end
			emit(b0, b1, hi.y0, hi.y1)
		end
	end
	return out
end

return M
