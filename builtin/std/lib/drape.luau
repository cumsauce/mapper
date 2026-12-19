-- Draped ground: a surface that lies `lift` meters over the terrain inside an
-- outline and eases over `ease` meters to the outline's own heights at its
-- edges, so it meets the street it is cut from. Where there is no terrain it
-- is the flat surface the outline spans. Used by the `ground` generator to
-- mesh it and by `city_fill` to seat buildings on it.
--
--   local drape = require("drape")
--   drape.edge(ring, heights, p) -> h, gap   the outline's height nearest p, and how far
--   drape.spanned(ring, heights, p) -> number
--                                 a surface spanned from every edge's heights,
--                                 exactly the outline's along it (undraped grounds)
--   drape.height(ring, heights, lift, ease, p, flat) -> number
--                                 the draped height at p; `flat` (or the edge) off the terrain
--   drape.heights(ring, heights, lift, ease, points) -> {number}
--                                 the draped height at each of many points, in one go
--   drape.indexed(pieces) -> points, indices
--                                 triangles as each point once and three indices a
--                                 triangle, as `terrain.mesh` gives and `Draw:mesh` takes
--   drape.pieces(ring, cell, holes) -> {{Vec2}}
--                                 triangles filling a ring less its holes, cut at a
--                                 world grid of `cell` meters (generators only)
local M = {}

function M.edge(ring, heights, p)
	local n = #ring
	local best, h = nil, heights[1]
	for i = 1, n do
		local j = i % n + 1
		local a, b = ring[i], ring[j]
		local dx, dz = b[1] - a[1], b[2] - a[2]
		local len2 = dx * dx + dz * dz
		local t = 0
		if len2 > 1e-12 then
			t = math.clamp(((p[1] - a[1]) * dx + (p[2] - a[2]) * dz) / len2, 0, 1)
		end
		local ex, ez = a[1] + dx * t - p[1], a[2] + dz * t - p[2]
		local gap = math.sqrt(ex * ex + ez * ez)
		if best == nil or gap < best then
			best = gap
			h = heights[i] + (heights[j] - heights[i]) * t
		end
	end
	return h, best or 0
end

-- Each edge's height nearest p, weighted by the inverse square of how far
-- it is: smooth inside, and the outline's own height on it, so a ground
-- whose outline follows the street's rises and falls with it.
function M.spanned(ring, heights, p)
	local n = #ring
	local sum, weight = 0, 0
	for i = 1, n do
		local j = i % n + 1
		local a, b = ring[i], ring[j]
		local dx, dz = b[1] - a[1], b[2] - a[2]
		local len2 = dx * dx + dz * dz
		local t = 0
		if len2 > 1e-12 then
			t = math.clamp(((p[1] - a[1]) * dx + (p[2] - a[2]) * dz) / len2, 0, 1)
		end
		local ex, ez = a[1] + dx * t - p[1], a[2] + dz * t - p[2]
		local gap2 = ex * ex + ez * ez
		local h = heights[i] + (heights[j] - heights[i]) * t
		if gap2 < 1e-8 then
			return h
		end
		-- Long edges count for more than short ones nearby.
		local w = math.sqrt(len2) / gap2
		sum += h * w
		weight += w
	end
	if weight == 0 then
		return heights[1] or 0
	end
	return sum / weight
end

function M.height(ring, heights, lift, ease, p, flat)
	local ground = terrain.ground(p[1], p[2])
	if ground == nil then
		if flat then
			return flat
		end
		return (M.edge(ring, heights, p))
	end
	local h = ground + lift
	if ease > 0 then
		local e, gap = M.edge(ring, heights, p)
		local w = math.clamp(1 - gap / ease, 0, 1)
		w = w * w * (3 - 2 * w)
		h += (e - h) * w
	end
	return h
end

-- `height` at every point: the nearest sides are found in one native call,
-- which is what makes a ground of tens of thousands of points quick.
function M.heights(ring, heights, lift, ease, points)
	local n = #ring
	local sides, along, gaps = geo.near_ring(ring, points)
	local out = table.create(#points)
	for i, p in points do
		local a = sides[i]
		local h = heights[a] + (heights[a % n + 1] - heights[a]) * along[i]
		local ground = terrain.ground(p[1], p[2])
		if ground ~= nil then
			local e = h
			h = ground + lift
			if ease > 0 then
				local w = math.clamp(1 - gaps[i] / ease, 0, 1)
				w = w * w * (3 - 2 * w)
				h += (e - h) * w
			end
		end
		out[i] = h
	end
	return out
end

-- Points within a millimetre are one point.
function M.indexed(pieces)
	local found, points, indices = {}, {}, {}
	for _, t in pieces do
		local corners = {}
		for k = 1, 3 do
			local p = t[k]
			local key = math.round(p[1] * 1000) * 67108864 + math.round(p[2] * 1000)
			local i = found[key]
			if i == nil then
				i = #points + 1
				points[i] = p
				found[key] = i
			end
			corners[k] = i
		end
		if corners[1] ~= corners[2] and corners[2] ~= corners[3] and corners[3] ~= corners[1] then
			table.move(corners, 1, 3, #indices + 1, indices)
		end
	end
	return points, indices
end

-- A convex polygon cut by the line f(p) = value, keeping the side where f
-- is above it (or below). `f` is linear.
local function cut(poly, f, value, above)
	local out = {}
	local n = #poly
	for i = 1, n do
		local a, b = poly[i], poly[i % n + 1]
		local da = if above then f(a) - value else value - f(a)
		local db = if above then f(b) - value else value - f(b)
		if da >= 0 then
			out[#out + 1] = a
		end
		if (da >= 0) ~= (db >= 0) then
			local t = da / (da - db)
			out[#out + 1] = { a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t }
		end
	end
	return out
end

-- Most cells one ring is cut into; a larger ring gets coarser cells.
local MOST = 6000

function M.pieces(ring, cell, holes)
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in ring do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	while ((hi[1] - lo[1]) / cell + 1) * ((hi[2] - lo[2]) / cell + 1) > MOST do
		cell *= 1.5
	end
	local origin, size = { 0, 0 }, { cell, cell }
	local function u(p)
		return (p[1] - origin[1]) / size[1]
	end
	local function w(p)
		return (p[2] - origin[2]) / size[2]
	end
	local out = {}
	local function emit(poly)
		for k = 2, #poly - 1 do
			local a, b, c = poly[1], poly[k], poly[k + 1]
			local area = (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1])
			if math.abs(area) > 1e-6 then
				out[#out + 1] = { a, b, c }
			end
		end
	end
	local corners, triangles = ring, nil
	if holes and #holes > 0 then
		corners = table.clone(ring)
		for _, hole in holes do
			for _, p in hole do
				corners[#corners + 1] = p
			end
		end
		triangles = geo.fill(ring, holes)
	else
		triangles = geo.triangulate(ring)
	end
	for _, t in triangles do
		local tri = { corners[t[1]], corners[t[2]], corners[t[3]] }
		local u0 = math.min(u(tri[1]), u(tri[2]), u(tri[3]))
		local u1 = math.max(u(tri[1]), u(tri[2]), u(tri[3]))
		local w0 = math.min(w(tri[1]), w(tri[2]), w(tri[3]))
		local w1 = math.max(w(tri[1]), w(tri[2]), w(tri[3]))
		for i = math.floor(u0), math.floor(u1) do
			local column = cut(cut(tri, u, i, true), u, i + 1, false)
			if #column >= 3 then
				for j = math.floor(w0), math.floor(w1) do
					local poly = cut(cut(column, w, j, true), w, j + 1, false)
					if #poly >= 3 then
						emit(poly)
					end
				end
			end
		end
	end
	return out
end

return M
