-- Draped ground: a surface that lies `lift` meters over the terrain inside an
-- outline and eases over `ease` meters to the outline's own heights at its
-- edges, so it meets the street it is cut from. Where there is no terrain it
-- is the flat surface the outline spans. Used by the `ground` generator to
-- mesh it and by `city_fill` to seat buildings on it.
--
--   local drape = require("lot/drape")
--   drape.edge(ring, heights, p) -> h, gap   the outline's height nearest p, and how far
--   drape.spanned(ring, heights, p) -> number
--                                 a surface spanned from every edge's heights,
--                                 exactly the outline's along it (undraped grounds)
--   drape.height(ring, heights, lift, ease, p, flat) -> number
--                                 the draped height at p; `flat` (or the edge) off the terrain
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

-- A convex polygon cut by the line x[axis] = value, keeping the side above
-- it (or below).
local function clip(poly, axis, value, above)
	local out = {}
	local n = #poly
	for i = 1, n do
		local a, b = poly[i], poly[i % n + 1]
		local da = if above then a[axis] - value else value - a[axis]
		local db = if above then b[axis] - value else value - b[axis]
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
	local out = {}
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
		local x0 = math.min(tri[1][1], tri[2][1], tri[3][1])
		local x1 = math.max(tri[1][1], tri[2][1], tri[3][1])
		local z0 = math.min(tri[1][2], tri[2][2], tri[3][2])
		local z1 = math.max(tri[1][2], tri[2][2], tri[3][2])
		for i = math.floor(x0 / cell), math.floor(x1 / cell) do
			local column = clip(clip(tri, 1, i * cell, true), 1, (i + 1) * cell, false)
			if #column >= 3 then
				for j = math.floor(z0 / cell), math.floor(z1 / cell) do
					local poly = clip(clip(column, 2, j * cell, true), 2, (j + 1) * cell, false)
					for k = 2, #poly - 1 do
						local a, b, c = poly[1], poly[k], poly[k + 1]
						local area = (b[1] - a[1]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[1] - a[1])
						if math.abs(area) > 1e-6 then
							out[#out + 1] = { a, b, c }
						end
					end
				end
			end
		end
	end
	return out
end

return M
