-- The `road_interchange` op: ramps where `cross` passes over or under
-- `highway`. A diamond meets the cross road at two intersections; a
-- cloverleaf joins two highways with an outer ramp and a loop round every
-- corner, and no intersection.
--   {"op": "road_interchange", "id": "ic", "highway": "hw-1", "cross": "over-1"}
local v = require("@std/vec")
local net = require("ops/net")
local presets = require("road/presets")

local flat = net.flat

-- Where two roads pass over each other: the point, each one's direction and
-- each one's height there.
local function meeting(main, other)
	for i = 1, #main - 1 do
		local w0, w1 = main[i], main[i + 1]
		for j = 1, #other - 1 do
			local o0, o1 = other[j], other[j + 1]
			local t, u = net.crossing(flat(w0), flat(w1), flat(o0), flat(o1))
			if t then
				local mine = w0[2] + (w1[2] - w0[2]) * t
				local theirs = o0[2] + (o1[2] - o0[2]) * u
				if math.abs(mine - theirs) < net.CLEAR then
					net.fail(`an interchange needs the roads at least {net.CLEAR} m apart in height where they cross`)
				end
				local center = v.add(flat(w0), v.scale(v.sub(flat(w1), flat(w0)), t))
				local d = v.unit(v.sub(flat(w1), flat(w0)))
				local e = v.unit(v.sub(flat(o1), flat(o0)))
				return center, d, e, mine, theirs
			end
		end
	end
	return net.fail("the two roads do not cross")
end

local function get(name)
	local entity = map.get(name) or net.fail(`no road \`{name}\``)
	local points = net.path(name) or net.fail(`\`{name}\` is not a road between intersections`)
	if entity.kind.type ~= "road" then
		net.fail(`\`{name}\` is not a road`)
	end
	return { name = name, points = points, profile = entity.kind.profile }
end

-- A one-way, one-lane ramp profile in the style of `profile`.
local function ramp_of(profile)
	local ramp = net.copy(profile)
	ramp.lanes_forward = 1
	ramp.lanes_back = 0
	ramp.lane_width = 4
	ramp.sidewalk = 0
	ramp.median = 0
	ramp.parking = 0
	ramp.bike = 0
	ramp.turn_lane = 0
	return ramp
end

-- How far a road runs on from `from` the way `toward` points.
local function room(points, from, toward)
	if net.along(points, from, toward, 0.5) == nil then
		return 0
	end
	local low, high = 0.5, 4000
	for _ = 1, 30 do
		local middle = (low + high) / 2
		if net.along(points, from, toward, middle) then
			low = middle
		else
			high = middle
		end
	end
	return low
end

-- Ramps this steep or less, and the least a ramp junction needs between it
-- and the next intersection on the cross road.
local RAMP_GRADE = 0.06
local JUNCTION = 22

local function diamond(args)
	local main, other = get(args.highway), get(args.cross)
	local center, d, _, mine, theirs = meeting(main.points, other.points)
	local half = presets.width(main.profile) / 2
	local ramp = ramp_of(main.profile)
	local points = {}
	-- Unless given, the ramps are as long as they need to be for a gentle
	-- grade, and meet the cross road as far out as it leaves room for.
	local reach, spread = args.reach, args.spread
	if reach == nil then
		local along = math.min(room(main.points, center, d), room(main.points, center, v.scale(d, -1)))
		reach = math.min(math.max(150, math.abs(mine - theirs) / RAMP_GRADE), along - 10)
		if reach < 60 then
			net.fail(`\`{args.highway}\` runs only {string.format("%.0f", along)} m past the crossing; the ramps need 70 m`)
		end
	end
	if spread == nil then
		local side = math.min(room(other.points, center, v.right(d)), room(other.points, center, v.scale(v.right(d), -1)))
		spread = math.min(40, side - JUNCTION)
		if spread < JUNCTION then
			net.fail(
				`\`{args.cross}\` runs only {string.format("%.0f", side)} m past the highway on one side; `
					.. `an interchange needs {2 * JUNCTION} m each way, so extend it or give a shorter \`spread\``
			)
		end
	end
	for _, side in { 1, -1 } do
		local out = v.scale(v.right(d), side)
		local p = net.along(other.points, center, out, spread)
			or net.fail("the cross road is too short on one side for `spread`")
		points[#points + 1] = { side, p }
	end
	for _, pair in points do
		local side, p = pair[1], pair[2]
		local node = net.node_near(p, 3) or net.add_node(args.id, p)
		net.split(node, 3)
		local travel = v.scale(d, side)
		for _, exit in { true, false } do
			local on_axis = v.add(center, v.scale(travel, if exit then -reach else reach))
			local _, _, q = geo.nearest(main.points, on_axis)
			local at = v.add(on_axis, v.scale(v.right(d), side * (half + 2)))
			map.put({
				id = net.unused(args.id),
				name = if exit then "Off ramp" else "On ramp",
				kind = {
					type = "road",
					from = node,
					to = args.highway,
					profile = ramp,
					radius = 60,
					spiral = 20,
					merge = { at = v.at(at, q[2]), exit = exit, lane = 60, taper = 40 },
				},
			})
		end
	end
end

local function cloverleaf(args)
	local radius = args.loop_radius or 45
	if not (radius >= 25 and radius <= 150) then
		net.fail("loop_radius is 25 to 150 m")
	end
	local a, b = get(args.highway), get(args.cross)
	local center, d, e, ha, hb = meeting(a.points, b.points)
	local ramp = ramp_of(a.profile)
	local wide = presets.width(ramp)
	local ramps = {}
	for _, turn in {
		{ a, b, d, e, ha, hb },
		{ a, b, v.scale(d, -1), e, ha, hb },
		{ b, a, e, d, hb, ha },
		{ b, a, v.scale(e, -1), d, hb, ha },
	} do
		local source, other, t, along_other, hs, hd = table.unpack(turn)
		-- The way a right turn leaves along the other road.
		local r = if v.dot(along_other, v.right(t)) >= 0 then along_other else v.scale(along_other, -1)
		local function out(road)
			return (presets.width(road.profile) + wide) / 2
		end
		local here, there = out(source), out(other)
		local cx, cy = there + radius, here + radius
		-- The outer ramp clears the loop in its corner.
		local big = cx + cy + radius * 1.42 + 20
		local reach = big + 40
		for _, need in { { source, v.scale(t, -1) }, { other, r }, { other, v.scale(r, -1) } } do
			if net.along(need[1].points, center, need[2], reach + 100) == nil then
				net.fail(
					`\`{need[1].name}\` needs {string.format("%.0f", reach + 100)} m each side of the crossing for this loop_radius`
				)
			end
		end
		local function p(x, y)
			return v.add(center, v.add(v.scale(t, x), v.scale(r, y)))
		end
		local right_turn = {
			from = p(-reach, here),
			via = { p(-(big - there), here), p(-there, big - here) },
			to = p(-there, reach),
			lane = 60,
			taper = 40,
			bend = 60,
		}
		-- The lane a loop joins by runs on past the crossing to where the next
		-- loop leaves, `cy` beyond it: one weaving lane, which that loop's exit
		-- takes over, so it adds no lane of its own.
		local loop_turn = {
			from = p(cx, here),
			via = { p(cx + radius, here), p(cx + radius, cy + radius), p(there, cy + radius) },
			to = p(there, cy),
			lane = 2 * cy,
			taper = 1,
			leave_lane = 0,
			bend = radius,
		}
		for _, way in { right_turn, loop_turn } do
			-- Height falls or climbs evenly along the way.
			local line = { way.from }
			for _, x in way.via do
				line[#line + 1] = x
			end
			line[#line + 1] = way.to
			local total = 0
			for i = 1, #line - 1 do
				total += v.length(v.sub(line[i + 1], line[i]))
			end
			local run = 0
			local via = {}
			for i = 1, #way.via do
				run += v.length(v.sub(line[i + 1], line[i]))
				via[i] = v.at(line[i + 1], hs + (hd - hs) * run / total)
			end
			ramps[#ramps + 1] = {
				type = "road",
				from = source.name,
				to = other.name,
				via = via,
				profile = ramp,
				radius = way.bend,
				spiral = 0,
				merge = {
					at = v.at(way.to, hd),
					exit = false,
					lane = way.lane,
					taper = way.taper,
					leave_lane = way.leave_lane,
					leaves = v.at(way.from, hs),
				},
			}
		end
	end
	for _, kind in ramps do
		map.put({ id = net.unused(args.id), name = "Ramp", kind = kind })
	end
end

return function(args)
	local kind = args.kind or "diamond"
	if kind == "diamond" then
		diamond(args)
	elseif kind == "cloverleaf" then
		cloverleaf(args)
	else
		net.fail(`no interchange \`{kind}\`: diamond or cloverleaf`)
	end
end
