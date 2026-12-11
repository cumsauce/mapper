-- Turnarounds: the round bulb at a dead end whose road_node has control
-- `turnaround`, curbed and with a sidewalk round it like the road's.
--
--   local bulb = require("road/bulb")
--   bulb.RADIUS                      default bulb_radius, 10 m to the curb
--   bulb.fits(node, leg) -> boolean  a one-road turnaround wider than its road
--   bulb.setback(node, leg)          where the road meets the bulb's curb
--   bulb.draw(net, node, drawing)
local vec = require("@std/vec")
local util = require("road/util")
local kb = require("road/kerb")
local DEPTH = 0.4

local add, sub, scale, right, length = vec.add, vec.sub, vec.scale, vec.right, vec.length

local M = {}

M.RADIUS = 10

local function at(p, y)
	return { p[1], y, p[2] }
end

function M.fits(node, leg)
	return node.control == "turnaround" and #node.legs == 1 and node.bulb > leg.half + 0.5
end

function M.setback(node, leg)
	local r = node.bulb
	return math.sqrt(math.max(r * r - leg.half * leg.half, 0))
end

-- Points round `center` at `radius` from angle a down to angle b (a > b),
-- the way round away from the road.
local function arc(center, radius, a, b)
	local out = {}
	local steps = math.max(math.ceil((a - b) / 0.12), 2)
	for k = 0, steps do
		local t = a + (b - a) * k / steps
		table.insert(out, add(center, scale({ math.cos(t), math.sin(t) }, radius)))
	end
	return out
end

function M.draw(net, node, drawing)
	local leg = node.legs[1]
	if not leg or not M.fits(node, leg) then
		return
	end
	local road = net.roads[leg.road]
	local profile = road.profile
	local y = node.y
	local r = node.bulb
	local c = node.p
	local mouth = M.setback(node, leg)
	local heading = math.atan2(leg.d[2], leg.d[1])
	-- The curb meets the road's edges at these angles either side of it.
	local open = math.atan2(leg.half, mouth)
	-- From the road's right edge (right of d) round the far side to its left.
	local start, finish = heading + open, heading - open
	if finish < start then
		finish += util.TAU
	end
	local curb = arc(c, r, finish, start)
	-- Arc runs from the left edge round to the right edge: reverse so the
	-- ring goes right edge, far side, left edge.
	local ring = {}
	for k = #curb, 1, -1 do
		table.insert(ring, curb[k])
	end
	curb = ring
	drawing:floor(profile.asphalt, curb, y)
	local walk = profile.sidewalk
	local top = y + profile.curb_height
	local function toward(p, q, inward)
		local side = right(vec.unit(sub(q, p)))
		local mid = scale(add(p, q), 0.5)
		local facing = vec.dot(side, sub(c, mid)) >= 0
		return scale(side, if facing == inward then 1 else -1)
	end
	local edge, height, material = curb, y, profile.asphalt
	if walk > 0 then
		local out_r = r + walk
		-- The road's sidewalk ends square at the mouth; the ring picks up
		-- from its outer corners.
		local corner_r = at(add(add(c, scale(leg.d, mouth)), scale(right(leg.d), leg.half + walk)), 0)
		local corner_l = at(add(add(c, scale(leg.d, mouth)), scale(right(leg.d), -(leg.half + walk))), 0)
		local a0 = math.atan2(corner_r[3] - c[2], corner_r[1] - c[1])
		local a1 = math.atan2(corner_l[3] - c[2], corner_l[1] - c[1])
		while a1 < a0 do
			a1 += util.TAU
		end
		local outer = { { corner_r[1], corner_r[3] } }
		local far = arc(c, out_r, a1, a0)
		for k = #far, 1, -1 do
			table.insert(outer, far[k])
		end
		table.insert(outer, { corner_l[1], corner_l[3] })
		local last = #curb
		if walk >= 2 * kb.KERB then
			local rails, back = {}, {}
			local along = 0
			for k = 1, last do
				local p, q = curb[math.max(k - 1, 1)], curb[math.min(k + 1, last)]
				if k > 1 then
					along += length(sub(curb[k], curb[k - 1]))
				end
				local b = add(curb[k], scale(toward(p, q, false), kb.KERB))
				table.insert(back, b)
				table.insert(rails, { s = along, foot = at(curb[k], y), top = at(curb[k], top), back = at(b, top) })
			end
			local paved = {}
			for _, p in back do
				table.insert(paved, p)
			end
			for k = #outer, 1, -1 do
				table.insert(paved, outer[k])
			end
			drawing:floor(profile.paving, paved, top)
			kb.kerb(drawing, profile.curb, rails, profile.weather, bit32.bxor(geo.seed(node.id), 31))
		else
			local paved = {}
			for _, p in curb do
				table.insert(paved, p)
			end
			for k = #outer, 1, -1 do
				table.insert(paved, outer[k])
			end
			drawing:floor(profile.paving, paved, top)
			for k = 1, last - 1 do
				drawing:wall(profile.curb, curb[k], curb[k + 1], y, top, toward(curb[k], curb[k + 1], true))
			end
		end
		edge, height, material = outer, top, profile.paving
	end
	-- The outer side down to the deck's depth, ragged with age.
	local line = {}
	local along = 0
	local m = #edge
	for k = 1, m do
		local p, q = edge[math.max(k - 1, 1)], edge[math.min(k + 1, m)]
		if k > 1 then
			along += length(sub(edge[k], edge[k - 1]))
		end
		table.insert(line, { s = along, p = at(edge[k], height), out = toward(p, q, false), low = y - DEPTH })
	end
	kb.fringe(drawing, { material, profile.curb }, line, profile.weather, bit32.bxor(geo.seed(node.id), 33))
end

return M
