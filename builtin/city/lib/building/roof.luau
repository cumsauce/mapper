-- Roofs of a building.
local v = require("vec")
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

-- Boxes of plant standing well inside a flat roof.
function M.clutter(d, e, ring, roof)
	local n = #ring
	local middle = { 0, 0 }
	for _, p in ipairs(ring) do
		middle = v.add(middle, v.scale(p, 1 / n))
	end
	for i = 0, math.min(n, 4) - 1 do
		local corner = ring[i + 1]
		local seed = geo.seed(e.id .. "/roof" .. i)
		local size = 0.7 + (seed % 100) / 90
		local p = v.add(middle, v.scale(v.sub(corner, middle), 0.25 + (seed % 37) / 90))
		if v.length(v.sub(corner, middle)) < size * 3 then
			continue
		end
		local box = {}
		for k, q in ipairs({ { -1, -1 }, { 1, -1 }, { 1, 1 }, { -1, 1 } }) do
			box[k] = v.add(p, v.scale(q, size))
		end
		local top = roof + size * 1.1
		for k = 1, 4 do
			local a, b = box[k], box[k % 4 + 1]
			local out = v.sub(v.scale(v.add(a, b), 0.5), p)
			d:wall("#8b8d8f", a, b, roof, top, out)
		end
		d:floor("#6f7275", box, top)
	end
end

return M
