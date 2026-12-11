-- Tram poles and wires over junctions where trams go on across
-- (road/tram_junction's node.tram_paths). The contact wire follows each way
-- through. At a junction a `tram_pole` stands on each corner next to a tram
-- leg, on the sidewalk back from the kerb (beside the curb where there is
-- none), clear of the crossings; a span wire runs between the poles either
-- side of each tram leg's mouth, over its tracks, with droppers to the
-- contact wires there, and a pull-off holds each turning wire to its nearest
-- pole. At a roundabout a pair of poles stands across each tram leg just past
-- its crossing, and poles on the island hold the wire round the circle.
-- Nothing stands where the tram roads stand no poles (`tram_pole` off).
--
--   local tram_poles = require("road/tram_poles")
--   tram_poles.dress(net, node, placer)
local vec = require("@std/vec")
local util = require("road/util")
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local props = require("props")
local tram = require("road/tram")

local add, sub, scale, unit, right, dot, length = vec.add, vec.sub, vec.scale, vec.unit, vec.right, vec.dot, vec.length

local M = {}

-- A crossing reaches this far from a road's end (road/cross CROSSWALK).
local CROSSWALK = 3
-- Island poles stand about this far apart round the circle.
local ISLAND_EVERY = 20
-- A pull-off reaches no further than this.
local REACH = 25

local function is_tram(net, leg)
	return tram.on(net.roads[leg.road].profile)
end

-- The first tram leg's profile that stands poles, or nil.
local function pole_profile(net, node)
	for _, leg in node.legs do
		local p = net.roads[leg.road].profile
		if tram.on(p) and props.spacing(p, "tram_pole") then
			return p
		end
	end
	return nil
end

-- The point halfway along a line of {x, z}.
local function midway(line)
	local total = 0
	for k = 2, #line do
		total += length(sub(line[k], line[k - 1]))
	end
	local want = total / 2
	for k = 2, #line do
		local l = length(sub(line[k], line[k - 1]))
		if l > 0 and l >= want then
			return add(line[k - 1], scale(sub(line[k], line[k - 1]), want / l))
		end
		want -= l
	end
	return line[#line]
end

-- The contact wire's points over a leg's tracks where its road ends at the
-- node, from the leg's left to its right.
local function mouth(net, node, leg)
	local road = net.roads[leg.road]
	local profile = road.profile
	local s = if leg.e == 0 then road.setback[1] else road.axis.length - road.setback[2]
	local x = ax.sample(road.axis, s)
	local half = pgeo.width(profile) / 2
	local median = profile.median / 2
	local divide = pgeo.divide_of(profile, half, median)
	local out = {}
	for _, track in tram.tracks(profile, divide, median) do
		table.insert(out, ax.point(x, track[1], tram.CONTACT))
	end
	local across = right(leg.d)
	table.sort(out, function(p, q)
		return dot(sub({ p[1], p[3] }, node.p), across) < dot(sub({ q[1], q[3] }, node.p), across)
	end)
	return out
end

-- Where a corner's pole stands: {x, z} and the height of its foot.
local function corner_foot(node, corner)
	local c = midway(corner.curb)
	local o = midway(corner.outer)
	local gap = length(sub(o, c))
	if corner.walk and gap > 0.3 then
		return add(c, scale(unit(sub(o, c)), math.min(0.45, gap / 2))), corner.top
	end
	return add(c, scale(unit(sub(c, node.p)), 0.6)), node.y
end

local function corners(net, node, placer, profile, poles)
	local n = #node.legs
	local owner = node.entity
	local d = placer.drawing
	local at_corner = {}
	for i = 1, n do
		local corner = node.tram_corners and node.tram_corners[i]
		local a, b = node.legs[i], node.legs[i % n + 1]
		if corner and (is_tram(net, a) or is_tram(net, b)) then
			local foot, y = corner_foot(node, corner)
			local base = { foot[1], y, foot[2] }
			placer:stand(owner, profile, "tram_pole", `{owner.id}#tram_pole{i - 1}`, base, unit(sub(node.p, foot)))
			at_corner[i] = base
			table.insert(poles, base)
		end
	end
	-- Corner i lies between leg i's right side and leg i + 1's left.
	for j = 1, n do
		local leg = node.legs[j]
		local left, rightmost = at_corner[(j - 2) % n + 1], at_corner[j]
		if not (is_tram(net, leg) and left and rightmost) then
			continue
		end
		local line = { { left[1], node.y + tram.SPAN, left[3] } }
		for _, p in mouth(net, node, leg) do
			local top = p[2] - tram.CONTACT + tram.SPAN
			table.insert(line, { p[1], top, p[3] })
			tram.dropper(d, p, top - 0.02)
		end
		table.insert(line, { rightmost[1], node.y + tram.SPAN, rightmost[3] })
		for k = 1, #line - 1 do
			tram.span(d, line[k], line[k + 1])
		end
	end
end

local function roundabout(net, node, placer, profile)
	local owner = node.entity
	local d = placer.drawing
	-- A pair of poles across each tram leg past its crossing.
	for j, leg in node.legs do
		local road = net.roads[leg.road]
		if not is_tram(net, leg) then
			continue
		end
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		if to - from < 2 * CROSSWALK + 2 then
			continue
		end
		local s = if leg.e == 0 then from + CROSSWALK + 0.5 else to - CROSSWALK - 0.5
		tram.gantry(placer, owner, road, ax.sample(road.axis, s), function(bit)
			return `{owner.id}#tram_pole{j - 1}-{bit}`
		end)
	end
	-- Poles on the island, each with a pull-off out to the wire round it.
	local radius = node.tram_radius
	if not radius or not node.tram_arcs or node.island < 1.5 then
		return
	end
	local widest = util.maxf(node.legs, function(l)
		return l.half
	end)
	local top = node.y + math.max(net.roads[widest.road].profile.curb_height, 0.15)
	local stand = node.island - 0.6
	local index = 0
	for _, arc in node.tram_arcs do
		local lo, hi = arc[1], arc[2]
		local count = math.max(math.floor((hi - lo) * radius / ISLAND_EVERY), 1)
		for k = 1, count do
			local t = lo + (hi - lo) * (k - 0.5) / count
			local out = { math.cos(t), math.sin(t) }
			local foot = add(node.p, scale(out, stand))
			placer:stand(owner, profile, "tram_pole", `{owner.id}#tram_pole_island{index}`, { foot[1], top, foot[2] }, out)
			local wire = add(node.p, scale(out, radius))
			local h = node.y + tram.CONTACT
			tram.span(d, { foot[1], h, foot[2] }, { wire[1], h, wire[2] })
			index += 1
		end
	end
end

function M.dress(net, node, placer)
	local paths = node.tram_paths
	if not paths or #paths == 0 then
		return
	end
	local profile = pole_profile(net, node)
	if not profile then
		return
	end
	local d = placer.drawing
	local wires = {}
	for _, path in paths do
		if path.wire then
			local line = {}
			for _, p in path.points do
				table.insert(line, { p[1], p[2] + tram.CONTACT, p[3] })
			end
			for k = 1, #line - 1 do
				tram.wire(d, line[k], line[k + 1])
			end
			if #line > 2 and not path.arc then
				table.insert(wires, line)
			end
		end
	end
	if node.control == "roundabout" then
		roundabout(net, node, placer, profile)
		return
	end
	local poles = {}
	corners(net, node, placer, profile, poles)
	-- A turning wire is pulled toward the nearest pole at its middle.
	for _, line in wires do
		local mid = line[math.ceil(#line / 2)]
		local best, far = nil, REACH
		for _, pole in poles do
			local l = length({ pole[1] - mid[1], pole[3] - mid[3] })
			if l < far then
				best, far = pole, l
			end
		end
		if best then
			tram.span(d, { best[1], mid[2], best[3] }, mid)
		end
	end
end

return M
