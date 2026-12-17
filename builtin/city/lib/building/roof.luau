-- Roofs of a building.
local v = require("@std/vec")
local art = require("@std/art")
local M = {}

-- A gable or hip roof over four corners, its ridge along the longer way.
function M.pitched(d, ring, eaves, facade)
	local function side(i)
		return v.length(v.sub(ring[(i + 1) % 4 + 1], ring[i + 1]))
	end
	local first = (side(0) + side(2) >= side(1) + side(3)) and 0 or 1
	local c = {}
	for i = 0, 3 do
		c[i + 1] = ring[(i + first) % 4 + 1]
	end
	-- The ridge runs between the middles of the short sides.
	local a, b = v.scale(v.add(c[4], c[1]), 0.5), v.scale(v.add(c[2], c[3]), 0.5)
	local along = v.unit(v.sub(b, a))
	local inset = 0
	if facade.roof_shape == "hip" then
		inset = math.min(v.length(v.sub(c[2], c[3])) / 2, v.length(v.sub(b, a)) * 0.45)
	end
	local ridge = eaves + facade.roof_height
	local r = v.at(v.add(a, v.scale(along, inset)), ridge)
	local s = v.at(v.sub(b, v.scale(along, inset)), ridge)
	local e = {}
	for i = 1, 4 do
		e[i] = v.at(c[i], eaves)
	end
	d:quad(facade.roof, { e[1], e[2], s, r }, { 0, 1, 0 })
	d:quad(facade.roof, { e[3], e[4], r, s }, { 0, 1, 0 })
	local ends = inset > 0 and facade.roof or facade.wall
	d:triangle(ends, { e[2], e[3], s }, { along[1], 0.2, along[2] })
	d:triangle(ends, { e[4], e[1], r }, { -along[1], 0.2, -along[2] })
end

local function same(p, q)
	return math.abs(p[1] - q[1]) < 1e-3 and math.abs(p[2] - q[2]) < 1e-3 and math.abs(p[3] - q[3]) < 1e-3
end

-- The faces of a gable roof's ends: the three-cornered faces whose peak no
-- other three-cornered face shares, else the shortest edge's if it has three.
local function gable_ends(faces, ring)
	local three = {}
	for i, f in ipairs(faces) do
		if #f.points == 3 then
			three[#three + 1] = i
		end
	end
	local ends = {}
	for _, i in ipairs(three) do
		local alone = true
		for _, j in ipairs(three) do
			if j ~= i and same(faces[i].points[3], faces[j].points[3]) then
				alone = false
				break
			end
		end
		if alone then
			ends[#ends + 1] = i
		end
	end
	if #ends == 0 then
		local n = #ring
		local short, best = nil, math.huge
		for i, f in ipairs(faces) do
			local a, b = ring[f.edge], ring[f.edge % n + 1]
			local len = v.length(v.sub(b, a))
			if #f.points == 3 and len < best then
				short, best = i, len
			end
		end
		if short then
			ends[1] = short
		end
	end
	return ends
end

-- A gable or hip roof over any footprint (`ring` wound with positive area),
-- from its straight skeleton: each wall's face rises to `roof_height` at the
-- highest point. A gable stands its end faces up as walls. False when the
-- skeleton cannot be had.
function M.skeletal(d, ring, eaves, facade)
	local ok, faces = pcall(geo.skeleton, ring)
	if not ok or #faces == 0 then
		return false
	end
	local top = 0
	for _, f in ipairs(faces) do
		for _, p in ipairs(f.points) do
			top = math.max(top, p[2])
		end
	end
	if top < 1e-4 then
		return false
	end
	local k = facade.roof_height / top
	local walls = {}
	if facade.roof_shape == "gable" then
		for _, i in ipairs(gable_ends(faces, ring)) do
			local f = faces[i]
			local a, b, peak = f.points[1], f.points[2], f.points[3]
			local along = v.unit({ b[1] - a[1], b[3] - a[3] })
			local s = (peak[1] - a[1]) * along[1] + (peak[3] - a[3]) * along[2]
			local foot = { a[1] + along[1] * s, peak[2], a[3] + along[2] * s }
			-- Every face meeting at the peak follows it out to the wall.
			for _, g in ipairs(faces) do
				for n, p in ipairs(g.points) do
					if same(p, peak) then
						g.points[n] = foot
					end
				end
			end
			walls[i] = true
		end
	end
	local function lift(p)
		return { p[1], eaves + p[2] * k, p[3] }
	end
	for i, f in ipairs(faces) do
		local a, b = ring[f.edge], ring[f.edge % #ring + 1]
		local inward = v.right(v.unit(v.sub(b, a)))
		if walls[i] then
			local p = f.points
			d:triangle(facade.wall, { lift(p[1]), lift(p[2]), lift(p[3]) }, { -inward[1], 0.2, -inward[2] })
		else
			local plan = {}
			for n, p in ipairs(f.points) do
				plan[n] = { p[1], p[3] }
			end
			local toward = { -inward[1] * k, 1, -inward[2] * k }
			for _, t in ipairs(geo.triangulate(plan)) do
				d:triangle(
					facade.roof,
					{ lift(f.points[t[1]]), lift(f.points[t[2]]), lift(f.points[t[3]]) },
					toward
				)
			end
		end
	end
	return true
end

-- Plant on a flat roof, from the generic art: a stair hut, a water tank on
-- a mid-rise roof, condensers, vents and a dish, seeded by the building's
-- ID, kept apart and inside the parapet, square to the roof's longest side.
function M.plant(ctx, built, e, ring, roof, facade)
	local usable = geo.inset(ring, 1.2)
	if usable == nil then
		return
	end
	local area = math.abs(geo.area(usable))
	if area < 12 then
		return
	end
	local long = geo.longest(usable)
	local along = v.unit(v.sub(usable[long % #usable + 1], usable[long]))
	local into = v.right(along)
	local state = geo.seed(e.id .. "/roof")
	local function random()
		state = (state * 1103515245 + 12345) % 2147483648
		return state / 2147483648
	end
	local wanted = {}
	if area > 70 then
		wanted[#wanted + 1] = "stair_hut"
	end
	if facade.floors >= 4 and facade.floors <= 14 and area > 110 and random() < 0.6 then
		wanted[#wanted + 1] = "water_tank"
	end
	for _ = 1, math.clamp(math.floor(area / 120 + random() * 2), 1, 6) do
		wanted[#wanted + 1] = "ac_unit"
	end
	for _ = 1, math.floor(random() * 2.2) do
		wanted[#wanted + 1] = "vent_stack"
	end
	if random() < 0.45 then
		wanted[#wanted + 1] = "satellite_dish"
	end
	local lo, hi = { math.huge, math.huge }, { -math.huge, -math.huge }
	for _, p in usable do
		lo = { math.min(lo[1], p[1]), math.min(lo[2], p[2]) }
		hi = { math.max(hi[1], p[1]), math.max(hi[2], p[2]) }
	end
	local taken = {}
	for k, name in wanted do
		local size = art.size(name)
		local half = { size[1] / 2 + 0.3, size[3] / 2 + 0.3 }
		local reach = math.sqrt(half[1] ^ 2 + half[2] ^ 2)
		for _ = 1, 24 do
			local p = { lo[1] + (hi[1] - lo[1]) * random(), lo[2] + (hi[2] - lo[2]) * random() }
			local fits = true
			for _, c in { { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } } do
				local q = v.add(p, v.add(v.scale(along, c[1] * half[1]), v.scale(into, c[2] * half[2])))
				if not geo.inside(q, usable) then
					fits = false
					break
				end
			end
			for _, t in taken do
				if fits and v.length(v.sub(p, t.p)) < reach + t.reach then
					fits = false
				end
			end
			if fits then
				taken[#taken + 1] = { p = p, reach = reach }
				local facing = if random() < 0.5 then into else v.scale(into, -1)
				art.stand_in(ctx, built, name, `{e.id}#r{k}`, { p[1], roof, p[2] }, facing, e.group)
				break
			end
		end
	end
end

return M
