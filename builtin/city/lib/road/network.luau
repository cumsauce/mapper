-- The road network. Roads are 1-based here (`roads[i]`), as are slip hosts;
-- lanes reach JSON zero-based (see road/lanes).
--
--   local network = require("road/network")
--   local net = network.new(ctx)    -- {roads, nodes, order, warnings}
--   network.build(net, ctx)         -- meshes, props, lights, placements
--   network.openings(net, i), network.ends(net, road), network.road_below(net, own, p, y)
--
-- A road: {entity, id, from, to, profile, furniture, axis, setback = {a, b},
--          slip, branch}. A slip: {host, s, side, way, lane, taper, exit}.
-- A node: {entity, id, p = {x, z}, y, control, ring, island, circles, legs,
--          bulb (a turnaround's radius), level_crossing (rail meets road)}.
-- A leg: {road, e (0 start / 1 end), d, half, sidewalk, curb, radius, rail}.
local vec = require("@std/vec")
local util = require("road/util")
local presets = require("road/presets")
local ax = require("road/axis")

local add, sub, scale, unit, right, dot, cross, length =
	vec.add, vec.sub, vec.scale, vec.unit, vec.right, vec.dot, vec.cross, vec.length
local PI = util.PI
local width = presets.width
local add, sub, scale, dot, cross, length, unit, right = vec.add, vec.sub, vec.scale, vec.dot, vec.cross, vec.length, vec.unit, vec.right

local M = {}

-- A road this far over the ground stands on piers.
M.PIER_FROM = 3
-- Thickness of the road deck seen from the side.
M.DEPTH = 0.4
-- Distance from an intersection to the far side of its stop line.
M.STOP = 4.8

local function too_close(points)
	for i = 1, #points - 1 do
		if length(sub(points[i + 1], points[i])) < 0.5 then
			return true
		end
	end
	return false
end

function M.new(ctx)
	local warnings = {}
	local nodes = {}
	local order = {}
	for _, entity in ctx.entities("road_node") do
		if entity.hidden then
			continue
		end
		local t = util.copy(entity.transform.translation)
		local k = entity.kind
		nodes[entity.id] = {
			entity = entity,
			id = entity.id,
			p = { t[1], t[3] },
			y = t[2],
			control = k.control or "none",
			ring = 0,
			island = k.island_radius or 8,
			bulb = k.bulb_radius or 10,
			corner_radius = k.corner_radius and (k.corner_radius),
			circles = 1,
			legs = {},
		}
		table.insert(order, entity.id)
	end
	table.sort(order)
	local roads = {}
	local heights = {}
	local ramps = {}
	for _, entity in ctx.entities("road") do
		if entity.hidden then
			continue
		end
		local k = entity.kind
		local via = util.copy(k.via or {})
		if k.merge then
			table.insert(ramps, entity)
			continue
		end
		local a, b = nodes[k.from], nodes[k.to]
		if not a or not b then
			table.insert(
				warnings,
				`{entity.id}: its road_node ends \`{k.from}\` and \`{k.to}\` must both exist`
			)
			continue
		end
		local points = { a.p }
		for _, v in via do
			table.insert(points, { v[1], v[3] })
		end
		table.insert(points, b.p)
		if too_close(points) then
			table.insert(warnings, `{entity.id}: points closer than 0.5 m`)
			continue
		end
		local radius, spiral = k.radius, k.spiral or 0
		local axis = ax.new(points, radius, spiral)
		if axis.min_radius < (radius * 0.99) then
			table.insert(
				warnings,
				`{entity.id}: curves tightened to {util.fmt1(axis.min_radius)} m to fit between its points`
			)
		end
		local ys = { a.y }
		for _, v in via do
			table.insert(ys, v[2])
		end
		table.insert(ys, b.y)
		table.insert(heights, ys)
		table.insert(roads, {
			entity = entity,
			id = entity.id,
			from = k.from,
			to = k.to,
			profile = presets.profile(k.profile),
			furniture = util.copy(k.furniture or {}),
			axis = axis,
			setback = { 0, 0 },
		})
	end
	-- A dead end that stops within the road it crosses has nothing to show.
	do
		local function used(id)
			local n = 0
			for _, r in roads do
				if r.from == id or r.to == id then
					n += 1
				end
			end
			return n
		end
		local hidden = {}
		for i, road in roads do
			local hide = false
			for _, pair in { { road.from, road.to }, { road.to, road.from } } do
				local e, node = pair[1], pair[2]
				local covered = 0
				for _, r in roads do
					if r.id ~= road.id and (r.from == node or r.to == node) then
						covered = math.max(covered, (width(r.profile) / 2) + r.profile.sidewalk)
					end
				end
				if used(e) == 1 and used(node) >= 3 and road.axis.length <= covered then
					hide = true
					break
				end
			end
			hidden[i] = hide
		end
		local kept, kept_heights = {}, {}
		for i, road in roads do
			if hidden[i] then
				table.insert(warnings, `{road.id}: ends within the road it meets, so it is not drawn`)
			else
				table.insert(kept, road)
				table.insert(kept_heights, heights[i])
			end
		end
		roads, heights = kept, kept_heights
	end
	-- Ramps hang off roads whose heights are already known.
	local plain = #roads
	local grades = {}
	for i, road in roads do
		local g = ax.clone(road.axis)
		ax.grade(g, heights[i], { 0, 0 })
		grades[i] = g
	end
	for _, entity in ramps do
		local k = entity.kind
		local merge = util.copy(k.merge)
		local via = util.copy(k.via or {})
		local profile = presets.profile(k.profile)
		local function join(point, other, exit)
			local target = { point[1], point[3] }
			local best, host, x = nil, nil, nil
			for i = 1, plain do
				for _, st in grades[i].stations do
					local dist = length(sub(st.p, target))
					if best == nil or dist < best then
						best, host, x = dist, i, st
					end
				end
			end
			if best == nil or not (best < 40) then
				return nil
			end
			local s = util.clamp(x.s + dot(sub(target, x.p), x.d), 0, grades[host].length)
			x = ax.sample(grades[host], s)
			local side = if cross(x.d, sub(other, x.p)) >= 0 then 1 else -1
			local way = if exit then -side else side
			local wide = (width(roads[host].profile) + width(profile)) / 2
			local e = add(x.p, scale(right(x.d), side * wide))
			local slip = {
				host = host,
				s = x.s,
				side = side,
				way = way,
				lane = merge.lane,
				taper = merge.taper,
				exit = exit,
			}
			return slip, e, x.y, scale(x.d, way)
		end
		local via_points = {}
		for _, v in via do
			table.insert(via_points, { v[1], v[3] })
		end
		local first, first_y, branch
		if merge.leaves then
			local nxt = via_points[1]
			if not nxt then
				table.insert(warnings, `{entity.id}: a ramp between roads needs via`)
				continue
			end
			local slip, e, y = join(merge.leaves, nxt, true)
			if not slip then
				table.insert(warnings, `{entity.id}: no road near where it leaves`)
				continue
			end
			if merge.leave_lane ~= nil then
				slip.lane = merge.leave_lane
			end
			first, first_y, branch = e, y, slip
		else
			local a = nodes[k.from]
			if not a then
				table.insert(warnings, `{entity.id}: no road_node \`{k.from}\``)
				continue
			end
			first, first_y = a.p, a.y
		end
		local other = via_points[#via_points] or first
		local exit = (merge.exit == true) and branch == nil
		local slip, e, end_y, heading = join(merge.at, other, exit)
		if not slip then
			table.insert(warnings, `{entity.id}: no road near its merge point`)
			continue
		end
		local points = { first }
		for _, p in via_points do
			table.insert(points, p)
		end
		local ys = { first_y }
		for _, v in via do
			table.insert(ys, v[2])
		end
		if branch == nil then
			local lead = math.max(length(sub(e, first)) * 0.5, 5)
			table.insert(points, sub(e, scale(heading, lead)))
			table.insert(ys, (first_y + end_y) / 2)
		end
		table.insert(points, e)
		table.insert(ys, end_y)
		if too_close(points) then
			table.insert(warnings, `{entity.id}: points closer than 0.5 m`)
			continue
		end
		local axis = ax.new(points, k.radius, k.spiral or 0)
		table.insert(heights, ys)
		table.insert(roads, {
			entity = entity,
			id = entity.id,
			from = k.from,
			to = k.to,
			profile = profile,
			furniture = util.copy(k.furniture or {}),
			axis = axis,
			setback = { 0, 0 },
			slip = slip,
			branch = branch,
		})
	end
	for index, road in roads do
		local profile = road.profile
		local len = road.axis.length
		local reach = math.min(1, len / 2)
		for _, item in { { 0, road.from, reach }, { 1, road.to, len - reach } } do
			local e, id, s = item[1], item[2], item[3]
			if (e == 1 and road.slip) or (e == 0 and road.branch) then
				continue
			end
			local node = nodes[id]
			table.insert(node.legs, {
				road = index,
				e = e,
				d = unit(sub(ax.sample(road.axis, s).p, node.p)),
				half = width(profile) / 2,
				sidewalk = profile.sidewalk,
				curb = profile.curb_height,
				radius = node.corner_radius or profile.corner_radius,
				rail = profile.rail == true,
			})
		end
	end
	for _, id in order do
		local node = nodes[id]
		local angle = function(l)
			return math.atan2(l.d[2], l.d[1])
		end
		util.sort(node.legs, function(a, b)
			return angle(a) < angle(b)
		end)
		local n = #node.legs
		local rails = 0
		for _, leg in node.legs do
			if leg.rail then
				rails += 1
			end
		end
		node.level_crossing = rails > 0 and rails < n
		if node.control == "turnaround" then
			if n > 1 then
				table.insert(
					warnings,
					`{node.id}: a turnaround is for a dead end, but {n} roads meet here; it is drawn as control none`
				)
			elseif n == 1 then
				local leg = node.legs[1]
				if node.bulb > leg.half + 0.5 then
					local sb = roads[leg.road].setback
					sb[leg.e + 1] = math.max(sb[leg.e + 1], math.sqrt(node.bulb ^ 2 - leg.half ^ 2))
				else
					table.insert(
						warnings,
						`{node.id}: bulb_radius {util.fmt1(node.bulb)} m does not reach past its road's edges ({util.fmt1(leg.half)} m), so it ends square`
					)
				end
			end
		end
		if n < 2 then
			continue
		end
		if node.control == "roundabout" then
			local widest = 0
			local circles = nil
			for _, leg in node.legs do
				widest = math.max(widest, leg.half)
				local p = roads[leg.road].profile
				local c = if leg.e == 0 then p.lanes_back else p.lanes_forward
				circles = if circles == nil then c else math.max(circles, c)
			end
			node.circles = util.clamp(circles or 1, 1, 3)
			node.ring = node.island + math.max(widest, 5, node.circles * 4.5)
			for _, leg in node.legs do
				roads[leg.road].setback[leg.e + 1] = node.ring + 5
			end
			continue
		end
		for i = 1, n do
			local a, b = node.legs[i], node.legs[i % n + 1]
			local theta = util.between(a.d, b.d)
			if theta < 0.2 then
				table.insert(warnings, `{node.id}: two roads leave less than 12 degrees apart`)
			end
			if theta >= (PI - 0.05) or theta < 0.2 then
				continue
			end
			local corner = util.meet(theta, a.half, b.half)
			local outer = util.meet(theta, a.half + a.sidewalk, b.half + b.sidewalk)
			local fillet = math.min(a.radius, b.radius) / math.tan(theta / 2)
			for k, leg in { a, b } do
				local need = math.max(corner[k] + fillet, outer[k])
				local sb = roads[leg.road].setback
				sb[leg.e + 1] = math.max(sb[leg.e + 1], need)
			end
		end
		if n == 2 and math.abs(node.legs[1].half - node.legs[2].half) > 0.01 then
			local taper = math.abs(node.legs[1].half - node.legs[2].half) * 4
			for _, leg in node.legs do
				local sb = roads[leg.road].setback
				sb[leg.e + 1] = math.max(sb[leg.e + 1], taper)
			end
		end
	end
	for _, road in roads do
		local p = road.profile
		if p.speed_bumps and p.speed_bumps > 0 and p.speed_bumps < 10 then
			table.insert(warnings, `{road.id}: speed_bumps under 10 m apart are spaced 10 m`)
		end
		local bus = p.bus_lane == true or (type(p.bus_lane) == "number" and p.bus_lane > 0)
		if p.traffic == false and (bus or p.tram == true) then
			table.insert(warnings, `{road.id}: has no traffic, so its bus_lane and tram are left out`)
		end
		if p.rail and p.traffic == false then
			table.insert(warnings, `{road.id}: a railway needs traffic, its trains`)
		end
	end
	for i, road in roads do
		local ys = heights[i]
		local total = road.setback[1] + road.setback[2]
		local usable = road.axis.length - 0.5
		if total > usable then
			table.insert(
				warnings,
				`{road.id}: {util.fmt1(road.axis.length)} m long but its intersections need {util.fmt1(total)} m`
			)
			road.setback = {
				((road.setback[1] * math.max(usable, 0)) / total),
				((road.setback[2] * math.max(usable, 0)) / total),
			}
		end
		ax.grade(road.axis, ys, road.setback)
		local reach = (width(road.profile) / 2) + road.profile.sidewalk
		ax.bank(road.axis, road.profile.bank, reach, road.setback)
	end
	return {
		roads = roads,
		nodes = nodes,
		order = order,
		warnings = warnings,
	}
end

-- Whether a road other than `own` runs below `p`.
function M.road_below(net, own, p, y)
	for i, other in net.roads do
		if i == own then
			continue
		end
		local reach = width(other.profile) / 2 + other.profile.sidewalk + 1.5
		local st = other.axis.stations
		for j = 1, #st - 1 do
			local w0, w1 = st[j], st[j + 1]
			local ab = sub(w1.p, w0.p)
			local t = util.clamp(dot(sub(p, w0.p), ab) / math.max(dot(ab, ab), 1e-6), 0, 1)
			local q = add(w0.p, scale(ab, t))
			if length(sub(p, q)) < reach and w0.y + (w1.y - w0.y) * t < y - 2 then
				return true
			end
		end
	end
	return false
end

-- Where ramps join the road at `index`: {slip, wide, gap = {a, b} or nil};
-- gap is where the ramp cuts the sidewalk (road/ramp_gap).
function M.openings(net, index)
	local host = net.roads[index]
	local found = {}
	for _, ramp in net.roads do
		for _, slip in { ramp.slip or false, ramp.branch or false } do
			if not slip or slip.host ~= index then
				continue
			end
			local wide = width(ramp.profile)
			local gap = require("road/ramp_gap").gap(host, ramp, slip)
			table.insert(found, { slip = slip, wide = wide, gap = gap })
		end
	end
	return found
end

-- How each end of a road meets its intersection: "open", "stop" or "yield".
-- "rail" where a road meets a railway on the level: it stops, but there is
-- no crosswalk. A road nothing drives on, and a railway, is open at its ends.
function M.ends(net, road)
	local function kind(id)
		local node = net.nodes[id]
		if road.profile.traffic == false then
			return "open"
		end
		if node and node.level_crossing then
			return if road.profile.rail then "open" else "rail"
		end
		if node and node.control == "turnaround" then
			return if #node.legs >= 3 then "stop" else "open"
		end
		if node and (#node.legs >= 3 or node.control ~= "none") then
			return if node.control == "roundabout" then "yield" else "stop"
		end
		return "open"
	end
	return { kind(road.from), kind(road.to) }
end

function M.build(net, ctx)
	local cross_section = require("road/cross")
	local props = require("props")
	local dress = require("road/dress")
	local node_dress = require("road/node_dress")
	local junction = require("road/junction")
	local kerb = require("road/kerb")
	local bumps = require("road/bumps")
	local layby = require("road/layby")
	local refuge = require("road/refuge")
	local tram = require("road/tram")
	local footway = require("road/footway")
	local crossing = require("road/crossing")
	local tram_junction = require("road/tram_junction")
	local tram_poles = require("road/tram_poles")
	-- Which junctions trams cross, and their ways through, before the roads
	-- run their wires up to them.
	tram_junction.prepare(net)
	-- Kerb stones are drawn close up only; far away a plain kerb stands in.
	local function emit(drawing, near, far, owner, seed, weather, grain)
		drawing:weather(seed, weather, grain)
		near:weather(seed, weather, grain)
		drawing:emit(owner.id, owner.name, owner.group)
		near:emit(`{owner.id}#kerb`, owner.name, owner.group, "near")
		far:emit(owner.id, owner.name, owner.group, "far")
	end
	-- A sharded run draws only its share of roads and nodes. A road's props
	-- make room for those of the roads before it, so a shard also dresses,
	-- drawing nothing, every earlier road that reaches one of its own through
	-- a chain of roads whose edges come within a prop's room of each other.
	-- The first shard dresses the rest for their bus stops alone, which
	-- always stand, for the network's list of stops.
	local shard, shards = ctx.shard()
	local function mine(n)
		return (n - 1) % shards + 1 == shard
	end
	local boxes = {}
	for index, road in net.roads do
		local reach = width(road.profile) / 2 + road.profile.sidewalk + 5
		local box = { math.huge, math.huge, -math.huge, -math.huge }
		for _, x in road.axis.stations do
			box = { math.min(box[1], x.p[1] - reach), math.min(box[2], x.p[2] - reach),
				math.max(box[3], x.p[1] + reach), math.max(box[4], x.p[2] + reach) }
		end
		boxes[index] = box
	end
	local function meet(a, b)
		return a[1] <= b[3] and b[1] <= a[3] and a[2] <= b[4] and b[2] <= a[4]
	end
	local needed = {}
	for index = #net.roads, 1, -1 do
		needed[index] = mine(index)
		if not needed[index] then
			for later = index + 1, #net.roads do
				if needed[later] and meet(boxes[index], boxes[later]) then
					needed[index] = true
					break
				end
			end
		end
	end
	for index, road in net.roads do
		if not mine(index) then
			if needed[index] or shard == 1 then
				local stops = not needed[index]
				dress.dress(net, ctx, index, M.openings(net, index), props.Placer.dry(ctx, stops))
			end
			continue
		end
		local drawing = draw.new()
		local near, far = kerb.levels(drawing)
		local openings = M.openings(net, index)
		road.mid = require("road/midblock").stations(net, road)
		cross_section.section(road, M.ends(net, road), openings, drawing)
		bumps.bumps(road, drawing)
		layby.draw(net, index, road, drawing)
		require("road/retaining").walls(road, drawing)
		refuge.refuge(net, road, drawing)
		for _, slip in { road.slip or false, road.branch or false } do
			if slip then
				cross_section.slip_lane(net.roads[slip.host], road, slip, drawing)
			end
		end
		local placer = props.Placer.new(ctx, drawing)
		dress.dress(net, ctx, index, openings, placer)
		dress.exits(net, index, placer)
		tram.dress(net, road, placer)
		footway.ends(net, index, placer)
		emit(drawing, near, far, road.entity, road.id, road.profile.weather, road.profile.grain)
		dress.furnish(ctx, road, openings)
	end
	for n, id in net.order do
		if not mine(n) then
			continue
		end
		local node = net.nodes[id]
		local drawing = draw.new()
		local near, far = kerb.levels(drawing)
		junction.junction(net, node, drawing)
		local worn = util.maxf(node.legs, function(l)
			return width(net.roads[l.road].profile)
		end)
		if worn then
			local p = net.roads[worn.road].profile
			drawing:weather(node.id, p.weather, p.grain)
			near:weather(node.id, p.weather, p.grain)
		end
		local placer = props.Placer.new(ctx, drawing)
		tram_poles.dress(net, node, placer)
		crossing.draw(net, node, drawing, placer)
		node_dress.guard(net, ctx, node, placer)
		node_dress.corners(net, node, placer)
		node_dress.controls(net, ctx, node, drawing)
		drawing:emit(node.id, node.entity.name, node.entity.group)
		near:emit(`{node.id}#kerb`, node.entity.name, node.entity.group, "near")
		far:emit(node.id, node.entity.name, node.entity.group, "far")
	end
end

return M
