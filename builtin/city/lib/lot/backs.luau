-- The inside of a perimeter block for `city_fill` (midtown and downtown):
-- buildings front the street, and what lies behind them is laid out the way
-- perimeter blocks are, rather than left as the block's bare paving. Behind
-- each building its own yard, reaching back up to half way to the building
-- opposite (backs stand about 21 m apart where the block allows): in midtown
-- a fenced back yard (grass or paving) with a bin store against the back
-- wall, now and then a washing line, a tree or a shed; downtown a paved
-- service yard with dumpsters or a bin store against the back wall, and now
-- and then a few parking bays past them. What is left in the middle becomes
-- a shared garden or court (trees round its edge, benches, a picnic table,
-- bike racks, lamps, washing lines in midtown) or, when large and wide
-- enough, a parking court. Slivers stay the block's base.
-- Yards lie at lift YARD and never overlap each other; the middle lies at
-- MIDDLE: both over the block's base (fill's LIFT), so no two grounds of one
-- lift share area. Items keep 1.5 m apart and 1 m off the buildings, but
-- for bins, which stand with their backs to a back wall.
--   require("lot/backs").court(F, ring, placed, district, keep)
--     F: the helpers lib/ops/fill passes (add, ground, frame)
--     placed: { {footprint = plan ring, lot = plan.lots entry} }
--     keep: plan rings to leave alone (lots left as parking), optional
local v = require("@std/vec")
local net = require("ops/net")
local plan = require("lot/plan")

local M = {}

-- Lifts over the street: back and service yards, and the middle of the block.
local YARD, MIDDLE = 0.14, 0.15
-- The interior keeps EDGE off the block's edge and GROW off the buildings.
local EDGE, GROW = 1, 0.3
-- Pieces smaller than LEAST square meters, or thinner than twice THIN, stay base.
local LEAST, THIN = 12, 1
-- Items stand at least APART meters apart, and NEAR off a building.
local APART, NEAR = 1.5, 1
-- A parking court needs this much area and this half width.
local PARKING_AREA, PARKING_HALF = 600, 8

-- The plan radius each item kind keeps clear.
local ROOM = {
	bin_store = 1.2,
	dumpster = 1.1,
	bike_rack = 1.3,
	clothesline = 1.4,
	tree = 1.2,
	bench = 1.1,
	picnic_table = 1.3,
	lamp = 0.4,
	planter = 1.0,
	shed = 1.4,
}

local function range(a, b)
	return a + (b - a) * math.random()
end

-- The ring wound with positive area, as geo.inset and geo.boolean want it.
local function positive(ring)
	if geo.area(ring) >= 0 then
		return ring
	end
	local out = {}
	for i = #ring, 1, -1 do
		out[#out + 1] = ring[i]
	end
	return out
end

-- Boolean output as pieces {outer, holes, area}, largest first, without
-- slivers: too small, or too thin to inset by THIN.
local function pieces(rings)
	local out, holes = {}, {}
	for _, r in rings do
		local a = geo.area(r)
		if a >= LEAST then
			if geo.inset(r, THIN) ~= nil then
				out[#out + 1] = { outer = r, holes = {}, area = a }
			end
		elseif a < -0.5 then
			holes[#holes + 1] = r
		end
	end
	table.sort(out, function(a, b)
		return a.area > b.area
	end)
	for _, h in holes do
		for _, piece in out do
			if plan.inside(piece.outer, h[1]) then
				table.insert(piece.holes, h)
				break
			end
		end
	end
	return out
end

local function within(piece, p)
	if not plan.inside(piece.outer, p) then
		return false
	end
	for _, h in piece.holes do
		if plan.inside(h, p) then
			return false
		end
	end
	return true
end

local DIRS = {}
for k = 0, 7 do
	local a = k * math.pi / 4
	DIRS[k + 1] = { math.cos(a), math.sin(a) }
end

-- A random plan point in a piece's bounds.
local function somewhere(piece)
	local x0, z0, x1, z1 = math.huge, math.huge, -math.huge, -math.huge
	for _, p in piece.outer do
		x0, z0 = math.min(x0, p[1]), math.min(z0, p[2])
		x1, z1 = math.max(x1, p[1]), math.max(z1, p[2])
	end
	return { range(x0, x1), range(z0, z1) }
end

-- A ground's extra fields: its items, and holes where a piece has them.
local function extra(items, piece)
	return { items = net.list(items), holes = if #piece.holes > 0 then piece.holes else nil }
end

function M.court(F, ring, placed, district, keep)
	local inner = geo.inset(positive(ring), EDGE)
	if not inner then
		return
	end
	local feet = {}
	for i, b in placed do
		feet[i] = positive(b.footprint)
	end
	local cut = if #feet > 0 then geo.offset(feet, GROW, "miter") else {}
	for _, k in keep or {} do
		cut[#cut + 1] = positive(k)
	end
	local free = if #cut > 0 then geo.boolean({ inner }, cut, "difference") else { inner }

	-- Items laid so far in the block, for spacing: {p, r}.
	local taken = {}
	local function clear(p, r, wall)
		if not wall then
			local reach = r + NEAR - GROW
			for _, foot in feet do
				if plan.inside(foot, p) then
					return false
				end
				for _, d in DIRS do
					if plan.inside(foot, v.add(p, v.scale(d, reach))) then
						return false
					end
				end
			end
		end
		for _, o in taken do
			if v.length(v.sub(p, o.p)) < math.max(APART, r + o.r) then
				return false
			end
		end
		return true
	end
	local function lay(items, kind, p, facing)
		taken[#taken + 1] = { p = p, r = ROOM[kind] or 1 }
		items[#items + 1] = { kind = kind, at = p, facing = plan.degrees(facing) }
		return true
	end
	-- An item standing free inside a piece, its room clear.
	local function spot(piece, items, kind, p, facing)
		local r = ROOM[kind] or 1
		if kind == "tree" then
			-- A tree is round: any yaw will do, and a random one keeps its
			-- canopy's flat facets from lining up with a wall or fire escape.
			local turn = math.random() * math.pi * 2
			facing = { math.sin(turn), math.cos(turn) }
		end
		if not within(piece, p) then
			return false
		end
		for _, d in DIRS do
			if not within(piece, v.add(p, v.scale(d, r))) then
				return false
			end
		end
		return clear(p, r) and lay(items, kind, p, facing)
	end
	-- A bin with its back to a wall, facing away from it: a bin store's back
	-- lies on its origin, a dumpster stands round its own.
	local function against(piece, items, kind, p, facing)
		local side = v.right(facing)
		local half, d0, d1 = 1.15, 0, 1.0
		if kind == "dumpster" then
			half, d0, d1 = 1.0, -0.8, 0.8
		end
		for _, c in { { -half, d0 }, { half, d0 }, { -half, d1 }, { half, d1 }, { 0, d1 } } do
			if not within(piece, v.add(p, v.add(v.scale(side, c[1]), v.scale(facing, c[2])))) then
				return false
			end
		end
		return clear(p, ROOM[kind], true) and lay(items, kind, p, facing)
	end

	-- How far the open interior runs from p along d, to a building or the edge.
	local function open(p, d)
		for s = 1, 30 do
			local q = v.add(p, v.scale(d, s))
			if not plan.inside(inner, q) then
				return s
			end
			for _, foot in feet do
				if plan.inside(foot, q) then
					return s
				end
			end
		end
		return 30
	end

	-- Yards claimed so far: later yards and the middle are cut from them.
	local claimed = {}
	local function region(quad)
		local got = geo.boolean({ positive(quad) }, free, "intersection")
		if #claimed > 0 then
			got = geo.boolean(got, claimed, "difference")
		end
		return pieces(got)
	end

	-- A midtown back yard, fenced: bins by the back door, a washing line on
	-- the lawn, a tree or a shed at the far end.
	local function back_yard(lot, point, rect, back, deep)
		local w = lot.width
		for _, piece in region(rect(0.1, w - 0.1, back, back + deep)) do
			local items = {}
			if math.random() < 0.7 then
				against(piece, items, "bin_store", point(range(1.4, w - 1.4), back + GROW + 0.05), lot.into)
			end
			if deep >= 5 and math.random() < 0.45 then
				spot(piece, items, "clothesline", point(range(2.5, w - 2.5), back + deep * range(0.45, 0.65)), lot.along)
			end
			if math.random() < 0.35 then
				spot(piece, items, "tree", point(range(2, w - 2), back + deep - 1.8), lot.along)
			end
			if deep >= 6 and math.random() < 0.2 then
				local x = if math.random() < 0.5 then 1.8 else w - 1.8
				spot(piece, items, "shed", point(x, back + deep - 1.7), v.scale(lot.into, -1))
			end
			local surface = if math.random() < 0.7 then "grass" else "paving"
			F.add(F.ground(piece.outer, YARD, surface, range(1.6, 1.8), 0, 0, false, extra(items, piece)), "Back yard", 0)
		end
	end

	-- A downtown service yard: dumpsters or a bin store against the back
	-- wall, and past them now and then a few bays to park in.
	local function service_yard(lot, point, rect, back, deep)
		local w = lot.width
		local strip = math.min(deep, 3.2)
		local park = deep - strip >= 5.5 and w >= 8 and math.random() < 0.5
		local fence = if math.random() < 0.35 then 2 else 0
		for _, piece in region(rect(0.1, w - 0.1, back, back + (if park then strip else deep))) do
			local items = {}
			for _ = 1, plan.count(1, 2) do
				local kind = if math.random() < 0.6 then "dumpster" else "bin_store"
				local y = if kind == "dumpster" then back + GROW + 1.0 else back + GROW + 0.05
				against(piece, items, kind, point(range(1.6, w - 1.6), y), lot.into)
			end
			F.add(F.ground(piece.outer, YARD, "paving", fence, 0, 0, false, extra(items, piece)), "Service yard", 0)
		end
		if park then
			for _, piece in region(rect(0.1, w - 0.1, back + strip, back + deep)) do
				F.add(F.ground(piece.outer, YARD, "parking", 0, 0, range(0.4, 0.8), false, extra({}, piece)), "Yard parking", 0)
			end
		end
	end

	for _, b in placed do
		local lot = b.lot
		local point, rect = F.frame(lot)
		-- The footprint's back, in the lot's frame.
		local back = 0
		for _, p in b.footprint do
			back = math.max(back, v.dot(v.sub(p, lot.corners[1]), lot.into))
		end
		local want = if district == "downtown" then range(5, 9) else range(7, 10.5)
		local room = open(point(lot.width / 2, back), lot.into)
		-- Short of half way, so two yards back to back keep their fences apart.
		local deep = math.max(math.min(want, room / 2 - 0.25), lot.depth - back)
		if deep >= 2 then
			if district == "downtown" then
				service_yard(lot, point, rect, back, deep)
			else
				back_yard(lot, point, rect, back, deep)
			end
			-- Grown a little, so no later fence lies on this one's line.
			claimed[#claimed + 1] = positive(rect(-0.2, lot.width + 0.2, back - 0.2, back + deep + 0.2))
		end
	end

	-- The middle: a shared garden (midtown, and downtown now and then) or a
	-- paved court with planters.
	local function garden(piece)
		local items = {}
		local green = district == "midtown" or math.random() < 0.4
		local middle = plan.middle(piece.outer)
		-- Bike racks near the edge, square to it.
		local edge = geo.inset(piece.outer, 1.6)
		if edge then
			local total = plan.perimeter(edge)
			for _ = 1, math.clamp(math.floor(piece.area / 250), 1, 3) do
				for _ = 1, 4 do
					local s = math.random() * total
					local p = plan.around(edge, s)
					local facing = v.right(v.unit(v.sub(plan.around(edge, s + 0.5), p)))
					if v.dot(facing, v.sub(middle, p)) < 0 then
						facing = v.scale(facing, -1)
					end
					if spot(piece, items, "bike_rack", p, facing) then
						break
					end
				end
			end
		end
		-- Trees round the edge; downtown, planters between them.
		local border = geo.inset(piece.outer, 2.5)
		if border then
			local total, step = plan.perimeter(border), range(7, 10)
			local s = step / 2
			while s < total do
				local p = plan.around(border, s)
				if math.random() < 0.85 then
					spot(piece, items, "tree", p, v.sub(middle, p))
				end
				if not green then
					spot(piece, items, "planter", plan.around(border, s + step / 2), v.sub(middle, p))
				end
				s += step
			end
		end
		-- Benches facing the middle, a picnic table, washing lines in midtown.
		local wanted = {
			{ "bench", math.clamp(math.floor(piece.area / 120), 1, 4) },
			{ "picnic_table", if piece.area > 150 then 1 else 0 },
			{ "clothesline", if district == "midtown" and piece.area > 200 then plan.count(1, 2) else 0 },
		}
		for _, want in wanted do
			for _ = 1, want[2] do
				for _ = 1, 12 do
					local p = somewhere(piece)
					if spot(piece, items, want[1], p, v.sub(middle, p)) then
						break
					end
				end
			end
		end
		-- Lamps a little in from the edge.
		local lamps = geo.inset(piece.outer, 1.2)
		if lamps and piece.area > 120 then
			local total = plan.perimeter(lamps)
			local s = 10
			while s < total do
				local p = plan.around(lamps, s)
				spot(piece, items, "lamp", p, v.sub(middle, p))
				s += 22
			end
		end
		local surface = if green then "grass" else "paving"
		F.add(F.ground(piece.outer, MIDDLE, surface, 0, 0, 0, false, extra(items, piece)), if green then "Garden" else "Court", 0)
	end

	local rest = if #claimed > 0 then geo.boolean(free, claimed, "difference") else free
	for _, piece in pieces(rest) do
		local wide = geo.inset(piece.outer, PARKING_HALF) ~= nil
		local share = if district == "downtown" then 0.55 else 0.3
		if piece.area >= PARKING_AREA and wide and #piece.holes == 0 and math.random() < share then
			F.add(F.ground(piece.outer, MIDDLE, "parking", 0, 0, 0.6, false, extra({}, piece)), "Parking court", 0)
		else
			garden(piece)
		end
	end
end

return M
