-- Laying out a block for `city_fill`: random picks, lots round a ring, the
-- facades of each district and plan geometry the districts share.
--
--   local plan = require("lot/plan")
--   plan.range(low, high), plan.count(low, high), plan.pick(list)   seeded randomness
--   plan.PLAN[district]           lot width range, depth, setback and gap
--   plan.facade(district, lit, footprint?)  a seeded facade; plan.tower(f, footprint) composes a downtown one
--                                 (pass the footprint so setbacks fit it)
--   plan.lots(ring, district, blocked, height)
--                                 lots round a ring's edge: {corners, along, into, width, depth};
--                                 none overlaps a quad in `blocked`
--   plan.fits(ring, corners, taken)  whether a quad lies in the ring clear of `taken` quads
--   plan.overlap(a, b), plan.inside(ring, p), plan.perimeter(ring), plan.around(ring, s)
--   plan.surface(outline, x, z)   height of a ring of [x, y, z] points spanned from its edges (lot/drape)
--   plan.middle(ring), plan.grain(ring) -> along, into   the centre and the longest side's frame
--   plan.clip(ring, dir, offset, keep_below) -> ring, cuts
--                                 the part with dot(p, dir) <= offset (or >=), and where it was cut
local v = require("@std/vec")
local drape = require("@std/drape")

local M = {}

function M.range(low, high)
	return low + (high - low) * math.random()
end
local range = M.range

function M.count(low, high)
	return math.min(math.floor(range(low, high + 1)), high)
end
local count = M.count

function M.pick(from)
	return from[math.floor(math.random() * #from) % #from + 1]
end
local pick = M.pick

-- Lot width range, depth, the gap to the street and between neighbors.
M.PLAN = {
	downtown = { { 16, 30 }, 24, 0, 0 },
	midtown = { { 12, 20 }, 18, 0, 0 },
	houses = { { 13, 18 }, 24, 6, 2.5 },
	industrial = { { 30, 48 }, 36, 8, 3 },
	park = { { 0, 0 }, 0, 0, 0 },
	parking = { { 0, 0 }, 0, 0, 0 },
	plaza = { { 12, 20 }, 16, 0, 0 },
	waterfront = { { 11, 18 }, 16, 0, 0 },
	suburb = { { 13, 18 }, 24, 6, 2.5 },
	garage = { { 34, 52 }, 32, 0, 0 },
}

-- A downtown tower composed as base, shaft and top, as tall buildings have
-- been since the Chicago school: a base of a few storeys in stone with
-- larger openings, a long even shaft, and a top that differs, crowned by a
-- setback mechanical floor on taller towers. Three treatments:
-- - masonry: punched windows between piers, a stone base, an attic top;
-- - glass: a curtain wall of near full-height glass over a stone podium;
-- - setback: masonry stepping back in stages as it rises (the 1916 zoning
--   "wedding cake"), each terrace a roof of its own.
-- Only plain facade fields: bands, setbacks and pilasters.
function M.tower(f, footprint)
	local style = pick({ "masonry", "masonry", "glass", "glass", "setback" })
	local floors = count(6, 22)
	if math.random() < 0.25 then
		floors = count(22, 34)
	end
	f.floors = floors
	f.ground_height = range(4.5, 6)
	f.recess = 0
	f.clutter = true
	f.fittings = { lamp = true }
	local stone = pick({ "#8a8378", "#6f6a63", "#b3a993", "#9a9187", "#57585a" })
	local base = if floors < 10 then 1 else count(2, 3)
	f.bands = {
		-- The base: stone, taller and wider openings.
		{ from = 1, to = base - 1, wall = stone, window_height = 2.4, sill = 0.5 },
	}
	if base <= 1 then
		f.bands = {}
	end
	if style == "glass" then
		f.floor_height = range(3.5, 3.9)
		f.bay = range(1.5, 2)
		-- Mullions only: glass nearly from slab to slab.
		f.window_width = f.bay - 0.12
		f.window_height = f.floor_height - 0.45
		f.sill = 0.2
		f.wall = pick({ "#4a5560", "#6e7681", "#8f9aa3", "#3d4a52" })
		f.glass = pick({ "#2f4f63", "#35495c", "#3a5a5a", "#2a3d52", "#4c6275" })
		f.trim = f.wall
		f.parapet = 1.2
		f.weather = 0.15
	else
		f.floor_height = range(3.3, 3.7)
		f.bay = range(2.4, 3.2)
		f.window_width = f.bay - range(0.9, 1.3)
		f.window_height = range(1.8, 2.1)
		f.wall = pick({ "#b8b2a6", "#a58b74", "#cfc9bd", "#9c5a44", "#c2b59b" })
		f.pilasters = if math.random() < 0.7 then range(0.3, 0.5) else 0
		f.parapet = range(0.9, 1.4)
		-- The top: an attic of smaller windows under the cornice.
		local attic = if floors >= 12 then 2 else 1
		table.insert(f.bands, { from = floors - attic, wall = f.trim, window_height = 1.3, sill = 0.9 })
	end
	-- Setbacks share what the footprint's short side leaves over 9 m.
	local short = math.huge
	if footprint then
		for i, p in footprint do
			local q = footprint[i % #footprint + 1]
			short = math.min(short, v.length(v.sub(q, p)))
		end
	end
	local budget = math.max((short - 9) / 2, 0)
	local setbacks = {}
	local function step(floor, inset)
		inset = math.min(inset, budget)
		if inset >= 1 then
			budget -= inset
			setbacks[#setbacks + 1] = { floor = floor, inset = inset }
			return true
		end
		return false
	end
	if style == "setback" and floors >= 12 then
		step(math.floor(floors * range(0.45, 0.6)), range(2.5, 4))
		if floors >= 20 then
			step(math.floor(floors * range(0.75, 0.85)), range(2, 3.5))
		end
	end
	-- A mechanical floor stands back on top of a tall tower: louvres, not windows.
	if floors >= 14 and step(floors - 1, range(3, 5)) then
		table.insert(f.bands, { from = floors - 1, wall = stone, window_width = 1.6, window_height = 0.9, sill = 1.6 })
	end
	f.setbacks = if #setbacks > 0 then setbacks else nil
	if #f.bands == 0 then
		f.bands = nil
	end
	return f
end

function M.facade(district, lit, footprint)
	local f = { lit = lit }
	if district == "downtown" then
		M.tower(f, footprint)
	elseif district == "midtown" then
		f.floors = count(3, 6)
		f.wall = pick({ "#9c5a44", "#b8a28c", "#c9b79a", "#7f8a80", "#a96f52" })
		f.clutter = true
		if math.random() < 0.6 then
			f.awning = pick({ "#8a2f2a", "#2f5a48", "#2c4568" })
		end
		f.fittings = {
			balcony = pick({ 0, 0, 0.3, 0.5 }),
			window_ac = range(0, 0.12),
			sign = math.random() < 0.6,
			lamp = true,
			fire_escape = math.random() < 0.6,
		}
	elseif district == "houses" then
		f.floors = count(1, 2)
		f.ground_height = 3
		f.floor_height = 2.8
		f.shopfront = false
		f.parapet = 0
		f.recess = 0.08
		f.window_width = 1.2
		f.window_height = 1.3
		f.wall = pick({ "#d9d2c3", "#b9c3c9", "#c8a987", "#a9b79c", "#d6b8a8", "#9c5a44" })
		f.ground = f.wall
		f.roof = pick({ "#6b3b32", "#44474c", "#5b4a3c" })
		f.roof_shape = if math.random() < 0.6 then "gable" else "hip"
		f.roof_height = range(1.6, 2.8)
		f.fittings = { window_ac = range(0, 0.1), lamp = true }
	elseif district == "industrial" then
		f.floors = 1
		f.ground_height = range(6, 9)
		f.shopfront = false
		f.bay = 6
		f.window_width = 2.4
		f.window_height = 1
		f.sill = 4
		f.recess = 0
		f.parapet = 0.4
		f.wall = pick({ "#8d9093", "#a3978a", "#6f7d86", "#9a6a55" })
		f.ground = f.wall
		f.clutter = true
		f.weather = 0.55
	elseif district == "waterfront" then
		-- Low and mixed: shops under two or three floors of flats.
		f.floors = count(2, 4)
		f.wall = pick({ "#d8c9a8", "#b8a28c", "#9c5a44", "#c9d2cf", "#d6b8a8", "#8f9a8a" })
		f.clutter = true
		if math.random() < 0.5 then
			f.awning = pick({ "#2c4568", "#8a2f2a", "#d9b44a", "#2f5a48" })
		end
		f.fittings = { balcony = pick({ 0, 0.4, 0.6 }), window_ac = range(0, 0.08), sign = math.random() < 0.5, lamp = true }
		if math.random() < 0.5 then
			f.roof_shape = "gable"
			f.roof = pick({ "#6b3b32", "#44474c" })
			f.roof_height = range(1.8, 3)
		end
	elseif district == "garage" then
		-- An open-deck car park: plain concrete decks.
		f.floors = count(3, 5)
		f.ground_height = 3
		f.floor_height = 3
		f.shopfront = false
		f.parapet = 1.1
		f.recess = 0
		f.wall = pick({ "#a7a59e", "#8f8f8a", "#b9b3a6" })
		f.ground = f.wall
		f.weather = 0.5
	end
	return f
end

-- Whether two convex quads share area, by separating axes.
function M.overlap(a, b)
	for _, shape in { a, b } do
		for i = 1, 4 do
			local axis = v.right(v.sub(shape[i % 4 + 1], shape[i]))
			local function span(q)
				local low, high = math.huge, -math.huge
				for _, p in q do
					low = math.min(low, v.dot(p, axis))
					high = math.max(high, v.dot(p, axis))
				end
				return low, high
			end
			local x0, x1 = span(a)
			local y0, y1 = span(b)
			local slack = 0.05 * v.length(axis)
			if not (x1 > y0 + slack and y1 > x0 + slack) then
				return false
			end
		end
	end
	return true
end
local overlap = M.overlap

function M.inside(ring, p)
	local hit = false
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		if (a[2] > p[2]) ~= (b[2] > p[2]) and p[1] < a[1] + (p[2] - a[2]) / (b[2] - a[2]) * (b[1] - a[1]) then
			hit = not hit
		end
	end
	return hit
end
local inside = M.inside

function M.perimeter(ring)
	local total = 0
	for i = 1, #ring do
		total += v.length(v.sub(ring[i % #ring + 1], ring[i]))
	end
	return total
end
local perimeter = M.perimeter

-- The point `s` meters round a closed ring.
function M.around(ring, s)
	local total = math.max(perimeter(ring), 1e-3)
	local left = s % total
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		local side = v.length(v.sub(b, a))
		if left <= side then
			return v.add(a, v.scale(v.unit(v.sub(b, a)), left))
		end
		left -= side
	end
	return ring[1]
end
local around = M.around

-- Whether a quad lies inside a ring (corners and side middles, pulled in a
-- little) and overlaps none of `taken`.
function M.fits(ring, corners, taken)
	local middle = v.scale(v.add(corners[1], corners[3]), 0.5)
	for i = 1, 4 do
		local p, q = corners[i], corners[i % 4 + 1]
		for _, x in { p, v.scale(v.add(p, q), 0.5) } do
			if not inside(ring, v.add(x, v.scale(v.sub(middle, x), 0.03))) then
				return false
			end
		end
	end
	for _, other in taken do
		if overlap(other, corners) then
			return false
		end
	end
	return true
end

-- Lots round a block's edge, none overlapping each other or a quad of
-- `blocked`: corners front first, which way is along and in, width and depth.
-- How far a lot's front may climb from one end to the other: where the
-- street is steeper, lots narrow (to no less than MIN_STEEP m) so the
-- buildings on them step up the hill with it.
M.RISE = 1
local MIN_STEEP = 8

-- `height(p)`, if given, is the street's height near plan point p.
function M.lots(ring, district, blocked, height)
	local plan = M.PLAN[district]
	local widths, depth, setback, gap = plan[1], plan[2], plan[3], plan[4]
	local found = {}
	if widths[2] <= 0 then
		return found
	end
	local total = perimeter(ring)
	-- Start on a corner so the first lot sits square.
	local s = 0
	while s < total and #found < 300 do
		local wanted = range(widths[1], widths[2])
		if height then
			local rise = math.abs(height(around(ring, s + wanted)) - height(around(ring, s)))
			if rise > M.RISE then
				wanted = math.max(MIN_STEEP, wanted * M.RISE / rise)
			end
		end
		local placed = nil
		for _, share in { 1, 0.75, 0.6 } do
			local width = wanted * share
			if width < 8 then
				break
			end
			local a, b = around(ring, s), around(ring, s + width)
			local chord = v.sub(b, a)
			if v.length(chord) >= width * 0.97 then
				local along = v.unit(chord)
				local into = v.right(along)
				-- How far the street bulges inwards past the chord.
				local bulge = 0
				for n = 1, 7 do
					bulge = math.max(bulge, v.dot(v.sub(around(ring, s + width * n / 8), a), into))
				end
				local front = v.add(a, v.scale(into, bulge))
				for _, deep in { depth, depth * 0.7, depth * 0.5 } do
					local function point(x, y)
						return v.add(front, v.add(v.scale(along, x), v.scale(into, y)))
					end
					local w = v.length(chord)
					local corners = { point(0, 0), point(w, 0), point(w, deep), point(0, deep) }
					local middle = v.scale(v.add(corners[1], corners[3]), 0.5)
					local within = true
					for i = 1, 4 do
						local p, q = corners[i], corners[i % 4 + 1]
						for _, x in { p, v.scale(v.add(p, q), 0.5) } do
							if not inside(ring, v.add(x, v.scale(v.sub(middle, x), 0.03))) then
								within = false
							end
						end
					end
					local clear = true
					for _, lot in found do
						if overlap(lot.corners, corners) then
							clear = false
							break
						end
					end
					for _, quad in blocked or {} do
						if clear and overlap(quad, corners) then
							clear = false
						end
					end
					if within and clear then
						placed = { corners = corners, along = along, into = into, width = w, depth = deep }
						break
					end
				end
				if placed then
					break
				end
			end
		end
		if placed and placed.depth > setback + 6 and placed.width > gap + 6 then
			s += placed.width
			found[#found + 1] = placed
		else
			s += 3
		end
	end
	return found
end

-- The height of a ring of [x, y, z] points, fanned from the first, at [x, z];
-- nil outside it.
function M.surface(outline, x, z)
	local ring, heights = {}, {}
	for i, p in outline do
		ring[i] = { p[1], p[3] }
		heights[i] = p[2]
	end
	if #ring < 3 then
		return nil
	end
	if not geo.inside({ x, z }, ring) and select(2, drape.edge(ring, heights, { x, z })) > 1e-3 then
		return nil
	end
	return drape.spanned(ring, heights, { x, z })
end

function M.middle(ring)
	local middle = { 0, 0 }
	for _, p in ring do
		middle = v.add(middle, v.scale(p, 1 / #ring))
	end
	return middle
end

-- The longest side's direction, and the way into the ring square to it.
function M.grain(ring)
	local long = geo.longest(ring)
	local along = v.unit(v.sub(ring[long % #ring + 1], ring[long]))
	local sign = if geo.area(ring) < 0 then -1 else 1
	return along, v.scale(v.right(along), sign)
end

-- The part of a ring on one side of the line dot(p, dir) = offset: below it
-- unless `keep_above`. Also returns the points where the line cut the ring.
function M.clip(ring, dir, offset, keep_above)
	local out, cuts = {}, {}
	local n = #ring
	local function side(p)
		local d = v.dot(p, dir) - offset
		return if keep_above then d else -d
	end
	for i = 1, n do
		local a, b = ring[i], ring[i % n + 1]
		local da, db = side(a), side(b)
		if da >= 0 then
			out[#out + 1] = a
		end
		if (da >= 0) ~= (db >= 0) then
			local t = da / (da - db)
			local p = v.add(a, v.scale(v.sub(b, a), t))
			out[#out + 1] = p
			cuts[#cuts + 1] = p
		end
	end
	return out, cuts
end

-- A quad of half width `half` round the segment a-b, reaching `half` past
-- each end.
function M.band(a, b, half)
	local d = v.unit(v.sub(b, a))
	local n = v.right(d)
	local a2, b2 = v.sub(a, v.scale(d, half)), v.add(b, v.scale(d, half))
	return {
		v.add(a2, v.scale(n, half)),
		v.add(b2, v.scale(n, half)),
		v.sub(b2, v.scale(n, half)),
		v.sub(a2, v.scale(n, half)),
	}
end

-- Degrees of a heading from +Z toward +X, as ground items take them.
function M.degrees(d)
	return math.deg(math.atan2(d[1], d[2]))
end

return M
