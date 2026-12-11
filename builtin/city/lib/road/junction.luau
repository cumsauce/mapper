-- The pavement where roads meet, and roundabouts:
--
--   local junction = require("road/junction")
--   junction.junction(net, node, drawing)
--   junction.circulating(node, road, outline, drawing)
-- A one-road turnaround is road/bulb.
local vec = require("@std/vec")
local wear = require("road/wear")
local util = require("road/util")
local ax = require("road/axis")
local kb = require("road/kerb")
local marks = require("road/marks")
local network = require("road/network")
local bulb = require("road/bulb")
local tram_junction = require("road/tram_junction")

local add, sub, scale, unit, right, dot, cross, length = vec.add, vec.sub, vec.scale, vec.unit, vec.right, vec.dot, vec.cross, vec.length
local PI, TAU = util.PI, util.TAU
local DEPTH = network.DEPTH

local M = {}

local function at(p, y)
	return { p[1], y, p[2] }
end

local function bezier(p, c, q, n)
	local out = {}
	for k = 0, n do
		local t = k / n
		local u = 1 - t
		table.insert(out, add(add(scale(p, u * u), scale(c, (2 * u) * t)), scale(q, t * t)))
	end
	return out
end

local function polar_f(center, angle, radius)
	return add(center, scale({ math.cos(angle), math.sin(angle) }, radius))
end

function M.junction(net, node, drawing)
	local n = #node.legs
	if n == 1 and node.control == "turnaround" then
		bulb.draw(net, node, drawing)
		return
	end
	if n < 2 then
		return
	end
	local y = node.y
	local function setback(leg)
		return net.roads[leg.road].setback[leg.e + 1]
	end
	local function on(leg, s, side)
		return add(add(node.p, scale(leg.d, s)), scale(right(leg.d), side))
	end
	local roundabout = node.control == "roundabout"
	local pavement = {}
	for i = 1, n do
		local a, b = node.legs[i], node.legs[i % n + 1]
		local theta = util.between(a.d, b.d)
		local mouth_a = on(a, setback(a), a.half)
		local mouth_b = on(b, setback(b), -b.half)
		local outer_a = on(a, setback(a), a.half + a.sidewalk)
		local outer_b = on(b, setback(b), -b.half - b.sidewalk)
		local straight = math.abs(theta - PI) < 0.05
			or not (theta >= 0.2 and theta <= TAU - 0.2)
		local function miter(wa, wb)
			return on(a, util.meet(theta, wa, wb)[1], wa)
		end
		local curb, outer
		if roundabout then
			local function flare(leg, side, half, radius, mouth)
				-- A curve from the road edge onto the circle.
				local heading = math.atan2(leg.d[2], leg.d[1])
				local wide = math.asin(math.min(half / radius, 0.95))
				local turn = math.min(wide + (4 / radius), theta * 0.45)
				local angle = heading + (side * turn)
				local onto = polar_f(node.p, angle, radius)
				local bend = on(leg, radius * math.cos(wide), side * half)
				return bezier(mouth, bend, onto, 6), angle
			end
			local function ring(wa, wb, radius, from, to)
				local line, start = flare(a, 1, wa, radius, from)
				local back, finish = flare(b, -1, wb, radius, to)
				local sweep = util.rem(finish - start, TAU)
				if sweep > theta then
					sweep = 0
				end
				local steps = math.max(math.ceil(sweep / 0.15), 1)
				for k = 1, steps - 1 do
					local angle = start + ((sweep * k) / steps)
					table.insert(line, polar_f(node.p, angle, radius))
				end
				for k = #back, 1, -1 do
					table.insert(line, back[k])
				end
				return line
			end
			local sidewalk = math.max(a.sidewalk, b.sidewalk)
			curb = ring(a.half, b.half, node.ring, mouth_a, mouth_b)
			outer = ring(
				(a.half + a.sidewalk),
				(b.half + b.sidewalk),
				(node.ring + sidewalk),
				outer_a,
				outer_b
			)
		elseif straight then
			curb, outer = { mouth_a, mouth_b }, { outer_a, outer_b }
		elseif
			theta < PI
			and (function()
				local k = util.meet(theta, a.half, b.half)
				return setback(a) - k[1] > 0.05 and (setback(b) - k[2]) > 0.05
			end)()
		then
			-- A short road leaves less room, so the corner tightens.
			local k = util.meet(theta, a.half, b.half)
			local room = math.min(setback(a) - k[1], setback(b) - k[2])
			local half_tan = math.tan(theta / 2)
			local radius = math.min(math.min(a.radius, b.radius), room * half_tan)
			local tangent = radius / half_tan
			local corner = miter(a.half, b.half)
			local from, to = add(corner, scale(a.d, tangent)), add(corner, scale(b.d, tangent))
			local center = add(from, scale(right(a.d), radius))
			local u, v = sub(from, center), sub(to, center)
			local sweep = math.atan2(cross(u, v), dot(u, v))
			local fine = math.sqrt(radius / (8 * ax.SAG))
			local steps = util.clamp(math.ceil(math.abs(sweep) * fine), 1, 24)
			curb = { mouth_a }
			for s = 0, steps do
				local ang = (sweep * s) / steps
				local sn, cs = math.sin(ang), math.cos(ang)
				table.insert(
					curb,
					add(center, { (u[1] * cs) - (u[2] * sn), (u[1] * sn) + (u[2] * cs) })
				)
			end
			table.insert(curb, mouth_b)
			local wa, wb = a.half + a.sidewalk, b.half + b.sidewalk
			local kk = util.meet(theta, wa, wb)
			if kk[1] <= (setback(a) + 0.01) and kk[2] <= (setback(b) + 0.01) then
				if net.roads[a.road].profile.round_back_corners or net.roads[b.road].profile.round_back_corners then
					outer = bezier(outer_a, miter(wa, wb), outer_b, 8)
				else
					outer = { outer_a, miter(wa, wb), outer_b }
				end
			else
				outer = { outer_a, outer_b }
			end
		elseif theta < PI then
			curb, outer = { mouth_a, mouth_b }, { outer_a, outer_b }
		else
			curb = bezier(mouth_a, miter(a.half, b.half), mouth_b, 10)
			outer = bezier(outer_a, miter(a.half + a.sidewalk, b.half + b.sidewalk), outer_b, 10)
		end
		local profile = net.roads[a.road].profile
		local top = y + math.max(a.curb, b.curb)
		-- A side without a sidewalk narrows the corner to nothing.
		local walk = a.sidewalk > 0 or b.sidewalk > 0
		local function toward(p, q, inward)
			local side = right(unit(sub(q, p)))
			local facing = dot(side, sub(node.p, scale(add(p, q), 0.5))) >= 0
			return scale(side, if facing == inward then 1 else -1)
		end
		local last = #curb
		if walk and not roundabout and ((a.sidewalk > 0) ~= (b.sidewalk > 0)) and last > 1 then
			local tapered = {}
			for k = 1, last do
				local p, q = curb[math.max(k - 1, 1)], curb[math.min(k + 1, last)]
				local t = (k - 1) / (last - 1)
				local w = a.sidewalk + ((b.sidewalk - a.sidewalk) * t)
				table.insert(tapered, add(curb[k], scale(toward(p, q, false), w)))
			end
			outer = tapered
		end
		if walk and a.sidewalk >= (2 * kb.KERB) and b.sidewalk >= (2 * kb.KERB) then
			local along = 0
			local rails = {}
			for k = 1, last do
				local p, q = curb[math.max(k - 1, 1)], curb[math.min(k + 1, last)]
				if k > 1 then
					local d = sub(curb[k], curb[k - 1])
					along = along + (math.sqrt(dot(d, d)))
				end
				local back = add(curb[k], scale(toward(p, q, false), kb.KERB))
				table.insert(rails, {
					s = along,
					foot = at(curb[k], y),
					top = at(curb[k], top),
					back = at(back, top),
				})
			end
			local ring = {}
			for _, r in rails do
				table.insert(ring, { r.back[1], r.back[3] })
			end
			for k = #outer, 1, -1 do
				table.insert(ring, outer[k])
			end
			drawing:floor(profile.paving, ring, top)
			local seed = bit32.bxor(geo.seed(net.roads[a.road].id), 5)
			kb.kerb(drawing, profile.curb, rails, profile.weather, seed)
		elseif walk then
			local ring = {}
			for _, p in curb do
				table.insert(ring, p)
			end
			for k = #outer, 1, -1 do
				table.insert(ring, outer[k])
			end
			drawing:floor(profile.paving, ring, top)
			for k = 1, last - 1 do
				local face = toward(curb[k], curb[k + 1], true)
				drawing:wall(profile.curb, curb[k], curb[k + 1], y, top, face)
			end
		end
		-- Where tram poles stand (road/tram_poles).
		if node.tram_corners and (node.tram_legs or 0) >= 2 then
			node.tram_corners[i] = { curb = curb, outer = outer, top = if walk then top else y, walk = walk }
		end
		local edge, height, surfaced
		if walk then
			edge, height, surfaced = outer, top, profile.paving
		else
			edge, height, surfaced = curb, y, profile.asphalt
		end
		local along = 0
		local line = {}
		local m = #edge
		for k = 1, m do
			local p, q = edge[math.max(k - 1, 1)], edge[math.min(k + 1, m)]
			if k > 1 then
				along = along + length(sub(edge[k], edge[k - 1]))
			end
			table.insert(line, {
				s = along,
				p = at(edge[k], height),
				out = toward(p, q, false),
				low = y - DEPTH,
			})
		end
		local seed = bit32.bxor(geo.seed(node.id), i - 1)
		kb.fringe(drawing, { surfaced, profile.curb }, line, profile.weather, seed)
		for _, p in curb do
			table.insert(pavement, p)
		end
	end
	-- The widest road paves the intersection; at a level crossing, the
	-- widest that is not the railway.
	local widest = util.maxf(node.legs, function(l)
		return if node.level_crossing and l.rail then -1 else l.half
	end)
	local road = net.roads[widest.road]
	-- Rails round a roundabout are painted in world meters, its lane lines with
	-- them (road/tram_junction).
	if
		node.circles > 1
		and node.ring > 0
		and marks.accepts(road.profile.asphalt)
		and not tram_junction.carries(node, road.profile)
	then
		M.circulating(node, road, pavement, drawing)
	elseif not tram_junction.floor(node, road.profile, pavement, drawing) then
		drawing:floor(road.profile.asphalt, pavement, y)
	end
end

-- A roundabout's pavement with its lane lines.
function M.circulating(node, road, outline, drawing)
	local profile = road.profile
	local inner, ring, y = node.island, node.ring, node.y
	local lane = (ring - inner) / node.circles
	local middle = (ring + inner) / 2
	local list = {}
	if profile.markings then
		for k = 1, node.circles - 1 do
			local x = (inner + (k * lane)) - middle
			local mark = marks.paint(profile.white, { x - 0.06, x + 0.06 }, { 0, 1e5 })
			mark["repeat"] = { 4, 2, 0, 0 }
			table.insert(list, mark)
		end
	end
	local lanes = {}
	for k = 0, node.circles - 1 do
		table.insert(lanes, (inner + ((k + 0.5) * lane)) - middle)
	end
	local material = marks.material({
		materials = { profile.asphalt },
		recipe = {
			width = ring - inner,
			tracks = wear.lanes(lanes),
			age = profile.weather,
			grain = profile.grain,
			wear = profile.wear,
			seed = geo.seed(node.id),
			marks = list,
		},
	})
	local function angle_of(p)
		return util.rem(math.atan2(p[2] - node.p[2], p[1] - node.p[1]), TAU)
	end
	local angles = {}
	for _, p in outline do
		table.insert(angles, angle_of(p))
	end
	for k = 0, 63 do
		table.insert(angles, k / 64 * TAU)
	end
	table.sort(angles)
	-- Drop an angle within 1e-3 of the last one kept.
	local kept = {}
	for _, v in angles do
		if #kept == 0 or math.abs(v - kept[#kept]) >= 1e-3 then
			table.insert(kept, v)
		end
	end
	angles = kept
	local count = #outline
	local function edge(angle)
		local d = { math.cos(angle), math.sin(angle) }
		local best = ring
		for i = 1, count do
			local a = sub(outline[i], node.p)
			local e = sub(outline[i % count + 1], outline[i])
			local turn = cross(d, e)
			if math.abs(turn) >= 1e-6 then
				local far, t = cross(a, e) / turn, cross(a, d) / turn
				if far > 0 and t >= -1e-3 and t <= 1.001 then
					best = math.max(best, far)
				end
			end
		end
		return best
	end
	local function polar(radius, angle)
		return at(add(node.p, scale({ math.cos(angle), math.sin(angle) }, radius)), y)
	end
	local na = #angles
	for i = 1, na do
		local a = angles[i]
		local b = angles[i % na + 1]
		if b <= a then
			b += TAU
		end
		drawing:textured(material, {
			polar(inner, a),
			polar(inner, b),
			polar(ring, b),
			polar(ring, a),
		}, {
			{ inner - middle, a * middle },
			{ inner - middle, b * middle },
			{ ring - middle, b * middle },
			{ ring - middle, a * middle },
		}, { 0, 1, 0 })
		local ra, rb = edge(a + 1e-4), edge(b - 1e-4)
		if ra > ring + 0.01 or rb > ring + 0.01 then
			drawing:quad(profile.asphalt, {
				polar(ring, a),
				polar(ring, b),
				polar(rb, b),
				polar(ra, a),
			}, { 0, 1, 0 })
		end
	end
end

return M
