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
