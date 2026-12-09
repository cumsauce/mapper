-- The `city_fill` op (`ops/city_fill.luau` is this): fill the blocks between
-- roads with lots, buildings and open ground, by district. Everything it
-- writes is ordinary entities in the group `id`, and filling again replaces
-- the group. Seeded by `seed`. Unless `level` is false it then sinks the
-- terrain under what it made, and each building stands on the lowest ground
-- under it, buried on a slope rather than floating.
--   {"op": "city_fill", "id": "old-town", "district": "midtown"}
local v = require("vec")
local net = require("ops/net")

local function range(low, high)
	return low + (high - low) * math.random()
end

local function count(low, high)
	return math.min(math.floor(range(low, high + 1)), high)
end

local function pick(from)
	return from[math.floor(math.random() * #from) % #from + 1]
end

-- Lot width range, depth, the gap to the street and between neighbors.
local PLAN = {
	downtown = { { 16, 30 }, 24, 0, 0 },
	midtown = { { 12, 20 }, 18, 0, 0 },
	houses = { { 13, 18 }, 24, 6, 2.5 },
	industrial = { { 30, 48 }, 36, 8, 3 },
	park = { { 0, 0 }, 0, 0, 0 },
	parking = { { 0, 0 }, 0, 0, 0 },
}

local function facade(district, lit)
	local f = { lit = lit }
	if district == "downtown" then
		f.floors = count(6, 22)
		f.bay = range(2.4, 3.4)
		f.window_width = f.bay - range(0.5, 1.4)
		f.window_height = 2
		-- Flat glass keeps a tower's triangles down.
		f.recess = 0
		f.wall = pick({ "#8f9aa3", "#b8b2a6", "#6e7681", "#a58b74", "#cfc9bd" })
		f.clutter = true
	elseif district == "midtown" then
		f.floors = count(3, 6)
		f.wall = pick({ "#9c5a44", "#b8a28c", "#c9b79a", "#7f8a80", "#a96f52" })
		f.clutter = true
		if math.random() < 0.6 then
			f.awning = pick({ "#8a2f2a", "#2f5a48", "#2c4568" })
		end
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
	end
	return f
end

-- Whether two convex quads share area, by separating axes.
local function overlap(a, b)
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

local function inside(ring, p)
	local hit = false
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		if (a[2] > p[2]) ~= (b[2] > p[2]) and p[1] < a[1] + (p[2] - a[2]) / (b[2] - a[2]) * (b[1] - a[1]) then
			hit = not hit
		end
	end
	return hit
end

local function perimeter(ring)
	local total = 0
	for i = 1, #ring do
		total += v.length(v.sub(ring[i % #ring + 1], ring[i]))
	end
	return total
end

-- The point `s` meters round a closed ring.
local function around(ring, s)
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

-- Lots round a block's edge, none overlapping: corners front first, which
-- way is along and in, width and depth.
local function lots(ring, district)
	local plan = PLAN[district]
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
local function surface(outline, x, z)
	local a = outline[1]
	for i = 2, #outline - 1 do
		local b, c = outline[i], outline[i + 1]
		local det = (b[3] - c[3]) * (a[1] - c[1]) + (c[1] - b[1]) * (a[3] - c[3])
		if math.abs(det) > 1e-9 then
			local u = ((b[3] - c[3]) * (x - c[1]) + (c[1] - b[1]) * (z - c[3])) / det
			local w = ((c[3] - a[3]) * (x - c[1]) + (a[1] - c[1]) * (z - c[3])) / det
			local t = 1 - u - w
			if u >= -1e-4 and w >= -1e-4 and t >= -1e-4 then
				return u * a[2] + w * b[2] + t * c[2]
			end
		end
	end
	return nil
end

-- The terrain to sink: `terrain` if given, else the only one on the map.
local function terrain_of(args)
	if args.level == false then
		return nil
	end
	if args.terrain then
		return args.terrain
	end
	local only = nil
	for _, e in map.list("terrain") do
		if only then
			return nil
		end
		only = e.id
	end
	return only
end

local SURFACE = {
	downtown = { "paving", 0 },
	midtown = { "paving", 0 },
	houses = { "grass", 0 },
	industrial = { "gravel", 0 },
	park = { "grass", 9 },
	parking = { "parking", 0 },
}

return function(args)
	local id, district, lit = args.id, args.district, args.lit or 0
	if id == "" or not (lit >= 0 and lit <= 1) then
		net.fail("city_fill needs an id, and lit from 0 to 1")
	end
	local blocks = {}
	for _, block in net.blocks() do
		local ring = block.corners
		local middle = { 0, 0 }
		for _, p in ring do
			middle = v.add(middle, v.scale(p, 1 / #ring))
		end
		local near = args.near == nil or inside(ring, args.near)
		local w = args.within
		local within = w == nil
			or (middle[1] >= w[1] and middle[1] <= w[3] and middle[2] >= w[2] and middle[2] <= w[4])
		if near and within then
			blocks[#blocks + 1] = block
		end
	end
	if #blocks == 0 then
		net.fail("no block there: blocks are ground fully enclosed by roads")
	end
	for _, e in map.list() do
		if e.group == id then
			map.delete(e.id)
		end
	end
	local streets = net.paths()
	local function height(p)
		local best, nearest = 0, nil
		for _, street in streets do
			local d, _, q = geo.nearest(street.points, p)
			if nearest == nil or d < nearest then
				best, nearest = q[2], d
			end
		end
		return best
	end
	local made = {}
	local block_ground = nil
	local function add(kind, name, y)
		local entity_id = `{id}-{#made + 1}`
		made[#made + 1] = {
			id = entity_id,
			name = `{name} {entity_id}`,
			group = id,
			transform = { translation = { 0, y, 0 } },
			kind = kind,
		}
	end
	local function ground(ring, lift, surface, fence, trees, cars)
		local outline = {}
		for i, p in ring do
			outline[i] = { p[1], height(p) + lift, p[2] }
		end
		return { type = "ground", outline = outline, surface = surface, fence = fence, trees = trees, cars = cars }
	end
	local plan = PLAN[district]
	local setback, gap = plan[3], plan[4]
	for _, block in blocks do
		local ring = block.corners
		local base, trees = SURFACE[district][1], SURFACE[district][2]
		local cars = if base == "parking" then 0.55 else 0
		add(ground(ring, 0.08, base, 0, trees, cars), "Ground", 0)
		block_ground = made[#made].kind.outline
		if district == "park" then
			-- Paths from the corners of the longest sides through the middle.
			local n = #ring
			local middle = { 0, 0 }
			for _, p in ring do
				middle = v.add(middle, v.scale(p, 1 / n))
			end
			for _, i in { 0, n // 4, n // 2, n * 3 // 4 } do
				local stop = ring[i + 1]
				local side = v.scale(v.right(v.unit(v.sub(stop, middle))), 1.2)
				local strip = { v.add(middle, side), v.add(stop, side), v.sub(stop, side), v.sub(middle, side) }
				add(ground(strip, 0.12, "gravel", 0, 0, 0), "Path", 0)
			end
		end
		for _, lot in lots(ring, district) do
			local function point(x, y)
				return v.add(lot.corners[1], v.add(v.scale(lot.along, x), v.scale(lot.into, y)))
			end
			local function rect(x0, x1, y0, y1)
				return { point(x0, y0), point(x1, y0), point(x1, y1), point(x0, y1) }
			end
			local footprint
			if district == "houses" then
				local wide = math.min(lot.width - gap - 3.4, range(7.5, 10.5))
				local deep = math.min(lot.depth - setback - 6, range(7, 10))
				local left = gap / 2
				add(ground(lot.corners, 0.1, "grass", 0, 0, 0), "Yard", 0)
				-- The driveway, and a fence round the back garden.
				local drive = rect(lot.width - 3.6, lot.width - 0.8, 0, setback + 5)
				add(ground(drive, 0.13, "paving", 0, 0, 0), "Driveway", 0)
				local garden = rect(0.2, lot.width - 4, setback + deep + 0.5, lot.depth - 0.2)
				if lot.depth - setback - deep > 3 then
					add(ground(garden, 0.12, "grass", 1.2, 7, 0), "Garden", 0)
				end
				footprint = rect(left, left + wide, setback, setback + deep)
			elseif district == "industrial" then
				local deep = (lot.depth - setback - 4) * range(0.7, 1)
				local yard = rect(0.5, lot.width - 0.5, 0.5, setback - 0.5)
				add(ground(yard, 0.12, "parking", 0, 0, 0.4), "Yard", 0)
				footprint = rect(gap, lot.width - gap, setback, setback + deep)
			else
				footprint = rect(0, lot.width, 0, lot.depth * range(0.65, 1))
			end
			-- The lowest ground under the footprint, so it never floats.
			local y = nil
			local centre = { 0, 0 }
			for _, p in footprint do
				centre = v.add(centre, v.scale(p, 1 / #footprint))
			end
			for _, p in { footprint[1], footprint[2], footprint[3], footprint[4], centre } do
				local at = surface(block_ground, p[1], p[2])
				if at and (y == nil or at < y) then
					y = at
				end
			end
			y = (y or height(point(lot.width / 2, 0))) + 0.02
			-- Now and then downtown leaves a lot as parking.
			if district == "downtown" and math.random() < 0.08 then
				add(ground(lot.corners, 0.12, "parking", 0, 0, 0.6), "Parking", 0)
			else
				add({ type = "building", footprint = footprint, facade = facade(district, lit) }, "Building", y)
			end
		end
	end
	for _, entity in made do
		if map.has(entity.id) then
			net.fail(`\`{entity.id}\` is already in use`)
		end
		map.put(entity)
	end
	local land = terrain_of(args)
	if land and map.has(land) then
		local surfaces = {}
		for _, entity in made do
			if entity.kind.type == "ground" then
				surfaces[#surfaces + 1] = entity.kind.outline
			end
		end
		terrain.under(land, surfaces, 0.35)
	end
end
