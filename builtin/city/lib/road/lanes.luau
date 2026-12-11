-- Lanes and signals read from the network.
--
--   local lanes = require("road/lanes")
--   lanes.lanes(net)    -> array of {on, points = {{x, y, z}...}, next = {...},
--                          turn?, beside?, leaves?, bus?, tram?, rail?}; indices
--                          in `next`, `beside` and `leaves` are zero-based.
--                          bus: a bus lane; tram: trams run in it too; rail: a
--                          railway track, not for road vehicles. Roads with
--                          `traffic: false` have none.
--   lanes.signals(net)  -> array of {node, phases = {{ids}, {ids}}}
--   lanes.turn(from, to) -> "through" | "u_turn" | "right" | "left"
--   lanes.hermite(p, dp, q, dq, n) -> {V3}  a cubic from p heading dp to q
--                          heading dq, n points without the first
local vec = require("@std/vec")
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

-- A cubic from `p` heading `dp` to `q` heading `dq` (all {x, y, z}),
-- without its first point.
local function hermite(p, dp, q, dq, n)
	local function flat(v)
		local l = math.sqrt(v[1] * v[1] + v[3] * v[3])
		if l < 1e-6 then
			return { 0, 0, 0 }
		end
		return { v[1] / l, 0, v[3] / l }
	end
	local reach = math.sqrt((q[1] - p[1]) ^ 2 + (q[3] - p[3]) ^ 2) * 0.4
	local a, b = flat(dp), flat(dq)
	local c1 = { p[1] + a[1] * reach, p[2], p[3] + a[3] * reach }
	local c2 = { q[1] - b[1] * reach, q[2], q[3] - b[3] * reach }
	local out = {}
	for k = 1, n do
		local t = k / n
		local u = 1 - t
		local v = {}
		for i = 1, 3 do
			v[i] = u * u * u * p[i] + 3 * u * u * t * c1[i] + 3 * u * t * t * c2[i] + t * t * t * q[i]
		end
		table.insert(out, v)
	end
	return out
end

-- A lane's way round a roundabout from `p` (heading `din`) to `q` (heading
-- `dout`): a curve onto its own circle, which it keeps until its exit, and a
-- curve off it. Traffic goes round clockwise seen from above (+z down), the
-- lane of `rank` on circle `rank` counted from the island.
function M.circulate(node, rank, p, din, q, dout)
	local k = math.min(rank, node.circles - 1)
	local lane = (node.ring - node.island) / node.circles
	local radius = node.island + (k + 0.5) * lane
	local c = node.p
	local function angle(v)
		return math.atan2(v[3] - c[2], v[1] - c[1])
	end
	local function on(ang)
		return { c[1] + math.cos(ang) * radius, node.y, c[2] + math.sin(ang) * radius }
	end
	local function along(ang)
		-- Clockwise: the angle falls.
		return { math.sin(ang), 0, -math.cos(ang) }
	end
	local function lead(v)
		local d = math.sqrt((v[1] - c[1]) ^ 2 + (v[3] - c[2]) ^ 2)
		-- Room to turn on: more the further the lane has to come in.
		return util.clamp(1.2 * (d - radius) / radius, 0.25, 1.1)
	end
	local ap, aq = angle(p), angle(q)
	local gap = util.rem(ap - aq, TAU)
	if gap < 0.3 then
		gap += TAU
	end
	local enter, leave = lead(p), lead(q)
	-- A short way round shares what room there is.
	local most = gap * 0.8
	if enter + leave > most then
		local f = most / (enter + leave)
		enter, leave = enter * f, leave * f
	end
	local from, to = ap - enter, aq + leave
	local sweep = util.rem(from - to, TAU)
	if sweep > gap then
		sweep = 0
	end
	local points = { p }
	local start = on(from)
	for _, v in hermite(p, din, start, along(from), 8) do
		table.insert(points, v)
	end
	local steps = math.max(math.ceil(sweep / 0.15), 1)
	for s = 1, steps do
		table.insert(points, on(from - sweep * s / steps))
	end
	local finish = from - sweep
	for _, v in hermite(on(finish), along(finish), q, dout, 8) do
		table.insert(points, v)
	end
	return points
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
		if to - from < 0.05 or profile.traffic == false then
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
		local bus_added = presets.bus_width(profile)
		local divide = -width(profile) / 2
			+ profile.parking
			+ profile.bike
			+ bus_added
			+ profile.lanes_back * profile.lane_width
			+ profile.median / 2
		-- Flags a lane carries into lanes.json.
		local function flag(lane, rank, count)
			if profile.bus_lane == true and rank == count - 1 then
				lane.bus = true
			end
			if profile.tram == true and rank == 0 then
				lane.tram = true
			end
			if profile.rail == true then
				lane.rail = true
			end
			return lane
		end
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
				table.insert(lanes, flag({ on = road.id, points = points, next = {} }, rank, count))
			end
			-- An added bus lane runs outside the others, and may turn right too.
			if bus_added > 0 and count > 0 then
				local offset = side * (width(profile) / 2 - profile.parking - profile.bike - bus_added / 2)
				local points = line(offset, from, to)
				if side < 0 then
					reverse(points)
				end
				local index = #lanes + 1
				push(leaving, start, { index, r })
				push(arriving, finish, {
					lane = index,
					road = r,
					rank = count,
					lanes = count + 1,
				})
				table.insert(lanes, { on = road.id, points = points, next = {}, bus = true })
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
	local function railway(r)
		return net.roads[r].profile.rail == true
	end
	for _, id in net.order do
		local node = net.nodes[id]
		-- Roads only reach roads, and railways railways, here.
		local function degree_of(rail)
			local n = 0
			for _, leg in node.legs do
				local p = net.roads[leg.road].profile
				if p.traffic ~= false and (p.rail == true) == rail then
					n += 1
				end
			end
			return n
		end
		local bulb = nil
		if node.control == "turnaround" and #node.legs == 1 then
			local leg = node.legs[1]
			if node.bulb > leg.half + 0.5 then
				-- A circle like a roundabout's without its island.
				local lw = net.roads[leg.road].profile.lane_width
				bulb = {
					p = node.p,
					y = node.y,
					ring = node.bulb,
					island = math.max(node.bulb - 1.5 * lw, 0),
					circles = 1,
				}
			end
		end
		for _, a in arriving[id] or {} do
			local mine = railway(a.road)
			local degree = degree_of(mine)
			local count = #lanes[a.lane].points
			local din = heading(lanes[a.lane].points, count - 1)
			local p = lanes[a.lane].points[count]
			local ways = {}
			for _, item in leaving[id] or {} do
				local b, to = item[1], item[2]
				-- No turning back, except at a dead end.
				if railway(to) == mine and (to ~= a.road or degree == 1) then
					table.insert(ways, { b, M.turn(din, heading(lanes[b].points, 1)), to })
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
					points = M.circulate(node, a.rank, p, din, q, heading(lanes[b].points, 1))
				elseif bulb and w[3] == a.road then
					-- Round the turnaround's bulb and back the way it came.
					points = M.circulate(bulb, 0, p, din, q, heading(lanes[b].points, 1))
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
				local link = {
					on = id,
					points = points,
					next = { b },
					turn = way,
				}
				-- A track runs on through; a tram follows its rails.
				link.rail = lanes[a.lane].rail
				if lanes[a.lane].tram and lanes[b].tram then
					link.tram = true
				end
				table.insert(lanes, link)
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
			local p = net.roads[leg.road].profile
			if p.traffic == false or (node.level_crossing and p.rail == true) then
				continue
			end
			local phase = if math.abs(dot(leg.d, node.legs[1].d)) < 0.7 then 2 else 1
			table.insert(phases[phase], net.roads[leg.road].id)
		end
		table.insert(found, { node = id, phases = { util.array(phases[1]), util.array(phases[2]) } })
	end
	return util.array(found)
end

M.hermite = hermite

return M
