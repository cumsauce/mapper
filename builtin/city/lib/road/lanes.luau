-- Lanes and signals read from the network.
--
--   local lanes = require("road/lanes")
--   lanes.lanes(net)    -> array of {on, points = {{x, y, z}...}, next = {...},
--                          turn?, beside?, leaves?}; indices in `next`, `beside`
--                          and `leaves` are zero-based.
--   lanes.signals(net)  -> array of {node, phases = {{ids}, {ids}}}
--   lanes.turn(from, to) -> "through" | "u_turn" | "right" | "left"
local vec = require("vec")
local util = require("road/util")
local presets = require("road/presets")
local ax = require("road/axis")
local network = require("road/network")

local add, scale, dot, cross = vec.add, vec.scale, vec.dot, vec.cross
local TAU = util.TAU
local width = presets.width
local STOP = network.STOP

local M = {}

function M.turn(from, to)
	local a, b = { from[1], from[3] }, { to[1], to[3] }
	local angle = math.atan2(cross(a, b), dot(a, b))
	if math.abs(angle) < 0.6 then
		return "through"
	elseif math.abs(angle) > 2.8 then
		return "u_turn"
	elseif angle > 0 then
		return "right"
	end
	return "left"
end

-- Which turn lane a road's approaches get: -1 left, 1 right, or nil.
local function pocket(profile)
	if profile.turn_lane <= 0 then
		return nil
	elseif profile.median >= 2.5 then
		return -1
	elseif profile.parking >= 2.2 then
		return 1
	end
	return nil
end

-- Lanes are built 1-based (`lanes[i]`, `next` holding 1-based indices) and
-- turned zero-based on the way out.
function M.lanes(net)
	local lanes = {}
	local arriving = {}
	local leaving = {}
	local outer = {}
	local ramps = {}
	local function push(map, key, value)
		map[key] = map[key] or {}
		table.insert(map[key], value)
	end
	for r, road in net.roads do
		local profile = road.profile
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		if to - from < 0.05 then
			continue
		end
		local function line(offset, a, b)
			local points = {}
			for _, x in ax.span(road.axis, a, b) do
				table.insert(points, ax.point(x, offset, 0))
			end
			return points
		end
		local function reverse(t)
			local n = #t
			for i = 1, math.floor(n / 2) do
				t[i], t[n + 1 - i] = t[n + 1 - i], t[i]
			end
		end
		if road.slip then
			local slip = road.slip
			local points = line(0, from, to)
			if slip.exit then
				reverse(points)
			end
			local index = #lanes + 1
			if road.branch then
				-- It starts and ends on roads, not at intersections.
			elseif slip.exit then
				push(arriving, road.from, {
					lane = index,
					road = r,
					rank = 0,
					lanes = 1,
				})
			else
				push(leaving, road.from, { index, r })
			end
			table.insert(ramps, { index, slip, road.branch })
			table.insert(lanes, { on = road.id, points = points, next = {} })
			continue
		end
		local ends = network.ends(net, road)
		local divide = -width(profile) / 2
			+ profile.parking
			+ profile.bike
			+ profile.lanes_back * profile.lane_width
			+ profile.median / 2
		for _, pair in { { profile.lanes_forward, 1 }, { profile.lanes_back, -1 } } do
			local count, side = pair[1], pair[2]
			local start, finish = road.from, road.to
			local far = if side > 0 then 2 else 1
			if side < 0 then
				start, finish = finish, start
			end
			local extra = pocket(profile)
			if
				not (count > 0 and ends[far] == "stop" and to - from > profile.turn_lane + 2 * STOP)
			then
				extra = nil
			end
			local name = if extra == nil then nil elseif extra < 0 then "left" else "right"
			local first = nil
			for rank = 0, count - 1 do
				local offset = divide + side * (profile.median / 2 + (rank + 0.5) * profile.lane_width)
				local points = line(offset, from, to)
				if side < 0 then
					reverse(points)
				end
				local index = #lanes + 1
				first = first or index
				outer[`{r}:{side > 0}`] = index
				push(leaving, start, { index, r })
				push(arriving, finish, {
					lane = index,
					road = r,
					rank = rank,
					lanes = count,
					pocket = name,
				})
				table.insert(lanes, { on = road.id, points = points, next = {} })
			end
			if extra == nil or first == nil then
				continue
			end
			local bend = extra
			local offset = if bend < 0 then divide else side * (width(profile) / 2 - profile.parking / 2)
			local near = if side > 0
				then { to - profile.turn_lane, to }
				else { from, from + profile.turn_lane }
			local points = line(offset, near[1], near[2])
			if side < 0 then
				reverse(points)
			end
			local beside = if bend < 0 then first else first + count - 1
			push(arriving, finish, {
				lane = #lanes + 1,
				road = r,
				rank = if bend < 0 then 0 else count - 1,
				lanes = count,
				only = name,
				pocket = name,
			})
			table.insert(lanes, {
				on = road.id,
				points = points,
				next = {},
				turn = name,
				beside = beside,
			})
		end
	end
	for _, item in ramps do
		local index, slip, branch = item[1], item[2], item[3]
		lanes[index].beside = outer[`{slip.host}:{slip.side > 0}`]
		if branch then
			lanes[index].leaves = outer[`{branch.host}:{branch.side > 0}`]
		end
	end
	local function heading(points, from)
		local a, b = points[from], points[from + 1]
		return { b[1] - a[1], b[2] - a[2], b[3] - a[3] }
	end
	for _, id in net.order do
		local node = net.nodes[id]
		local degree = #node.legs
		for _, a in arriving[id] or {} do
			local count = #lanes[a.lane].points
			local din = heading(lanes[a.lane].points, count - 1)
			local p = lanes[a.lane].points[count]
			local ways = {}
			for _, item in leaving[id] or {} do
				local b, to = item[1], item[2]
				-- No turning back, except at a dead end.
				if to ~= a.road or degree == 1 then
					table.insert(ways, { b, M.turn(din, heading(lanes[b].points, 1)) })
				end
			end
			local function allowed(way)
				if a.only then
					return way == a.only
				elseif degree < 3 then
					return true
				elseif node.control == "roundabout" and a.lanes == 1 then
					return true
				elseif way == "left" then
					return a.rank == 0 and a.pocket ~= "left"
				elseif way == "right" then
					return a.rank + 1 == a.lanes and a.pocket ~= "right"
				end
				return true
			end
			local chosen = {}
			for _, w in ways do
				if allowed(w[2]) then
					table.insert(chosen, w)
				end
			end
			-- A lane with nowhere it may go may go anywhere.
			if #chosen == 0 and a.only == nil then
				chosen = ways
			end
			for _, w in chosen do
				local b, way = w[1], w[2]
				local q = lanes[b].points[1]
				local points
				if node.control == "roundabout" and node.ring > 0 then
					local k = math.min(a.rank, node.circles - 1)
					local lane = (node.ring - node.island) / node.circles
					local inner = node.island + (k + 0.5) * lane
					local outer_r = node.island + (node.circles - 0.5) * lane
					local function angle(v)
						return math.atan2(v[3] - node.p[2], v[1] - node.p[1])
					end
					local start = angle(p) - 0.25
					local sweep = util.rem(start - (angle(q) + 0.25), TAU)
					local steps = math.max(math.ceil(sweep / 0.3), 1)
					points = { p }
					for k2 = 0, steps do
						local t = k2 / steps
						local drift = util.clamp((t - 0.4) / 0.6, 0, 1)
						local radius = inner + (outer_r - inner) * drift * drift * (3 - 2 * drift)
						local ang = start - sweep * t
						local c = add(node.p, scale({ math.cos(ang), math.sin(ang) }, radius))
						table.insert(points, { c[1], node.y, c[2] })
					end
					table.insert(points, q)
				else
					points = {}
					local c = { node.p[1], node.y, node.p[2] }
					for k2 = 0, 8 do
						local t = k2 / 8
						local u = 1 - t
						local v = {}
						for i = 1, 3 do
							v[i] = u * u * p[i] + 2 * u * t * c[i] + t * t * q[i]
						end
						table.insert(points, v)
					end
				end
				local index = #lanes + 1
				table.insert(lanes[a.lane].next, index)
				table.insert(lanes, {
					on = id,
					points = points,
					next = { b },
					turn = way,
				})
			end
		end
	end
	-- Zero-based.
	for _, lane in lanes do
		for i, v in lane.next do
			lane.next[i] = v - 1
		end
		lane.next = util.array(lane.next)
		if lane.beside then
			lane.beside -= 1
		end
		if lane.leaves then
			lane.leaves -= 1
		end
	end
	return util.array(lanes)
end

function M.signals(net)
	local found = {}
	for _, id in net.order do
		local node = net.nodes[id]
		if node.control ~= "signals" or #node.legs < 2 then
			continue
		end
		local phases = { {}, {} }
		for _, leg in node.legs do
			local phase = if math.abs(dot(leg.d, node.legs[1].d)) < 0.7 then 2 else 1
			table.insert(phases[phase], net.roads[leg.road].id)
		end
		table.insert(found, { node = id, phases = { util.array(phases[1]), util.array(phases[2]) } })
	end
	return util.array(found)
end

return M
