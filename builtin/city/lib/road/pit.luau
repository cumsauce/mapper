-- Pits sunk into a road's surface: a profile's `pits` leave the driving
-- surface out over a rectangle of surface meters and line the hole with a
-- dark box (walls and floor, all colliding). The side walls start `slot`
-- meters under the surface, so panels flush with the road can slide out
-- under the kerbs; a game moves the panels (they are not part of the map).
--
--   local pit = require("road/pit")
--   pit.of(profile, length) -> {Pit}
--       Pit = {s = {a, b}, x = {left, right}, depth, slot, material}
--   pit.cut(pits, a, b) -> {{a, b, inside: Pit?}}
--       [a, b] split at the pits' ends, each piece with the pit it lies in.
--   pit.outside(p, half) -> {{x0, x1}}
--       the across ranges of a surface of half width `half` a pit leaves.
--   pit.draw(d, ax, pits)
--       the pits' walls and floors.
local axis = require("road/axis")
local pgeo = require("road/profile_geo")

local M = {}

local point = axis.point

M.MATERIAL = "#151617"

function M.of(profile, length)
	local half = pgeo.width(profile) / 2
	local out = {}
	for _, p in profile.pits or {} do
		local function along(s)
			if s < 0 then
				return length + s
			end
			return s
		end
		local s = { along(p.along[1]), along(p.along[2]) }
		local x = if p.across then { p.across[1], p.across[2] } else { -half, half }
		table.insert(out, {
			s = { math.min(s[1], s[2]), math.max(s[1], s[2]) },
			x = { math.max(math.min(x[1], x[2]), -half), math.min(math.max(x[1], x[2]), half) },
			depth = p.depth or 6,
			slot = p.slot or 0,
			material = p.material or M.MATERIAL,
		})
	end
	return out
end

function M.cut(pits, a, b)
	local cuts = { a, b }
	for _, p in pits do
		for _, s in p.s do
			if s > a and s < b then
				table.insert(cuts, s)
			end
		end
	end
	table.sort(cuts)
	local out = {}
	for k = 1, #cuts - 1 do
		local s0, s1 = cuts[k], cuts[k + 1]
		if s1 - s0 > 1e-4 then
			local middle = (s0 + s1) / 2
			local inside = nil
			for _, p in pits do
				if middle > p.s[1] and middle < p.s[2] then
					inside = p
				end
			end
			table.insert(out, { s0, s1, inside })
		end
	end
	return out
end

function M.outside(p, half)
	local out = {}
	if p.x[1] > -half + 1e-4 then
		table.insert(out, { -half, p.x[1] })
	end
	if p.x[2] < half - 1e-4 then
		table.insert(out, { p.x[2], half })
	end
	return out
end

-- The plan outline ([x, z] corners) of every pit cut in a network's roads: where the ground
-- under them opens.
function M.rings(net)
	local out = {}
	for _, road in net.roads do
		for _, p in M.of(road.profile, road.axis.length) do
			local stations = axis.span(road.axis, p.s[1], p.s[2])
			local ring = {}
			for k = 1, #stations do
				local q = point(stations[k], p.x[1], 0)
				ring[#ring + 1] = { q[1], q[3] }
			end
			for k = #stations, 1, -1 do
				local q = point(stations[k], p.x[2], 0)
				ring[#ring + 1] = { q[1], q[3] }
			end
			out[#out + 1] = ring
		end
	end
	return out
end

function M.draw(d, ax, pits)
	for _, p in pits do
		local stations = axis.span(ax, p.s[1], p.s[2])
		local x0, x1 = p.x[1], p.x[2]
		local low, top = -p.depth, -p.slot
		for k = 1, #stations - 1 do
			local w0, w1 = stations[k], stations[k + 1]
			local right = { -w0.d[2], 0, w0.d[1] }
			-- Side walls (facing into the pit) and the floor.
			d:quad(p.material, { point(w0, x0, low), point(w1, x0, low), point(w1, x0, top), point(w0, x0, top) }, right)
			d:quad(p.material, { point(w1, x1, low), point(w0, x1, low), point(w0, x1, top), point(w1, x1, top) },
				{ -right[1], 0, -right[3] })
			d:quad(p.material, { point(w0, x0, low), point(w0, x1, low), point(w1, x1, low), point(w1, x0, low) }, { 0, 1, 0 })
		end
		-- End walls, up to the surface.
		local first, last = stations[1], stations[#stations]
		d:quad(p.material, { point(first, x0, low), point(first, x1, low), point(first, x1, 0), point(first, x0, 0) },
			{ first.d[1], 0, first.d[2] })
		d:quad(p.material, { point(last, x1, low), point(last, x0, low), point(last, x0, 0), point(last, x1, 0) },
			{ -last.d[1], 0, -last.d[2] })
	end
end

return M
