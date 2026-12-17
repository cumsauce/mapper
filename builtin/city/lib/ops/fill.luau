-- The `city_fill` op (`ops/city_fill.luau` is this): fill the blocks between
-- roads with lots, buildings and open ground, by district. Everything it
-- writes is ordinary entities in the group `id`, and filling again replaces
-- the group (a suburb's own streets included). Seeded by `seed`. Unless
-- `level` is false it then sinks the terrain under what it made, and each
-- building stands at the height of the ground at its front, on a plinth
-- down to the lowest ground under it (see `seating`); where the street
-- climbs, lots narrow so buildings step up the hill. Unless `drape` is false its grounds follow the terrain
-- (lib/lot/drape). Plaza, waterfront and suburb lay out a block in their own
-- modules (lib/lot/<district>), through the helpers `F` below. Every building
-- gets an `address` on the street it fronts (lib/lot/address); plazas,
-- promenades and park paths carry `walks` for the walk graph. Parks and house
-- yards get `planting` entities (trees, bushes, hedges; see nature's
-- planting.luau).
--   {"op": "city_fill", "id": "old-town", "district": "midtown"}
local v = require("@std/vec")
local net = require("ops/net")
local house_lib = require("lot/house")
local backs = require("lot/backs")
local plan = require("lot/plan")
local drape = require("@std/drape")
local clear = require("lot/clear")
local address = require("lot/address")
local aisles = require("lot/aisles")

local range = plan.range
local facade, lots, inside, surface = plan.facade, plan.lots, plan.inside, plan.surface

-- The points a footprint is seated by: its corners, the middles of its
-- sides and its middle.
local function samples(footprint)
	local out = { plan.middle(footprint) }
	for i, p in footprint do
		out[#out + 1] = p
		out[#out + 1] = v.scale(v.add(p, footprint[i % #footprint + 1]), 0.5)
	end
	return out
end

-- The height a building sits at and the lowest ground under it, by
-- `at(p)` (nil off the ground): the ground at the middle of the side
-- nearest `front` (the street), kept within the ground under it. Nil, nil
-- where none of it is on the ground.
local function seating(footprint, front, at)
	local low, high = nil, nil
	for _, p in samples(footprint) do
		local h = at(p)
		if h then
			low = if low then math.min(low, h) else h
			high = if high then math.max(high, h) else h
		end
	end
	if low == nil then
		return nil, nil
	end
	local door, near = nil, math.huge
	for i, p in footprint do
		local m = v.scale(v.add(p, footprint[i % #footprint + 1]), 0.5)
		local d = v.length(v.sub(m, front))
		if d < near then
			door, near = m, d
		end
	end
	local y = door and at(door) or low
	return math.clamp(y, low, high), low
end

-- A house's floor and how it meets the ground before it. It stands at the
-- highest ground along its front (the footprint's first side), so the
-- slope never runs into its porch, and its porch (a stoop where it has
-- none) says how far the ground falls: `fall` at its steps, `drop` to the
-- lowest ground under it. Returns the floor and the lowest ground.
local function house_seating(footprint, f, front, at)
	local y, low = seating(footprint, front, at)
	if y == nil then
		return nil, nil
	end
	local a, b = footprint[1], footprint[2]
	for k = 0, 4 do
		local h = at(v.add(a, v.scale(v.sub(b, a), k / 4)))
		if h then
			y = math.max(y, h)
		end
	end
	local out = v.right(v.unit(v.sub(b, a)))
	local mid = v.scale(v.add(a, b), 0.5)
	if v.dot(out, v.sub(mid, plan.middle(footprint))) < 0 then
		out = v.scale(out, -1)
	end
	local p = f.porch
	if p and p.open then
		f.porch, p = nil, nil
	end
	local depth = if p then p.depth else 1
	local wide = if p then p.width else 1.4
	local foot = at(v.add(mid, v.scale(out, depth + 0.6)))
	local fall = if foot then math.round((y - foot) * 100) / 100 else 0
	local lowest = foot or y
	for _, u in { -0.5, 0, 0.5 } do
		for _, o in { 0, depth } do
			local h = at(v.add(mid, v.add(v.scale(v.unit(v.sub(b, a)), u * wide), v.scale(out, o))))
			lowest = if h then math.min(lowest, h) else lowest
		end
	end
	local drop = math.round((y - lowest) * 100) / 100
	if p == nil and fall > 0.25 then
		p = { width = 1.4, depth = 1, open = true }
		f.porch = p
	end
	if p then
		p.fall = if fall > 0.25 then fall else nil
		p.drop = if drop > 0.25 then drop else nil
	end
	return y, math.min(low, lowest)
end

-- How deep a building's plinth goes below its floor at `y` to reach the
-- lowest ground `low`, and a little under it; none on level ground.
local function plinth(y, low)
	if low == nil or y - low < 0.05 then
		return nil
	end
	return math.ceil((y - low + 0.3) * 100) / 100
end

-- The ground's height over a floor at `y` at each corner of a footprint
-- (a building's `grade`), by `at(p)`; nil where nowhere does it stand
-- above the floor enough to cover an opening.
local function grade(footprint, y, at)
	local out, any = {}, false
	for i, p in footprint do
		local h = at(p)
		out[i] = if h then math.round((h - y) * 100) / 100 else 0
		any = any or out[i] > 0.3
	end
	return if any then out else nil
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
	park = { "grass", 0 },
	parking = { "parking", 0 },
}

-- Districts that lay out a block themselves.
local LAYOUT = { plaza = "lot/plaza", waterfront = "lot/waterfront", suburb = "lot/suburb" }

-- A block's ground stands this far over the street at its edge, and a draped
-- one eases to it over EASE meters.
local LIFT, EASE = 0.08, 3

-- Parking blocks this large get a car park building.
local GARAGE_AREA = 4000

-- A repeatable number from a name, for choices that must not draw on the
-- seeded sequence (so other blocks come out as before).
local function hash(name)
	local h = 2166136261
	for i = 1, #name do
		h = bit32.bxor(h, string.byte(name, i))
		h = (h * 16777619) % 4294967296
	end
	return h
end

-- A car park's facade, chosen by name rather than by the seed.
local function garage_facade(name, lit)
	local h = hash(name)
	local walls = { "#a7a59e", "#8f8f8a", "#b9b3a6" }
	return {
		lit = lit,
		floors = 3 + h % 3,
		ground_height = 3,
		floor_height = 3,
		shopfront = false,
		parapet = 1.1,
		recess = 0,
		wall = walls[(h // 3) % 3 + 1],
		ground = walls[(h // 3) % 3 + 1],
		weather = 0.5,
	}
end

-- A car park on the longest side of a parking block, or nil if none fits.
local function garage_lot(ring)
	local along, into = plan.grain(ring)
	local long = geo.longest(ring)
	local a, b = ring[long], ring[long % #ring + 1]
	local side = v.length(v.sub(b, a))
	local width = math.min(side - 6, 48)
	if width < 24 then
		return nil
	end
	local middle = v.scale(v.add(a, b), 0.5)
	for _, deep in { 32, 26, 20 } do
		local front = v.add(v.sub(middle, v.scale(along, width / 2)), v.scale(into, 1.5))
		local function point(x, y)
			return v.add(front, v.add(v.scale(along, x), v.scale(into, y)))
		end
		local corners = { point(0, 0), point(width, 0), point(width, deep), point(0, deep) }
		if plan.fits(ring, corners, {}) then
			return corners
		end
	end
	return nil
end

-- Plan rings and world points of the water on the map.
local function waters()
	local out = {}
	for _, e in map.list("ground") do
		if e.kind.surface == "water" then
			local ring, points = {}, {}
			for i, p in e.kind.outline do
				local w = geo.transform(p, e.transform)
				points[i] = w
				ring[i] = { w[1], w[3] }
			end
			points[#points + 1] = points[1]
			out[#out + 1] = { ring = ring, points = points }
		end
	end
	return out
end

return function(args)
	local id, district, lit = args.id, args.district, args.lit or 0
	if id == "" or not (lit >= 0 and lit <= 1) then
		net.fail("city_fill needs an id, and lit from 0 to 1")
	end
	-- What an earlier fill with this id made goes first: a suburb's streets
	-- would change the blocks.
	-- A caller filling many blocks (city_grid) clears them all first and
	-- passes the blocks and streets it read once: `cleared`, `blocks`,
	-- `streets`.
	if not args.cleared then
		clear(id)
	end
	local blocks = {}
	for _, block in args.blocks or net.blocks() do
		local ring = block.corners
		local middle = plan.middle(ring)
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
	local draping = args.drape ~= false
	local land = terrain_of(args)
	local streets = args.streets or net.paths()
	-- The streets as drawn (graded over crests and sags): their lanes'
	-- segments in a grid of GRID-meter cells, for the height nearest a point.
	local GRID = 12
	local street_ids, cells = {}, {}
	for _, street in streets do
		street_ids[street.id] = true
	end
	-- `lanes` may come from a caller filling many blocks of the same streets.
	for _, lane in args.lanes or generated.data("lanes") or {} do
		if street_ids[lane.on] then
			local pts = lane.points
			for i = 1, #pts - 1 do
				local a, b = pts[i], pts[i + 1]
				local seg = { a, b }
				for cx = math.floor(math.min(a[1], b[1]) / GRID), math.floor(math.max(a[1], b[1]) / GRID) do
					for cz = math.floor(math.min(a[3], b[3]) / GRID), math.floor(math.max(a[3], b[3]) / GRID) do
						local key = cx * 100003 + cz
						local list = cells[key]
						if not list then
							list = {}
							cells[key] = list
						end
						list[#list + 1] = seg
					end
				end
			end
		end
	end
	-- The street's height nearest p, as drawn (within two cells); its curb
	-- stands over that, so grounds `lift`ed less meet the sidewalk's back.
	local function height(p)
		local best, nearest = nil, nil
		local cx, cz = math.floor(p[1] / GRID), math.floor(p[2] / GRID)
		for dx = -2, 2 do
			for dz = -2, 2 do
				for _, seg in cells[(cx + dx) * 100003 + cz + dz] or {} do
					local a, b = seg[1], seg[2]
					local ex, ez = b[1] - a[1], b[3] - a[3]
					local len2 = ex * ex + ez * ez
					local t = 0
					if len2 > 1e-12 then
						t = math.clamp(((p[1] - a[1]) * ex + (p[2] - a[3]) * ez) / len2, 0, 1)
					end
					local qx, qz = a[1] + ex * t - p[1], a[3] + ez * t - p[2]
					local d = qx * qx + qz * qz
					if nearest == nil or d < nearest then
						best, nearest = a[2] + (b[2] - a[2]) * t, d
					end
				end
			end
		end
		if nearest then
			nearest = math.sqrt(nearest)
		end
		-- A street with no lanes read (one laid since) by its points, if nearer.
		for _, street in streets do
			local d, _, q = geo.nearest(street.points, p)
			if nearest == nil or d < nearest - 6 then
				best, nearest = q[2], d
			end
		end
		return best or 0
	end
	-- A ring with a corner every few meters, so its heights follow the
	-- street's along each side and not just at the corners.
	local function dense(ring)
		local out = {}
		for i, a in ring do
			local b = ring[i % #ring + 1]
			local steps = math.max(1, math.ceil(v.length(v.sub(b, a)) / 6))
			for k = 0, steps - 1 do
				out[#out + 1] = v.add(a, v.scale(v.sub(b, a), k / steps))
			end
		end
		return out
	end
	local made = {}
	-- Per entity: the ground a building sits on, and grounds not to sink.
	local seats, unsunk = {}, {}
	-- Per building: the plan point of its front, for its address.
	local fronts = {}
	local block_ground, block_lift = nil, LIFT
	-- Whether the terrain sinks under this block's grounds.
	local sinking = true
	local function add(kind, name, y)
		local entity_id = `{id}-{#made + 1}`
		made[#made + 1] = {
			id = entity_id,
			name = `{name} {entity_id}`,
			group = id,
			transform = { translation = { 0, y, 0 } },
			kind = kind,
		}
		if not sinking and draping and kind.type == "ground" then
			unsunk[entity_id] = true
		end
		return made[#made]
	end
	-- `edge` grounds meet the street at their edge when draped; the others
	-- follow the terrain right to it.
	local function ground(ring, lift, surface, fence, trees, cars, edge, extra)
		local outline = {}
		for i, p in dense(ring) do
			outline[i] = { p[1], height(p) + lift, p[2] }
		end
		local kind = { type = "ground", outline = outline, surface = surface, fence = fence, trees = trees, cars = cars }
		if draping then
			kind.drape = true
			kind.lift = lift
			kind.ease = if edge then EASE else 0
		end
		for key, x in extra or {} do
			kind[key] = x
		end
		-- Holes come as plan rings and lie at the outline's height there.
		if kind.holes then
			local holes = {}
			for _, hole in kind.holes do
				local ring3 = {}
				for i, p in hole do
					ring3[i] = { p[1], height(p) + lift, p[2] }
				end
				holes[#holes + 1] = ring3
			end
			kind.holes = net.list(holes)
		end
		return kind
	end
	-- Where a building sits: at the ground's height in the middle of its
	-- front wall, on a plinth down to the lowest ground under it.
	local function seat(footprint, fallback, house)
		local function at(p)
			return surface(block_ground, p[1], p[2])
		end
		local y, low
		if house then
			y, low = house_seating(footprint, house, fallback, at)
		else
			y, low = seating(footprint, fallback, at)
		end
		y = y or height(fallback)
		return y + 0.02, plinth(y, low), grade(footprint, y, at)
	end
	-- `house`: seated as a house, with steps down to the ground.
	local function building(footprint, f, fallback, extra, house)
		local kind = { type = "building", footprint = footprint, facade = f }
		for key, x in extra or {} do
			kind[key] = x
		end
		local y, depth, slope = seat(footprint, fallback, if house then f else nil)
		kind.plinth = depth
		kind.grade = slope
		local e = add(kind, "Building", y)
		seats[e.id] = { outline = block_ground, lift = block_lift, house = house }
		fronts[e.id] = fallback
		return e
	end
	local function frame(lot)
		local function point(x, y)
			return v.add(lot.corners[1], v.add(v.scale(lot.along, x), v.scale(lot.into, y)))
		end
		local function rect(x0, x1, y0, y1)
			return { point(x0, y0), point(x1, y0), point(x1, y1), point(x0, y1) }
		end
		return point, rect
	end
	local function lifted(points)
		local out = {}
		for i, p in points do
			out[i] = { p[1], height(p) + 0.1, p[2] }
		end
		return out
	end
	-- A planting over a plan ring (`fields.outline`) or along plan points
	-- (`fields.points`), and `fields.parts` of either; the other fields are
	-- the planting's own.
	local function plant(fields, name)
		local kind = { type = "planting" }
		for key, x in fields do
			kind[key] = x
		end
		kind.outline = fields.outline and lifted(fields.outline)
		kind.points = fields.points and lifted(fields.points)
		if fields.parts then
			local parts = {}
			for i, part in fields.parts do
				parts[i] = {
					outline = part.outline and lifted(part.outline),
					points = part.points and lifted(part.points),
				}
			end
			kind.parts = net.list(parts)
		end
		return add(kind, name or "Planting", 0)
	end
	-- House yards' plantings, gathered per block and written as two: one over
	-- every yard (front yards and back gardens), one along every hedge.
	local yards, hedges = {}, {}
	local function flush()
		for _, set in { { yards, "outline", "yard", "Yard planting" }, { hedges, "points", "hedge", "Hedges" } } do
			local list = set[1]
			if #list > 0 then
				local parts = {}
				for i = 2, #list do
					parts[#parts + 1] = { [set[2]] = list[i] }
				end
				local fields = { mix = set[3], parts = if #parts > 0 then parts else nil }
				fields[set[2]] = list[1]
				if set[3] == "hedge" then
					fields.jitter, fields.keep_clear = 0, 0
				else
					fields.keep_clear, fields.density = 0.5, 0.85
				end
				plant(fields, set[4])
			end
		end
		yards, hedges = {}, {}
	end
	-- A house on a lot facing its street (lib/lot/house picks its type): the
	-- yard, the driveway to the garage or beside the house, a mailbox at the
	-- street, a fenced back garden with now and then a shed and a table.
	-- Returns the house's footprint and facade, and the garage, if any.
	local function yard(lot)
		local p = plan.PLAN.houses
		local setback, gap = p[3], p[4]
		local point, rect = frame(lot)
		local h = house_lib.plan(lot, point, rect, setback, gap, range, plan.pick, lit)
		-- A mailbox by the driveway at the street.
		local drive_x = v.dot(v.sub(h.drive[1], lot.corners[1]), lot.along)
		local mail = { { kind = "mailbox", at = point(math.max(drive_x - 0.6, 0.5), 0.7), facing = plan.degrees(v.scale(lot.into, -1)) } }
		add(ground(lot.corners, 0.1, "grass", 0, 0, 0, false, { items = mail }), "Yard", 0)
		add(ground(h.drive, 0.13, "paving", 0, 0, 0), "Driveway", 0)
		local from = h.garden_from
		local back = lot.depth - from
		if back > 3 then
			local garden = rect(0.2, lot.width - 0.2, from, lot.depth - 0.2)
			local things = {}
			if back > 4.2 and lot.width > 11 and math.random() < 0.55 then
				things[#things + 1] = { kind = "shed", at = point(1.7, lot.depth - 1.4), facing = plan.degrees(v.scale(lot.into, -1)) }
			end
			if back > 6 and lot.width > 12 and math.random() < 0.35 then
				things[#things + 1] = { kind = "picnic_table", at = point(lot.width / 2, from + back / 2), facing = plan.degrees(lot.along) }
			elseif back > 6 and math.random() < 0.3 then
				things[#things + 1] = { kind = "clothesline", at = point(lot.width - 2.4, from + back / 2), facing = plan.degrees(lot.along) }
			end
			add(ground(garden, 0.12, "grass", 1.2, 0, 0, false, { items = net.list(things) }), "Garden", 0)
			table.insert(yards, rect(0.8, lot.width - 0.8, from + 1, lot.depth - 0.8))
		end
		-- A tree or two and bushes in the front yard, a hedge along the
		-- street up to the driveway.
		-- The hedge stops short of the mailbox.
		if setback >= 3 and drive_x > 5 then
			table.insert(yards, rect(0.5, drive_x - 1.4, 0.6, setback - 0.5))
			table.insert(hedges, { point(0.3, 0.6), point(drive_x - 1.4, 0.6) })
		end
		return h
	end
	local F = {
		id = id,
		args = args,
		lit = lit,
		land = land,
		add = add,
		ground = ground,
		building = building,
		frame = frame,
		height = height,
		plant = plant,
	}
	-- The block's own ground, which buildings sit on. `opts`: lift over the
	-- street, drape_lift over the terrain when draped, items, and sink =
	-- false to leave the terrain alone under it and the rest of the block's
	-- grounds (when draped), walks (see lib/lot/trodden), holes (plan rings).
	function F.base(ring, surface, trees, cars, opts)
		opts = opts or {}
		local lift = opts.lift or LIFT
		local extra = nil
		if opts.items or opts.walks or opts.holes then
			extra = { items = opts.items, walks = opts.walks, holes = opts.holes }
		end
		if opts.sink == false then
			sinking = false
		end
		local e = add(ground(ring, lift, surface, 0, trees, cars, true, extra), "Ground", 0)
		block_ground, block_lift = e.kind.outline, lift
		if draping and opts.drape_lift then
			e.kind.lift = opts.drape_lift
			block_lift = opts.drape_lift
		end
		return e
	end
	-- A house and its garage on a lot.
	local function house(lot)
		local point = frame(lot)
		local h = yard(lot)
		building(h.footprint, h.facade, point(lot.width / 2, 0), nil, true)
		if h.garage then
			building(h.garage.footprint, h.garage.facade, point(lot.width / 2, 0))
		end
	end
	function F.house(lot)
		house(lot)
	end
	-- A ground the terrain is not sunk under.
	function F.unsunk(e)
		if draping then
			unsunk[e.id] = true
		end
	end
	-- Read the streets again, after a district drew some.
	function F.refresh()
		streets = net.paths()
	end
	function F.waters()
		F.found = F.found or waters()
		return F.found
	end
	for _, block in blocks do
		local ring = block.corners
		sinking = true
		if LAYOUT[district] then
			require(LAYOUT[district]).layout(F, ring)
			flush()
			continue
		end
		local base, trees = SURFACE[district][1], SURFACE[district][2]
		local cars = if base == "parking" then 0.55 else 0
		local block = F.base(ring, base, trees, cars)
		if district == "park" then
			-- Trees and bushes in clumps, thinning toward the street; the
			-- paths' walks keep them off the paths.
			plant({ outline = ring, mix = "park", edge = 6, clumps = 0.5 }, "Park planting")
		end
		if district == "park" then
			-- Paths from the corners of the longest sides through the middle.
			-- Where they meet in the middle, each path is cut back to
			-- the ones before it, so no two lie one on the other.
			local n = #ring
			local middle = plan.middle(ring)
			local laid = {}
			for _, i in { 0, n // 4, n // 2, n * 3 // 4 } do
				local stop = ring[i + 1]
				local side = v.scale(v.right(v.unit(v.sub(stop, middle))), 1.2)
				local strip = { v.add(middle, side), v.add(stop, side), v.sub(stop, side), v.sub(middle, side) }
				-- Walked from the block's edge (its sidewalk) to the middle,
				-- where the paths meet.
				local walks = { { points = { stop, middle }, width = 2.4, kind = "path" } }
				local pieces = if #laid > 0 then geo.boolean({ strip }, laid, "difference") else { strip }
				for _, piece in pieces do
					if math.abs(geo.area(piece)) > 0.5 then
						add(ground(piece, 0.12, "gravel", 0, 0, 0, false, { walks = walks }), "Path", 0)
						walks = nil
					end
				end
				laid[#laid + 1] = strip
			end
		elseif district == "parking" and math.abs(geo.area(ring)) >= GARAGE_AREA then
			-- A multi-storey car park; the rest stays surface parking.
			local corners = garage_lot(ring)
			if corners then
				building(corners, garage_facade(`{id}-{#made + 1}`, lit), corners[1], { garage = {} })
				-- The aisles go round the car park and reach its entry: the
				-- middle of its longest wall, 1.5 m out (lib/building/garage),
				-- and run along that wall, 1.5 m out, past its stair door.
				local long = geo.longest(corners)
				local a, b = corners[long], corners[long % #corners + 1]
				local middle = v.scale(v.add(a, b), 0.5)
				local out = v.right(v.unit(v.sub(b, a)))
				if v.dot(out, v.sub(middle, plan.middle(corners))) < 0 then
					out = v.scale(out, -1)
				end
				local door = v.add(middle, v.scale(out, 1.5))
				local front = { v.add(a, v.scale(out, 1.5)), v.add(b, v.scale(out, 1.5)) }
				block.kind.walks = aisles.walks(ring, { corners }, { door }, { front })
				-- The surface lot stops at the car park: no bays, stripes or
				-- parked cars under or in its walls.
				local hole = {}
				for _, c in corners do
					hole[#hole + 1] = { c[1], block.kind.outline[1][2], c[2] }
				end
				block.kind.holes = block.kind.holes or {}
				table.insert(block.kind.holes, hole)
			end
		end
		-- What stands on each lot, and lots left without a building, for the
		-- block's inside (lib/lot/backs).
		local placed, keep = {}, {}
		for _, lot in lots(ring, district, nil, height) do
			local point, rect = frame(lot)
			local footprint
			if district == "houses" then
				house(lot)
				continue
			elseif district == "industrial" then
				local p = plan.PLAN.industrial
				local setback, gap = p[3], p[4]
				local deep = (lot.depth - setback - 4) * range(0.7, 1)
				local yard_ring = rect(0.5, lot.width - 0.5, 0.5, setback - 0.5)
				add(ground(yard_ring, 0.12, "parking", 0, 0, 0.4), "Yard", 0)
				footprint = rect(gap, lot.width - gap, setback, setback + deep)
			else
				footprint = rect(0, lot.width, 0, lot.depth * range(0.65, 1))
			end
			-- Now and then downtown leaves a lot as parking: with `garages`, a
			-- car park building where the lot is large enough.
			if district == "downtown" and math.random() < 0.08 then
				if args.garages and lot.width >= 20 and lot.depth >= 18 then
					building(footprint, garage_facade(`{id}-{#made + 1}`, lit), point(lot.width / 2, 0), { garage = {} })
				else
					add(ground(lot.corners, 0.12, "parking", 0, 0, 0.6), "Parking", 0)
				end
				keep[#keep + 1] = lot.corners
			else
				-- Its first wall is the lot's street edge: the front.
				local f = facade(district, lit, footprint)
				f.front = 0
				building(footprint, f, point(lot.width / 2, 0))
				placed[#placed + 1] = { footprint = footprint, lot = lot }
			end
		end
		if district == "midtown" or district == "downtown" then
			backs.court(F, ring, placed, district, keep)
		end
		flush()
	end
	for _, entity in made do
		if map.has(entity.id) then
			net.fail(`\`{entity.id}\` is already in use`)
		end
	end
	if land and map.has(land) then
		local surfaces = {}
		for _, entity in made do
			if entity.kind.type == "ground" and not unsunk[entity.id] then
				-- A ground's holes (a pond it goes round) keep their terrain.
				local holes = entity.kind.holes
				surfaces[#surfaces + 1] = if holes and #holes > 0
					then { outline = entity.kind.outline, holes = holes }
					else entity.kind.outline
			end
		end
		if #surfaces > 0 then
			terrain.under(land, surfaces, 0.35)
		end
	end
	-- On draped ground a building sits on the lowest of it, now the terrain
	-- has sunk.
	if draping then
		for _, entity in made do
			local at = seats[entity.id]
			if at then
				local ring, heights = {}, {}
				for i, p in at.outline do
					ring[i] = { p[1], p[3] }
					heights[i] = p[2]
				end
				local any = false
				local function draped(p)
					if terrain.ground(p[1], p[2]) ~= nil then
						any = true
					end
					return drape.height(ring, heights, at.lift, EASE, p, surface(at.outline, p[1], p[2]))
				end
				local y, low
				if at.house then
					y, low = house_seating(entity.kind.footprint, entity.kind.facade, fronts[entity.id], draped)
				else
					y, low = seating(entity.kind.footprint, fronts[entity.id], draped)
				end
				if any and y then
					entity.transform.translation[2] = y + 0.02
					entity.kind.plinth = plinth(y, low)
					entity.kind.grade = grade(entity.kind.footprint, y, draped)
				end
			end
		end
	end
	address(made, fronts)
	for _, entity in made do
		map.put(entity)
	end
end
