-- Bus and tram stops along roads, and the routes that serve them.
--
--   local transit = require("road/transit")
--   transit.lines(profile) -> {{offset, travel, rank, count, bus?}}
--       each traffic lane's centre, meters right of the axis; travel 1 runs
--       from `from` to `to`, -1 back; rank 0 is the innermost.
--   transit.stops(net) -> {Stop}
--       Stop = {id, kind, at, heading, road, side, platform?} plus, for the
--       drawing only, `s`, `index` and `shelter` (a V3 where one is drawn)
--   transit.draw(net, ctx, stops)        shelters at stops placed here
--   transit.routes(net, lanes, stops) -> {{id, kind, stops, path}}
--       lanes: road/lanes.lanes(net) (zero-based `next`)
--   transit.clean(stops) -> the stops as published (drawing fields left out)
--
-- Bus stops: where a road's `bus_stop` props stand (the same places
-- road/dress puts them), and on a bus_lane road without them every
-- `profile.bus_stops` meters (default 400; 0 for none). Tram stops: every
-- `profile.tram_stops` meters on a tram road (default 400; 0 for none), at
-- least one on each road long enough. Stops placed here get a shelter.
local vec = require("vec")
local util = require("road/util")
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local props = require("props")
local place = require("road/place")
local walks = require("road/walks")

local scale, right, sub, length = vec.scale, vec.right, vec.sub, vec.length

local M = {}

M.SPACING = 400
-- Stops stay this far from a road's ends.
local CLEAR = 15

function M.lines(p)
	local out = {}
	if p.traffic == false then
		return out
	end
	local half = pgeo.width(p) / 2
	local lw = p.lane_width
	local added = pgeo.bus_width(p)
	local divide = -half + p.parking + p.bike + added + p.lanes_back * lw + p.median / 2
	for _, pair in { { p.lanes_forward, 1 }, { p.lanes_back, -1 } } do
		local count, side = pair[1], pair[2]
		for rank = 0, count - 1 do
			table.insert(out, {
				offset = divide + side * (p.median / 2 + (rank + 0.5) * lw),
				travel = side,
				rank = rank,
				count = count,
				bus = (p.bus_lane == true and rank == count - 1) or nil,
			})
		end
		if added > 0 and count > 0 then
			table.insert(out, {
				offset = side * (half - p.parking - p.bike - added / 2),
				travel = side,
				rank = count,
				count = count + 1,
				bus = true,
			})
		end
	end
	return out
end

-- The lane a bus (or tram) stops in on `side`.
local function stop_lane(p, side, kind)
	local best = nil
	for _, l in M.lines(p) do
		if l.travel ~= side then
			continue
		end
		if kind == "tram" then
			if l.rank == 0 and not (l.bus and pgeo.bus_width(p) > 0) then
				return l
			end
		elseif best == nil or (l.bus and not best.bus) or (l.bus == best.bus and l.rank > best.rank) then
			best = l
		end
	end
	return best
end

local function heading(d, side)
	return math.deg(math.atan2(d[1] * side, d[2] * side))
end

local function on_bus(p)
	local b = p.bus_lane
	return b == true or (type(b) == "number" and b > 0)
end

-- Where road/dress stands a road's `bus_stop` props on `side`: {s}.
local function dressed(road, openings, side)
	local p = road.profile
	local every = props.spacing(p, "bus_stop")
	local one_way = if side > 0 then p.lanes_forward else p.lanes_back
	if not every or one_way == 0 or p.traffic == false then
		return {}
	end
	local from, to = road.setback[1], road.axis.length - road.setback[2]
	if to - from < 0.5 then
		return {}
	end
	local set = p.props.bus_stop
	local low, high = 0, road.axis.length
	if set and set.along then
		low, high = set.along[1], set.along[2]
	end
	-- road/dress: bus_stop is the 7th of its kinds, at phase 0.6.
	local phase = 0.6 + (if side > 0 then 0 else 0.37)
	local s = (from + 2) + (math.fmod(phase, 1) * math.min(every, to - from))
	local out = {}
	local n = 0
	while s < (to - 2) and n < 2000 do
		local here = s
		s += math.max(every, 0.5)
		n += 1
		if here < low or here > high then
			continue
		end
		local crowded = false
		for _, o in openings do
			if o.slip.side == side then
				local sp = place.span(o.slip)
				local g = o.gap or sp
				if here > math.min(sp[1], g[1]) and here < math.max(sp[2], g[2]) then
					crowded = true
				end
			end
		end
		if not crowded then
			table.insert(out, here)
		end
	end
	return out
end

-- Evenly `every` apart along [from, to], at least one where there is room.
local function spaced(from, to, every)
	local out = {}
	local a, b = from + CLEAR, to - CLEAR
	if every <= 0 or b - a < 0 then
		return out
	end
	local count = math.max(math.floor((b - a) / every + 0.5), 1)
	for k = 0, count - 1 do
		table.insert(out, a + (b - a) * (k + 0.5) / count)
	end
	return out
end

function M.stops(net)
	local network = require("road/network")
	local out = {}
	for index, road in net.roads do
		local p = road.profile
		if p.traffic == false or p.rail or road.slip then
			continue
		end
		local from, to = road.setback[1], road.axis.length - road.setback[2]
		local half = pgeo.width(p) / 2
		local n = 0
		local function add(kind, side, s, shelter)
			local lane = stop_lane(p, side, kind)
			if not lane then
				return
			end
			local x = ax.sample(road.axis, s)
			local stop = {
				id = `{road.id}/{n}`,
				kind = kind,
				at = ax.point(x, lane.offset, 0),
				heading = heading(x.d, side),
				road = road.id,
				side = side,
				s = s,
				index = index,
			}
			n += 1
			if p.sidewalk > 0 then
				local offset, up = walks.line(road, side)
				stop.platform = ax.point(x, offset, up)
				if shelter then
					stop.shelter = ax.point(x, side * (half + math.max(p.sidewalk - 0.8, 0.4)), up)
				end
			end
			table.insert(out, stop)
		end
		local openings = network.openings(net, index)
		for _, side in { 1, -1 } do
			local one_way = if side > 0 then p.lanes_forward else p.lanes_back
			if one_way == 0 then
				continue
			end
			local found = dressed(road, openings, side)
			for _, s in found do
				add("bus", side, s, false)
			end
			if #found == 0 and on_bus(p) then
				for _, s in spaced(from, to, p.bus_stops or M.SPACING) do
					add("bus", side, s, true)
				end
			end
			if p.tram == true then
				for _, s in spaced(from, to, p.tram_stops or M.SPACING) do
					add("tram", side, s, true)
				end
			end
		end
	end
	return out
end

-- Shelters at the stops placed here, a mesh of each road's own.
function M.draw(net, ctx, stops)
	local by_road = {}
	for _, stop in stops do
		if stop.shelter then
			by_road[stop.index] = by_road[stop.index] or {}
			table.insert(by_road[stop.index], stop)
		end
	end
	for index, list in by_road do
		local road = net.roads[index]
		local owner = road.entity
		local set = road.profile.props and road.profile.props.bus_stop
		if set and set.off then
			continue
		end
		local placer = props.Placer.new(ctx)
		for _, stop in list do
			local x = ax.sample(road.axis, stop.s)
			local facing = scale(right(x.d), -stop.side)
			local id = `{owner.id}#{stop.kind}_stop{place.bit(stop.side)}-{string.match(stop.id, "%d+$")}`
			placer:stand(owner, road.profile, "bus_stop", id, stop.shelter, facing)
		end
		placer.drawing:emit(`{owner.id}#stops`, owner.name, owner.group)
	end
end

function M.clean(stops)
	local out = {}
	for _, stop in stops do
		table.insert(out, {
			id = stop.id,
			kind = stop.kind,
			at = stop.at,
			heading = stop.heading,
			road = stop.road,
			side = stop.side,
			platform = stop.platform,
		})
	end
	return out
end

-- Roads of one kind of service grouped into chains: each a list of
-- {road index, dir} (dir 1 from `from` to `to`), following the straightest
-- way on at each node, until every road is in one.
local function chains(net, serves)
	local at_node = {}
	local members = {}
	for i, road in net.roads do
		if serves(road) and not road.slip then
			table.insert(members, i)
			for _, id in { road.from, road.to } do
				at_node[id] = at_node[id] or {}
				table.insert(at_node[id], i)
			end
		end
	end
	local used = {}
	local function heading_at(i, dir, at_end)
		local road = net.roads[i]
		local s = if (dir > 0) == at_end then road.axis.length else 0
		return scale(ax.sample(road.axis, s).d, dir)
	end
	local out = {}
	-- Start at a road with an end no other member meets, else any.
	local function degree(id)
		return #(at_node[id] or {})
	end
	local order = {}
	for _, i in members do
		local road = net.roads[i]
		if degree(road.from) == 1 or degree(road.to) == 1 then
			table.insert(order, i)
		end
	end
	for _, i in members do
		table.insert(order, i)
	end
	for _, start in order do
		if used[start] then
			continue
		end
		local road = net.roads[start]
		local dir = if degree(road.from) == 1 or degree(road.to) ~= 1 then 1 else -1
		local list = {}
		local i = start
		while i and #list < 1000 do
			used[i] = true
			table.insert(list, { i, dir })
			local r = net.roads[i]
			local node = if dir > 0 then r.to else r.from
			local h = heading_at(i, dir, true)
			local best, best_dir, best_dot = nil, nil, -0.5
			for _, j in at_node[node] or {} do
				if used[j] then
					continue
				end
				local rj = net.roads[j]
				local dj = if rj.from == node then 1 else -1
				local hj = heading_at(j, dj, false)
				local dt = vec.dot(h, hj)
				if dt > best_dot then
					best, best_dir, best_dot = j, dj, dt
				end
			end
			i, dir = best, best_dir
		end
		table.insert(out, list)
	end
	return out
end

local function near3(a, b)
	local x, y, z = a[1] - b[1], a[2] - b[2], a[3] - b[3]
	return x * x + y * y + z * z
end

-- A route's path over a chain one way: lane by lane, through the links
-- between them where lanes.json has one.
local function walk_lanes(net, lanes, by_road, chain, flag)
	local path = {}
	local function append(points)
		for _, q in points do
			if #path == 0 or near3(path[#path], q) > 1e-4 then
				table.insert(path, { q[1], q[2], q[3] })
			end
		end
	end
	-- Lanes on road i heading dir, flagged ones first.
	local function candidates(i, dir)
		local road = net.roads[i]
		local start = ax.sample(road.axis, if dir > 0 then 0 else road.axis.length).p
		local found, other = {}, {}
		for _, k in by_road[road.id] or {} do
			local lane = lanes[k]
			if lane.turn ~= nil then
				continue
			end
			local first, last = lane.points[1], lane.points[#lane.points]
			local d0 = length(sub({ first[1], first[3] }, start))
			local d1 = length(sub({ last[1], last[3] }, start))
			if d0 < d1 then
				if lane[flag] then
					table.insert(found, k)
				else
					table.insert(other, k)
				end
			end
		end
		for _, k in other do
			table.insert(found, k)
		end
		return found
	end
	local current = nil
	for _, item in chain do
		local options = candidates(item[1], item[2])
		if #options == 0 then
			current = nil
			continue
		end
		local chosen = options[1]
		if current then
			-- Through the link from the lane before into one of these.
			local link = nil
			local target = nil
			for _, li in lanes[current].next do
				local l = lanes[li + 1]
				for _, ni in l.next do
					for _, o in options do
						if ni + 1 == o and (target == nil or (lanes[o][flag] and not lanes[target][flag])) then
							link, target = li + 1, o
						end
					end
				end
			end
			if link then
				append(lanes[link].points)
				chosen = target
			end
		end
		append(lanes[chosen].points)
		current = chosen
	end
	return path
end

function M.routes(net, lanes, stops)
	-- 1-based copies of the lanes, indexed by road.
	local list = {}
	local by_road = {}
	for k, lane in lanes do
		list[k] = lane
		by_road[lane.on] = by_road[lane.on] or {}
		table.insert(by_road[lane.on], k)
	end
	local by_index = {}
	for _, stop in stops do
		by_index[stop.index] = by_index[stop.index] or {}
		table.insert(by_index[stop.index], stop)
	end
	local bus_stopped = {}
	for _, stop in stops do
		if stop.kind == "bus" then
			bus_stopped[stop.road] = true
		end
	end
	local out = {}
	for _, kind in { "bus", "tram" } do
		local function serves(road)
			local p = road.profile
			if p.traffic == false or p.rail then
				return false
			elseif kind == "tram" then
				return p.tram == true
			end
			return on_bus(p) or bus_stopped[road.id] == true
		end
		local flag = kind
		local n = 0
		for _, chain in chains(net, serves) do
			-- Out along the chain and back.
			local back = {}
			for k = #chain, 1, -1 do
				table.insert(back, { chain[k][1], -chain[k][2] })
			end
			local path = walk_lanes(net, list, by_road, chain, flag)
			for _, q in walk_lanes(net, list, by_road, back, flag) do
				table.insert(path, q)
			end
			local ids = {}
			for _, run in { chain, back } do
				for _, item in run do
					local found = {}
					for _, stop in by_index[item[1]] or {} do
						if stop.kind == kind and stop.side == item[2] then
							table.insert(found, stop)
						end
					end
					table.sort(found, function(a, b)
						return a.s * item[2] < b.s * item[2]
					end)
					for _, stop in found do
						table.insert(ids, stop.id)
					end
				end
			end
			if #path < 2 then
				continue
			end
			n += 1
			local route = { id = `{kind}-{n}`, kind = kind, path = path }
			if #ids > 0 then
				route.stops = ids
			end
			table.insert(out, route)
		end
	end
	return out
end

M.chains = chains
M.on_bus = on_bus
M.stop_lane = stop_lane

return M
