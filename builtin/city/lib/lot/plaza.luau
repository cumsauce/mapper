-- The `plaza` district of `city_fill`: the block paved as a square round a
-- fountain or monument, with benches facing it, trees in a ring or in two
-- avenues, a border of trees and lamps, and a kiosk or two. A large block
-- keeps buildings along its two short sides. Everything stands on the one
-- ground as its `items`.
--   require("lot/plaza").layout(F, ring)    F: the helpers lib/ops/fill passes
local v = require("vec")
local plan = require("lot/plan")

local M = {}

-- Blocks of this many square meters keep buildings on their short sides.
local BUILT = 7500
local MOST = 400

-- A quad grown by `by` meters each way.
local function grow(quad, by)
	local middle = plan.middle(quad)
	local out = {}
	for i, p in quad do
		out[i] = v.add(p, v.scale(v.unit(v.sub(p, middle)), by * 1.42))
	end
	return out
end

-- The ring wound with positive area, as geo.inset wants it.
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

-- Points every `spacing` meters round a ring, starting half a spacing in.
local function round(ring, spacing)
	local out = {}
	local total = plan.perimeter(ring)
	local s = spacing / 2
	while s < total and #out < 200 do
		out[#out + 1] = plan.around(ring, s)
		s += spacing
	end
	return out
end

local function heading(a)
	return { math.sin(a), math.cos(a) }
end

function M.layout(F, ring)
	local area = math.abs(geo.area(ring))
	local along, into = plan.grain(ring)
	local centre = plan.middle(ring)
	local built = {}
	if area >= BUILT then
		for _, lot in plan.lots(ring, "plaza") do
			-- Only lots on the short sides: their fronts run across the grain.
			if math.abs(v.dot(lot.along, along)) < 0.5 then
				built[#built + 1] = lot
			end
		end
	end
	local function free(p, margin)
		for _, d in { { 0, 0 }, { margin, 0 }, { -margin, 0 }, { 0, margin }, { 0, -margin } } do
			if not plan.inside(ring, v.add(p, d)) then
				return false
			end
		end
		for _, lot in built do
			if plan.inside(grow(lot.corners, margin), p) then
				return false
			end
		end
		return true
	end
	local items = {}
	local function put(kind, p, facing, size)
		if #items < MOST then
			items[#items + 1] = { kind = kind, at = p, facing = plan.degrees(facing), size = size }
		end
	end
	local feature = if math.random() < 0.55 then "fountain" else "monument"
	local size = math.clamp(math.sqrt(area) * 0.05, 2.5, 5)
	put(feature, centre, into, size)
	local near = size + 3
	-- Benches round the feature, facing it.
	local benches = plan.count(6, 8)
	local turn = math.random() * math.pi
	for k = 0, benches - 1 do
		local d = heading(turn + k / benches * 2 * math.pi)
		local p = v.add(centre, v.scale(d, near))
		if free(p, 1) then
			put("bench", p, v.scale(d, -1))
		end
	end
	-- Kiosks just past the benches, facing out.
	for _ = 1, plan.count(1, 2) do
		local d = heading(math.random() * 2 * math.pi)
		local p = v.add(centre, v.scale(d, near + 5))
		if free(p, 2) then
			put("kiosk", p, d)
		end
	end
	-- Trees in a ring round the middle, or in two avenues along the grain.
	if math.random() < 0.5 then
		local r = near + 9
		local count = math.max(6, math.floor(2 * math.pi * r / 9))
		for k = 0, count - 1 do
			local p = v.add(centre, v.scale(heading(k / count * 2 * math.pi), r))
			if free(p, 2) then
				put("tree", p, along)
			end
		end
	else
		local reach = math.sqrt(area) / 2
		for _, side in { -1, 1 } do
			local s = -reach
			while s <= reach do
				local p = v.add(centre, v.add(v.scale(along, s), v.scale(into, side * (near + 7))))
				if free(p, 2) then
					put("tree", p, along)
				end
				s += 8
			end
		end
	end
	-- A border: lamps near the edge and trees a little further in.
	local wound = positive(ring)
	local lamps = geo.inset(wound, 3)
	if lamps then
		for _, p in round(lamps, 20) do
			if free(p, 1) then
				put("lamp", p, v.sub(centre, p))
			end
		end
	end
	local border = geo.inset(wound, 6.5)
	if border then
		for _, p in round(border, 10) do
			if free(p, 2) and v.length(v.sub(p, centre)) > near + 4 then
				put("tree", p, along)
			end
		end
	end
	F.base(ring, "plaza", 0, 0, { items = items })
	for _, lot in built do
		local point, rect = F.frame(lot)
		local footprint = rect(0, lot.width, 0, lot.depth * plan.range(0.7, 1))
		F.building(footprint, plan.facade("midtown", F.lit), point(lot.width / 2, 0))
	end
end

return M
