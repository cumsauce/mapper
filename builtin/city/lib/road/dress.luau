-- What stands on and beside roads: tunnels, piers, barriers, signs and
-- furniture. What stands at intersections is road/node_dress.
--
--   local dress = require("road/dress")
--   dress.tunnel(net, index, placer) -> {{a, b}...}  stretches under the ground
--   dress.dress(net, ctx, index, openings, placer)
--       also lists each bus_stop it stands in net.bus_stops:
--       {road (index), side, s, at (V3), facing (V2)}
--   dress.exits(net, index, placer)
--   dress.destination(net, ramp) -> what an exit ramp's signs read
--   dress.furnish(ctx, road, openings)
--   dress.ground(p) -> height or nil              terrain.ground for a V2
local vec = require("@std/vec")
local util = require("road/util")
local presets = require("road/presets")
local ax = require("road/axis")
local network = require("road/network")
local props = require("props")
local portal = require("road/portal")

local add, sub, scale, right, dot, length = vec.add, vec.sub, vec.scale, vec.right, vec.dot, vec.length
local PI, TAU = util.PI, util.TAU
local width = presets.width
local DEPTH, PIER_FROM = network.DEPTH, network.PIER_FROM

-- A road this far under the ground tunnels; this much headroom inside.
-- How far along the street long furniture reaches from its middle.
local SPREAD = { bench = 0.9, bus_stop = 1.6 }
local TUNNEL = 6
local BORE = 5

local spacing = require("@std/spacing")

local M = {}

local place = require("road/place")
local at, flat, floor_at, bit, span, shift = place.at, place.flat, place.floor_at, place.bit, place.span, place.shift
M.ground = place.ground
M.span = span


function M.tunnel(net, index, placer)
	local road = net.roads[index]
	local profile, axis, owner = road.profile, road.axis, road.entity
	local function over(s)
		local x = ax.sample(axis, s)
		local g = M.ground(x.p)
		return if g then g - x.y else 0
	end
	local steps = math.max(math.ceil(axis.length / 2), 1)
	local function s_of(i)
		return axis.length * i / steps
	end
	local runs = {}
	for i = 0, steps do
		if over(s_of(i)) <= TUNNEL then
			continue
		end
		local last = runs[#runs]
		if last and s_of(i) <= last[2] + 0.01 then
			continue
		end
		local a, b = i, i
		while a > 0 and over(s_of(a - 1)) > 1.5 do
			a -= 1
		end
		while b < steps and over(s_of(b + 1)) > 1.5 do
			b += 1
		end
		table.insert(runs, { s_of(a), s_of(b) })
	end
	local wide = width(profile) / 2 + profile.sidewalk + 0.4
	local WALL = "#8e8b85"
	local d = placer.drawing
	for n0, run in runs do
		local n = n0 - 1
		local a, b = run[1], run[2]
		local pieces = math.max(math.ceil((b - a) / 3), 1)
		local function at_s(k)
			return ax.sample(axis, a + (b - a) * k / pieces)
		end
		local P = ax.point
		for k = 0, pieces - 1 do
			local p, q = at_s(k), at_s(k + 1)
			local inward = right(p.d)
			for _, side in { -1, 1 } do
				d:quad(WALL, {
					P(p, side * wide, -0.3),
					P(q, side * wide, -0.3),
					P(q, side * wide, BORE),
					P(p, side * wide, BORE),
				}, { -side * inward[1], 0, -side * inward[2] })
			end
			d:quad(WALL, {
				P(p, -wide, BORE),
				P(q, -wide, BORE),
				P(q, wide, BORE),
				P(p, wide, BORE),
			}, { 0, -1, 0 })
			if k % 5 == 2 then
				d:quad("glow:#ffdca0", {
					P(p, -0.4, BORE - 0.03),
					P(q, -0.4, BORE - 0.03),
					P(q, 0.4, BORE - 0.03),
					P(p, 0.4, BORE - 0.03),
				}, { 0, -1, 0 })
				local id = `{owner.id}#bore{n}-{k}`
				placer:light(owner, profile.lamp_light, id, P(p, 0, BORE - 6), { 0, 0 })
			end
		end
		for _, item in { { at_s(0), -1 }, { at_s(pieces), 1 } } do
			local e, out = item[1], item[2]
			-- Up to the hillside just inside, to close the cut face.
			local high = BORE + 1.5
			for _, back in { 2, 4, 6 } do
				high = math.max(high, over(e.s - out * back) + 0.8)
			end
			high = math.min(high, BORE + 6)
			local toward = { e.d[1] * out, 0, e.d[2] * out }
			local away = { -toward[1], -toward[2], -toward[3] }
			local function slab(x0, x1, y0, y1)
				local p = { P(e, x0, y0), P(e, x1, y0), P(e, x1, y1), P(e, x0, y1) }
				d:quad(WALL, p, toward)
				d:quad(WALL, p, away)
			end
			slab(-wide - 7, -wide, -0.3, high)
			slab(wide, wide + 7, -0.3, high)
			slab(-wide, wide, BORE, high)
		end
	end
	return runs
end

local KINDS = {
	"lamp",
	"tree",
	"bench",
	"bin",
	"hydrant",
	"speed_sign",
	"bus_stop",
	"utility_pole",
	"parked_car",
	"cone",
	"roadwork",
}
local PHASES = { 0.5, 0.2, 0.7, 0.35, 0.85, 0.15, 0.6, 0.4, 0.1, 0.05, 0.9 }

function M.dress(net, ctx, index, openings, placer)
	local road = net.roads[index]
	local profile, axis, owner = road.profile, road.axis, road.entity
	local from, to = road.setback[1], axis.length - road.setback[2]
	if (to - from) < 0.5 then
		return
	end
	local half = width(profile) / 2
	local edge = half + profile.sidewalk
	local P = ax.point
	-- Piers, moved along where one would land on a road below.
	-- A dry placer (another shard draws this road) needs only what makes room
	-- on the network: no piers or barriers, and with `stops` bus stops alone.
	local every = props.spacing(profile, "pier_column")
	if every and not rawget(placer, "dry") then
		local s = from + math.min(every / 2, (to - from) / 2)
		local n = 0
		while s < to and n < 2000 do
			local clear = nil
			for _, sh in { 0, 3, -3, 6, -6, 9, -9 } do
				local x = ax.sample(axis, util.clamp(s + sh, from, to))
				if (x.y - floor_at(x.p)) >= PIER_FROM and not network.road_below(net, index, x.p, x.y) then
					clear = x
					break
				end
			end
			if clear then
				local x = clear
				local id = `{owner.id}#pier{n}`
				placer:pier(owner, profile, id, at(x.p, x.y - DEPTH), floor_at(x.p), x.d, math.min(width(profile), 8))
			end
			s = s + math.max(every, 4)
			n += 1
		end
	end
	local buried = M.tunnel(net, index, placer)
	portal.add(net, index, placer, buried)
	local function in_runs(v)
		for _, r in buried do
			if v > r[1] and v < r[2] then
				return true
			end
		end
		return false
	end
	-- A ramp stays open where it runs onto the road it joins.
	local function merging(p, y)
		for _, slip in { road.slip or false, road.branch or false } do
			if not slip then
				continue
			end
			local host = net.roads[slip.host]
			local s = slip.s
			for _ = 1, 4 do
				local x = ax.sample(host.axis, s)
				s = util.clamp(x.s + dot(sub(p, x.p), x.d), 0, host.axis.length)
			end
			local x = ax.sample(host.axis, s)
			if
				math.abs(x.y - y) < 2
				and length(sub(p, x.p))
					< (((width(host.profile) / 2) + host.profile.sidewalk) + width(profile))
			then
				return true
			end
		end
		return false
	end
	for _, side in { -1, 1 } do
		local joining = {}
		for _, o in openings do
			if o.slip.side == side then
				table.insert(joining, o)
			end
		end
		-- Barriers along raised edges, round any slip lane.
		local piece = props.spacing(profile, "barrier")
		if piece and not rawget(placer, "dry") then
			local count = math.min(math.ceil((to - from) / math.max(piece, 0.5)), 5000)
			local function s_of(k)
				return from + (((to - from) * k) / count)
			end
			local up = math.min(profile.curb_height, if profile.sidewalk > 0 then 1 else 0)
			for n = 0, count - 1 do
				local ends = {}
				for j, s in { s_of(n), s_of(n + 1) } do
					local x = ax.sample(axis, s)
					local push = 0
					for _, o in joining do
						push = math.max(push, shift(o, s))
					end
					ends[j] = P(x, side * ((edge - 0.15) + push), up)
				end
				local x = ax.sample(axis, (s_of(n) + s_of(n + 1)) / 2)
				local crossed = false
				for _, o in joining do
					if o.gap and x.s > o.gap[1] and x.s < o.gap[2] then
						crossed = true
					end
				end
				if
					(x.y - floor_at(x.p)) < 1
					or in_runs(x.s)
					or crossed
					or merging(flat(P(x, side * edge, 0)), x.y)
				then
					continue
				end
				local id = `{owner.id}#rail{bit(side)}-{n}`
				placer:barrier(owner, profile, id, ends, scale(right(x.d), -side))
			end
		end
		for order, kind in KINDS do
			local every = props.spacing(profile, kind)
			if not every or (placer.stops and kind ~= "bus_stop") then
				continue
			end
			local set = profile.props[kind]
			-- Authored furniture stands in for the usual lamps.
			if kind == "lamp" and #road.furniture > 0 and not set then
				continue
			end
			if kind == "utility_pole" and side < 0 then
				continue
			end
			local low, high = 0, axis.length
			if set and set.along then
				low, high = set.along[1], set.along[2]
			end
			local last = nil
			local one_way = if side > 0 then profile.lanes_forward else profile.lanes_back
			if (kind == "speed_sign" or kind == "bus_stop") and (one_way == 0 or profile.traffic == false) then
				continue
			end
			local phase = (PHASES[order]) + (if side > 0 then 0 else 0.37)
			local s = (from + 2) + (math.fmod(phase, 1) * math.min(every, to - from))
			local n = 0
			while s < (to - 2) and n < 2000 do
				local here = s
				s = s + math.max(every, 0.5)
				n += 1
				local x = ax.sample(axis, here)
				local crowded = false
				for _, o in joining do
					local sp = span(o.slip)
					local g = o.gap or sp
					if here > math.min(sp[1], g[1]) and here < math.max(sp[2], g[2]) then
						crowded = true
					end
				end
				local raised = (x.y - floor_at(x.p)) >= 1
				-- Nothing from the street goes into a tunnel.
				if in_runs(here) then
					continue
				end
				if here < low or here > high then
					continue
				end
				-- Cars stay out of a coned-off stretch.
				local works = false
				for _, k in { "cone", "roadwork" } do
					local p = profile.props[k]
					if p and not p.off and (p.along == nil or (here > p.along[1] - 4 and here < p.along[2] + 4)) then
						works = true
					end
				end
				if kind == "parked_car" and works then
					continue
				end
				-- Some bays stand empty.
				if kind == "parked_car" and noise({ here * 0.7, side }, { 1, 1 }, 91) < 0.35 then
					continue
				end
				local in_road = kind == "parked_car" or kind == "cone" or kind == "roadwork"
				local out
				if kind == "parked_car" then
					out = -math.max(profile.parking, 2.2) / 2
				elseif kind == "cone" or kind == "roadwork" then
					out = -0.8
				elseif profile.sidewalk == 0 then
					out = if raised then 0.1 else (0.9 + profile.shoulder)
				elseif kind == "tree" then
					out = 0.9
				elseif kind == "bench" or kind == "bus_stop" then
					out = math.max(profile.sidewalk - 0.8, 0.4)
				else
					out = 0.45
				end
				local spot = side * (half + out)
				local up = if profile.sidewalk > 0 and not in_road then profile.curb_height else 0
				local base = P(x, spot, up)
				if crowded or merging(flat(base), x.y) then
					continue
				end
				-- Trees and benches would stand in the air on a bare deck.
				if raised and profile.sidewalk == 0 and (kind == "tree" or kind == "bench") then
					continue
				end
				-- Clear of what already stands, this road's or another's at a
				-- corner; a bus stop always stands.
				net.room = net.room or spacing.new()
				if not net.room.keep(kind, { base[1], base[3] }, nil, kind == "bus_stop") then
					continue
				end
				local facing
				if kind == "speed_sign" or kind == "roadwork" then
					facing = scale(x.d, -side)
				elseif kind == "parked_car" then
					facing = scale(x.d, side)
				else
					facing = scale(right(x.d), -side)
				end
				local id = `{owner.id}#{kind}{bit(side)}-{n}`
				if kind == "bus_stop" then
					-- Where each stop stands, for road/transit's `stops`.
					net.bus_stops = net.bus_stops or {}
					table.insert(net.bus_stops, { road = index, side = side, s = here, at = base, facing = facing })
				end
				if kind == "lamp" then
					local lit = `{owner.id}#glow{bit(side)}-{n}`
					placer:light(owner, profile.lamp_light, lit, base, facing)
				end
				if kind == "utility_pole" then
					local before = last
					last = base
					if before then
						placer:wires(before, base)
					end
				end
				-- A car stands on its wheels along the street's grade; long
				-- furniture stands level on the lower of its ends.
				local rise = nil
				local reach = SPREAD[kind]
				if kind == "parked_car" or reach then
					local a = ax.sample(axis, math.max(here - 2, 0))
					local b = ax.sample(axis, math.min(here + 2, axis.length))
					local run = math.sqrt((b.p[1] - a.p[1]) ^ 2 + (b.p[2] - a.p[2]) ^ 2)
					if run > 0.5 then
						local grade = (b.y - a.y) / run
						if kind == "parked_car" then
							rise = grade * (if dot(facing, x.d) < 0 then -1 else 1)
						else
							base = { base[1], base[2] - math.abs(grade) * reach, base[3] }
						end
					end
				end
				local text = nil
				if kind == "speed_sign" and profile.speed_limit then
					text = tostring(profile.speed_limit)
				end
				placer:stand(owner, profile, kind, id, base, facing, text, rise)
			end
		end
	end
end

-- What a road is called on a sign: its name, else its ID without the
-- segment number (`hw-2` reads HW).
local function called(road)
	local name = road.entity.name
	if type(name) == "string" and name ~= "" and name ~= "Road" and name ~= "Ramp" then
		return name
	end
	return (string.gsub(road.id, "%-%d+$", ""))
end

-- Where an exit ramp leads, for its signs: the ramp's `merge.sign`, else the
-- road a ramp between roads joins, else the other road at the intersection
-- the ramp ends at, else EXIT.
function M.destination(net, ramp)
	local merge = ramp.entity.kind.merge
	if merge and type(merge.sign) == "string" and merge.sign ~= "" then
		return merge.sign
	end
	if ramp.branch and ramp.slip then
		return called(net.roads[ramp.slip.host])
	end
	local node = net.nodes[ramp.from]
	local found = {}
	for _, leg in if node then node.legs else {} do
		local road = net.roads[leg.road]
		if road ~= ramp and not road.slip and not found[road.id] then
			found[road.id] = called(road)
		end
	end
	local names, seen = {}, {}
	for _, name in found do
		if not seen[name] then
			seen[name] = true
			table.insert(names, name)
		end
	end
	table.sort(names)
	if #names > 0 then
		return table.concat(names, " / ")
	end
	return "EXIT"
end

-- Signs before each exit from this road, and a cushion where it splits.
function M.exits(net, index, placer)
	local road = net.roads[index]
	local profile, owner = road.profile, road.entity
	if not profile.markings then
		return
	end
	local half = width(profile) / 2
	for n0, ramp in net.roads do
		local n = n0 - 1
		local slip = ramp.branch
		if not slip and ramp.slip and ramp.slip.exit then
			slip = ramp.slip
		end
		if not slip or slip.host ~= index then
			continue
		end
		local travel = slip.side
		local destination = M.destination(net, ramp)
		local spots = {
			{ "exit_sign", slip.s - travel * (slip.lane + slip.taper + 100), half + 2 },
			{ "exit_sign", slip.s - travel * slip.lane, half + width(ramp.profile) + 2 },
			{ "crash_cushion", slip.s + travel * 22, half + 0.7 },
		}
		for k0, spot in spots do
			local kind, s, out = spot[1], spot[2], spot[3]
			if s < road.setback[1] or s > road.axis.length - road.setback[2] then
				continue
			end
			if not props.spacing(profile, kind) then
				continue
			end
			local x = ax.sample(road.axis, s)
			local base = ax.point(x, slip.side * out, 0)
			local id = `{owner.id}#{kind}{n}-{k0 - 1}`
			placer:stand(owner, profile, kind, id, base, scale(x.d, -travel), destination)
		end
	end
end

function M.furnish(ctx, road, openings)
	for n0, item in road.furniture do
		local n = n0 - 1
		local side_name = item.side or "both"
		local sides = if side_name == "left" then { -1 } elseif side_name == "right" then { 1 } else { -1, 1 }
		local spacing = item.spacing
		local offset_out = item.offset or 0
		for _, side in sides do
			local s = road.setback[1] + spacing / 2
			local count = 0
			while s < road.axis.length - road.setback[2] and count < 2000 do
				local x = ax.sample(road.axis, s)
				local crowded = false
				for _, o in openings do
					local sp = span(o.slip)
					local g = o.gap or sp
					if o.slip.side == side and s > math.min(sp[1], g[1]) and s < math.max(sp[2], g[2]) then
						crowded = true
					end
				end
				if crowded then
					s += math.max(spacing, 0.5)
					continue
				end
				local offset = side * (width(road.profile) / 2 + offset_out)
				local facing = scale(right(x.d), -side)
				local raised = if road.profile.sidewalk > 0 and offset_out >= 0 then road.profile.curb_height else 0
				local transform = {
					translation = ax.point(x, offset, raised),
					rotation = { 0, math.atan2(facing[1], facing[2]) + (item.yaw or 0), 0 },
					scale = { 1, 1, 1 },
				}
				local id = `{road.id}#f{n}-{bit(side)}-{count}`
				if item.prefab then
					ctx.out.place({
						id = id,
						prefab = item.prefab,
						pivot = item.pivot,
						transform = transform,
						hidden = false,
						group = road.entity.group,
					})
				elseif item.asset then
					ctx.out.entity({
						id = id,
						name = id,
						kind = { type = "linked_prop", asset = item.asset },
						transform = transform,
					})
				end
				s += math.max(spacing, 0.5)
				count += 1
			end
		end
	end
end

return M
