-- The `plaza` district of `city_fill`: the block paved as a square round a
-- fountain or monument, with benches facing it, trees in a ring or in two
-- avenues, a border of trees and lamps, and a kiosk or two. A large block
-- keeps buildings along its two short sides. Everything stands on the one
-- ground as its `items`. Its `walks` run from the middle of each open side
-- (on the block's edge, where the sidewalk is) to a ring round the feature,
-- with a short spur to each bench; nothing else stands on them, and the
-- generator wears trodden lines along them.
--   require("lot/plaza").layout(F, ring)    F: the helpers lib/ops/fill passes
local v = require("@std/vec")
local plan = require("lot/plan")
local spacing = require("@std/spacing")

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

-- Plan distance from p to the segment a-b.
local function gap(p, a, b)
	local ab = v.sub(b, a)
	local t = math.clamp(v.dot(v.sub(p, a), ab) / math.max(v.dot(ab, ab), 1e-9), 0, 1)
	return v.length(v.sub(p, v.add(a, v.scale(ab, t))))
end

-- Widths of the walks: from the edge, round the feature, to a bench.
local SPOKE, RING, SPUR = 3, 2.5, 1.5

function M.layout(F, ring)
	local area = math.abs(geo.area(ring))
	local along, into = plan.grain(ring)
	local centre = plan.middle(ring)
	local built = {}
	if area >= BUILT then
		for _, lot in plan.lots(ring, "plaza", nil, F.height) do
			-- Only lots on the short sides: their fronts run across the grain.
			if math.abs(v.dot(lot.along, along)) < 0.5 then
				built[#built + 1] = lot
			end
		end
	end
	local spokes = {}
	local function free(p, margin)
		for _, s in spokes do
			if gap(p, s.a, s.b) < margin + SPOKE / 2 then
				return false
			end
		end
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
	local room = spacing.new()
	local function put(kind, p, facing, size)
		if #items < MOST and room.keep(kind, p, size) then
			items[#items + 1] = { kind = kind, at = p, facing = plan.degrees(facing), size = size }
		end
	end
	local feature = if math.random() < 0.55 then "fountain" else "monument"
	local size = math.clamp(math.sqrt(area) * 0.05, 2.5, 5)
	put(feature, centre, into, size)
	local near = size + 3
	-- Spokes from the middle of each open side to the ring round the
	-- feature; a side with a building on it has no entrance.
	local around = size + 1.5
	for i = 1, #ring do
		local a, b = ring[i], ring[i % #ring + 1]
		local door = v.scale(v.add(a, b), 0.5)
		local out = v.sub(door, centre)
		if v.length(v.sub(b, a)) >= 12 and v.length(out) > around + 2 then
			local stop = v.add(centre, v.scale(v.unit(out), around))
			local open = true
			for k = 0, 8 do
				local p = v.add(door, v.scale(v.sub(stop, door), k / 8))
				for _, lot in built do
					if plan.inside(grow(lot.corners, SPOKE / 2), p) then
						open = false
					end
				end
			end
			if open then
				spokes[#spokes + 1] = { a = door, b = stop, angle = math.atan2(out[1], out[2]) }
			end
		end
	end
	-- Benches round the feature, facing it.
	local benches = plan.count(6, 8)
	local turn = math.random() * math.pi
	local seats = {}
	for k = 0, benches - 1 do
		-- Nudged round the feature off a walk running out from it.
		for _, nudge in { 0, 0.3, -0.3, 0.6, -0.6 } do
			local angle = turn + k / benches * 2 * math.pi + nudge
			local d = heading(angle)
			local p = v.add(centre, v.scale(d, near))
			local apart = true
			for _, other in seats do
				if v.length(v.sub(heading(other), d)) * near < 2.2 then
					apart = false
				end
			end
			if apart and free(p, 1) then
				put("bench", p, v.scale(d, -1))
				seats[#seats + 1] = angle
				break
			end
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
	-- The ring round the feature passes through every spoke's and bench
	-- spur's end, so they meet it exactly.
	local walks = {}
	local angles = {}
	for k = 0, 11 do
		angles[#angles + 1] = k / 12 * 2 * math.pi
	end
	for _, s in spokes do
		angles[#angles + 1] = s.angle % (2 * math.pi)
		walks[#walks + 1] = { points = { s.a, s.b }, width = SPOKE, kind = "plaza" }
	end
	for _, angle in seats do
		local d = heading(angle)
		angles[#angles + 1] = angle % (2 * math.pi)
		local seat = v.add(centre, v.scale(d, near - 0.6))
		walks[#walks + 1] = { points = { v.add(centre, v.scale(d, around)), seat }, width = SPUR, kind = "plaza" }
	end
	table.sort(angles)
	local circle = {}
	for _, angle in angles do
		local last = circle[#circle]
		if last == nil or angle - last > 1e-4 then
			circle[#circle + 1] = angle
		end
	end
	local loop = {}
	for _, angle in circle do
		loop[#loop + 1] = v.add(centre, v.scale(heading(angle), around))
	end
	loop[#loop + 1] = loop[1]
	walks[#walks + 1] = { points = loop, width = RING, kind = "plaza" }
	F.base(ring, "plaza", 0, 0, { items = items, walks = walks })
	for _, lot in built do
		local point, rect = F.frame(lot)
		local footprint = rect(0, lot.width, 0, lot.depth * plan.range(0.7, 1))
		F.building(footprint, plan.facade("midtown", F.lit), point(lot.width / 2, 0))
	end
end

return M
