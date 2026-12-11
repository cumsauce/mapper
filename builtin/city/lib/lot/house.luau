-- The layout of one house lot: which American house type stands on it, and
-- where its walls, garage, driveway and back garden go. A type sets the roof,
-- porch, garage and chimney together:
--   ranch       long and low, a low hip or gable roof, picture windows, an
--               attached garage at one end
--   cape        a small storey under a steep side gable, a chimney at an end
--   colonial    two storeys under a side gable, a canopy over the central
--               door, a chimney at a gable end, sometimes a garage
--   foursquare  a near-square two storeys under a hip roof, a full-width
--               porch on posts
--   bungalow    one storey, deeper than wide so its gable faces the street,
--               a full-width porch
--
--   local house = require("lot/house")
--   house.plan(lot, point, rect, setback, gap, range, pick, lit) ->
--     { facade, footprint, garage = nil | { footprint, facade }, drive, garden_from }
--   `point(x, y)` and `rect(x0, x1, y0, y1)` build the lot's frame (x across
--   the frontage, y from the street); range and pick are lot/plan's. Each
--   footprint's first edge faces the street (`front = 0`); the garage shares
--   the house's high-x wall, the driveway runs from the street to its door.
local plan = require("lot/plan")

local M = {}

-- Width and depth ranges, the narrowest width and shallowest depth a type
-- shrinks to, and how often it is picked where it fits.
local TYPES = {
	ranch = { wide = { 11, 14 }, deep = { 7.5, 9.5 }, least = { 10, 6.5 }, weight = 3 },
	cape = { wide = { 8, 9 }, deep = { 7, 8 }, least = { 7, 6 }, weight = 2 },
	colonial = { wide = { 9, 11 }, deep = { 7, 8.5 }, least = { 8.5, 6.5 }, weight = 3 },
	foursquare = { wide = { 8, 9 }, deep = { 8, 9 }, least = { 7.5, 7.5 }, weight = 2 },
	bungalow = { wide = { 7.5, 8.5 }, deep = { 10, 12 }, least = { 7, 9 }, weight = 2 },
}
local ORDER = { "ranch", "cape", "colonial", "foursquare", "bungalow" }

-- A driveway lane beside a house with no garage, and its clearance.
local LANE, LANE_EDGE = 2.8, 0.8
-- The least back garden, and the shallowest a house is squeezed to.
local GARDEN, SHALLOW = 3, 4.5

local POSTS = { "#e8e4dc", "#d8d2c6", "#6b5a48" }

local function weighted(names, range)
	local total = 0
	for _, name in names do
		total += TYPES[name].weight
	end
	local at = range(0, total)
	for _, name in names do
		at -= TYPES[name].weight
		if at <= 0 then
			return name
		end
	end
	return names[#names]
end

local function porch(f, width, depth, pick)
	f.porch = { width = width, depth = depth, roof = f.roof, posts = pick(POSTS) }
end

-- The facade of a house type, from the houses district's.
local function facade(kind, wide, range, pick, lit)
	local f = plan.facade("houses", lit)
	f.front = 0
	f.fittings = { window_ac = range(0, 0.1), lamp = true }
	if kind == "ranch" then
		f.floors = 1
		f.roof_shape = pick({ "hip", "gable" })
		f.roof_height = range(1.3, 1.9)
		f.bay = 3.2
		f.window_width = 2
		f.window_height = 1.4
		f.chimney = math.random() < 0.5
		if math.random() < 0.3 then
			porch(f, 2.6, 1.2, pick)
		end
	elseif kind == "cape" then
		f.floors = 1
		f.roof_shape = "gable"
		f.roof_height = range(3.2, 4)
		f.window_width = 1
		f.window_height = 1.4
		f.chimney = math.random() < 0.7
	elseif kind == "colonial" then
		f.floors = 2
		f.roof_shape = "gable"
		f.roof_height = range(2.2, 2.8)
		f.bay = 2.6
		f.window_width = 1
		f.window_height = 1.5
		f.chimney = math.random() < 0.7
		porch(f, 2.6, 1.4, pick)
	elseif kind == "foursquare" then
		f.floors = 2
		f.roof_shape = "hip"
		f.roof_height = range(2.4, 3)
		f.window_width = 1.1
		f.window_height = 1.5
		f.chimney = math.random() < 0.4
		porch(f, wide - 0.4, 2.4, pick)
	else
		f.floors = 1
		f.roof_shape = "gable"
		f.roof_height = range(2, 2.6)
		f.window_width = 1.4
		f.window_height = 1.4
		f.chimney = math.random() < 0.4
		porch(f, wide - 0.4, range(2.2, 2.6), pick)
	end
	return f
end

-- An attached garage's facade, matching the house's walls and roof.
local function garage_facade(house, range, lit)
	local g = {
		lit = lit,
		front = 0,
		floors = 1,
		ground_height = 2.8,
		shopfront = false,
		parapet = 0,
		recess = 0,
		window_width = 0,
		wall = house.wall,
		ground = house.wall,
		roof = house.roof,
		fittings = { garage_door = true },
	}
	if math.random() < 0.3 then
		g.roof_shape = "flat"
		g.parapet = 0.3
	else
		g.roof_shape = house.roof_shape
		g.roof_height = range(1.1, 1.3)
	end
	return g
end

function M.plan(lot, point, rect, setback, gap, range, pick, lit)
	local side = gap / 2
	local span = lot.width - gap
	-- Room in front of the back garden, and the most a house may take.
	local room = lot.depth - setback - GARDEN
	local hard = lot.depth - setback - 0.5
	local gw, gd = range(3.4, 3.8), range(6, 6.5)
	-- Width left for a house beside a garage, or beside a bare lane.
	local by_garage = span - gw
	local by_lane = lot.width - LANE - LANE_EDGE - 0.4 - side

	local fits = {}
	for _, name in ORDER do
		local t = TYPES[name]
		local width_room = if name == "ranch" then by_garage else by_lane
		if width_room >= t.least[1] and math.max(room, SHALLOW) >= t.least[2] * 0.85 then
			fits[#fits + 1] = name
		end
	end
	local kind = if #fits > 0 then weighted(fits, range) else "cape"
	local t = TYPES[kind]

	local garaged = kind == "ranch" or (kind == "colonial" and math.random() < 0.35 and by_garage >= t.least[1])
	local width_room = if garaged then by_garage else by_lane
	local wide = math.min(range(t.wide[1], t.wide[2]), math.max(width_room, 6))
	local deep = range(t.deep[1], t.deep[2])
	if kind == "ranch" then
		-- Long and low: at least 1.8 times as wide as deep.
		deep = math.min(deep, wide / 1.8)
	end
	deep = math.min(deep, math.max(room, SHALLOW), hard)

	local f = facade(kind, wide, range, pick, lit)
	local y0, y1 = setback, setback + deep
	local garden_from = y1 + 0.5
	local garage, drive
	if garaged then
		local slack = math.max(0, span - wide - gw)
		local x0 = side + slack * range(0, 0.5)
		local x1 = x0 + wide
		local gy0 = y0 + pick({ 0, 0.5 })
		local gy1 = gy0 + math.min(gd, math.max(5, lot.depth - GARDEN - gy0))
		gy1 = math.min(gy1, lot.depth - 0.5)
		garage = { footprint = rect(x1, x1 + gw, gy0, gy1), facade = garage_facade(f, range, lit) }
		drive = rect(x1 + 0.2, x1 + gw - 0.2, 0, gy0)
		garden_from = math.max(y1, gy1) + 0.5
		return { facade = f, footprint = rect(x0, x1, y0, y1), garage = garage, drive = drive, garden_from = garden_from }
	end
	local lane0 = lot.width - LANE - LANE_EDGE
	local slack = math.max(0, lane0 - 0.4 - side - wide)
	local x0 = side + slack * range(0.1, 0.6)
	-- A house kept wide on a narrow lot may reach into the lane: the drive
	-- then starts at its wall, never inside it.
	local from = math.max(lane0, x0 + wide + 0.3)
	drive = rect(from, math.max(lot.width - LANE_EDGE, from + 0.6), 0, setback + 5)
	return { facade = f, footprint = rect(x0, x0 + wide, y0, y1), drive = drive, garden_from = garden_from }
end

return M
