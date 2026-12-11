-- Street addresses for the buildings `city_fill` places: `address = {street,
-- number}` on each. The street is the one nearest the building's front: its
-- road's name, or for a road keeping the default name `Road`, its ID without
-- the `-N` of a split piece (pieces of one road are one street). Numbers rise
-- along the street from its start, 2 apart per ~10 m of frontage: odd on the
-- left, even on the right (looking along the road from its `from` end, the
-- right being where vec.right points), never repeated on one side within a
-- fill.
--   require("lot/address")(made, fronts)
--       made: the entities a fill makes; fronts: building ID -> plan [x, z]
local v = require("@std/vec")
local net = require("ops/net")
local edit = require("ops/edit")

-- Meters of frontage per number on one side.
local STEP = 10

-- `roads`: every road ID on the map. A piece cut off a road is named
-- `<road>-N`, and pieces are cut again, so climb while the shorter ID is a
-- road too, then drop the `-N` the road op gives its first pieces.
local function street_of(e, roads)
	local name = e.name
	if type(name) == "string" and name ~= "" and name ~= "Road" then
		return name
	end
	local id = e.id
	while true do
		local up = string.match(id, "^(.+)%-%d+$")
		if up and roads[up] then
			id = up
		else
			break
		end
	end
	return edit.base(id)
end

local function length(points)
	local total = 0
	for i = 1, #points - 1 do
		total += v.length(v.sub(v.ground(points[i + 1]), v.ground(points[i])))
	end
	return total
end

-- Each street's pieces chained from its start: piece ID -> meters along the
-- street where the piece begins.
local function chain(paths, roads)
	local streets = {}
	for _, path in paths do
		local key = street_of(path.entity, roads)
		streets[key] = streets[key] or {}
		table.insert(streets[key], path)
	end
	local start = {}
	for _, pieces in streets do
		table.sort(pieces, function(a, b)
			return a.id < b.id
		end)
		local from, ends = {}, {}
		for _, piece in pieces do
			from[piece.entity.kind.from] = from[piece.entity.kind.from] or piece
			ends[piece.entity.kind.to] = true
		end
		local offset = 0
		local function follow(piece)
			while piece and start[piece.id] == nil do
				start[piece.id] = offset
				offset += length(piece.points)
				piece = from[piece.entity.kind.to]
			end
		end
		for _, piece in pieces do
			if not ends[piece.entity.kind.from] then
				follow(piece)
			end
		end
		-- Loops have no start: begin at the lowest ID.
		for _, piece in pieces do
			follow(piece)
		end
	end
	return start
end

return function(made, fronts)
	local paths = net.paths()
	if #paths == 0 then
		return
	end
	local roads = {}
	for _, e in map.list("road") do
		roads[e.id] = true
	end
	local start = chain(paths, roads)
	-- Where each building fronts: street, side and meters along it.
	local found = {}
	for _, entity in made do
		local front = fronts[entity.id]
		if entity.kind.type == "building" and front then
			local best, near = nil, nil
			for _, path in paths do
				local d, t, q = geo.nearest(path.points, front)
				if near == nil or d < near then
					best, near = { path = path, t = t, q = q }, d
				end
			end
			local points = best.path.points
			local i = math.clamp(math.floor(best.t) + 1, 1, #points - 1)
			local a, b = v.ground(points[i]), v.ground(points[i + 1])
			local s = start[best.path.id]
			for j = 1, i - 1 do
				s += v.length(v.sub(v.ground(points[j + 1]), v.ground(points[j])))
			end
			s += v.length(v.sub(v.ground(best.q), a))
			local right = v.dot(v.sub(front, v.ground(best.q)), v.right(v.unit(v.sub(b, a)))) > 0
			found[#found + 1] = { entity = entity, street = street_of(best.path.entity, roads), right = right, s = s }
		end
	end
	table.sort(found, function(x, y)
		if x.street ~= y.street then
			return x.street < y.street
		end
		if x.right ~= y.right then
			return y.right
		end
		if x.s ~= y.s then
			return x.s < y.s
		end
		return x.entity.id < y.entity.id
	end)
	local last = {}
	for _, f in found do
		local side = `{f.street}/{if f.right then 1 else 0}`
		local number = 2 * math.floor(f.s / STEP) + (if f.right then 2 else 1)
		if last[side] and number <= last[side] then
			number = last[side] + 2
		end
		last[side] = number
		f.entity.kind.address = { street = f.street, number = number }
	end
end
