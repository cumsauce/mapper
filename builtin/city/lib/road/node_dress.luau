-- What stands at intersections: guards, corner bollards, signals and signs.
--
--   local node_dress = require("road/node_dress")
--   node_dress.corners(net, node, placer)
--   node_dress.guard(net, ctx, node, placer)
--   node_dress.controls(net, ctx, node, drawing)
local vec = require("@std/vec")
local util = require("road/util")
local presets = require("road/presets")
local network = require("road/network")
local props = require("props")
local place = require("road/place")

local add, sub, scale, right, dot, length = vec.add, vec.sub, vec.scale, vec.right, vec.dot, vec.length
local PI, TAU = util.PI, util.TAU
local width = presets.width
local DEPTH, PIER_FROM = network.DEPTH, network.PIER_FROM
local at, floor_at, bit = place.at, place.floor_at, place.bit

local M = {}

-- Bollards, pedestrian signals and yield signs at an intersection.
function M.corners(net, node, placer)
	local n = #node.legs
	if n < 3 then
		return
	end
	local owner = node.entity
	local function at_leg(leg, s, out)
		return add(add(node.p, scale(leg.d, s)), scale(right(leg.d), out))
	end
	-- One street name sign, on the corner past the first sidewalk's crossing.
	local signed = false
	for i0, leg in node.legs do
		local i = i0 - 1
		local road = net.roads[leg.road]
		local profile, setback = road.profile, road.setback[leg.e + 1]
		if leg.sidewalk <= 0 then
			continue
		end
		local y = node.y + leg.curb
		local kerb = -1
		if node.control == "signals" and props.spacing(profile, "ped_signal") then
			local p = at(at_leg(leg, setback + 0.8, kerb * -(leg.half + 0.6)), y)
			placer:stand(owner, profile, "ped_signal", `{owner.id}#walk{i}`, p, right(leg.d))
		end
		local arriving = if leg.e == 0 then profile.lanes_back else profile.lanes_forward
		if profile.traffic == false then
			arriving = 0
		end
		if node.control == "roundabout" and arriving > 0 and props.spacing(profile, "yield_sign") then
			local p = at(at_leg(leg, setback + 0.3, kerb * (leg.half + 0.5)), y)
			placer:stand(owner, profile, "yield_sign", `{owner.id}#yield{i}`, p, leg.d)
		end
		if not signed and props.spacing(profile, "street_sign") then
			signed = true
			local p = at(at_leg(leg, setback + 2.4, leg.half + 0.55), y)
			placer:stand(owner, profile, "street_sign", `{owner.id}#name`, p, leg.d)
		end
		-- Bollards either side of the crossing, clear of its dropped curb.
		local every = props.spacing(profile, "bollard")
		if every then
			for _, side in { -1, 1 } do
				for k = 0, 2 do
					local s = setback + 5 + k * every
					local p = at(at_leg(leg, s, side * (leg.half + 0.35)), y)
					local id = `{owner.id}#post{i}-{bit(side)}-{k}`
					placer:stand(owner, profile, "bollard", id, p, scale(right(leg.d), -side))
				end
			end
		end
	end
end

-- A raised intersection's pier and the barriers round its corners.
function M.guard(net, ctx, node, placer)
	local widest = util.maxf(node.legs, function(l)
		return l.half
	end)
	if not widest then
		return
	end
	local floor = floor_at(node.p)
	if #node.legs < 2 or node.y - floor < 1 then
		return
	end
	local profile = net.roads[widest.road].profile
	local owner = node.entity
	if
		node.y - floor >= PIER_FROM
		and props.spacing(profile, "pier_column")
		and not network.road_below(net, nil, node.p, node.y)
	then
		local id = `{owner.id}#pier`
		placer:pier(owner, profile, id, at(node.p, node.y - DEPTH), floor, widest.d, math.min(width(profile), 8))
	end
	local piece = props.spacing(profile, "barrier")
	if not piece then
		return
	end
	local n = #node.legs
	for i = 1, n do
		local a, b = node.legs[i], node.legs[i % n + 1]
		local function e(leg, side)
			local s = net.roads[leg.road].setback[leg.e + 1]
			local out = (leg.half + leg.sidewalk - 0.15) * side
			return add(add(node.p, scale(leg.d, s)), scale(right(leg.d), out))
		end
		local from, to = e(a, 1), e(b, -1)
		local theta = util.between(a.d, b.d)
		local bend
		if theta < PI - 0.05 and theta > 0.2 then
			local wa = a.half + a.sidewalk - 0.15
			local wb = b.half + b.sidewalk - 0.15
			bend = add(add(node.p, scale(a.d, util.meet(theta, wa, wb)[1])), scale(right(a.d), wa))
		else
			bend = scale(add(from, to), 0.5)
		end
		local function point(t)
			local u = 1 - t
			return add(add(scale(from, u * u), scale(bend, 2 * u * t)), scale(to, t * t))
		end
		local rough = length(sub(bend, from)) + length(sub(to, bend))
		local count = util.clamp(math.ceil(rough / piece), 1, 100)
		local up = if a.sidewalk > 0 then a.curb else 0
		for k = 0, count - 1 do
			local p, q = point(k / count), point((k + 1) / count)
			local inward = sub(node.p, scale(add(p, q), 0.5))
			local id = `{owner.id}#rail{i - 1}-{k}`
			placer:barrier(owner, profile, id, { at(p, node.y + up), at(q, node.y + up) }, inward)
		end
	end
end

-- Signals, signs and roundabout islands.
function M.controls(net, ctx, node, drawing)
	if #node.legs < 2 then
		return
	end
	local y = node.y
	local widest = util.maxf(node.legs, function(l)
		return l.half
	end)
	local profile = net.roads[widest.road].profile
	if node.control == "roundabout" then
		local island = {}
		for i = 0, 47 do
			local angle = i / 48 * TAU
			table.insert(island, add(node.p, scale({ math.cos(angle), math.sin(angle) }, node.island)))
		end
		local top = y + math.max(profile.curb_height, 0.15)
		drawing:floor(profile.paving, island, top)
		for i = 1, #island do
			local a, b = island[i], island[i % #island + 1]
			local out = sub(scale(add(a, b), 0.5), node.p)
			drawing:wall(profile.curb, a, b, y, top, out)
		end
		return
	end
	if node.control ~= "signals" and node.control ~= "stop" then
		return
	end
	local POLE = "#2b2f33"
	for _, leg in node.legs do
		local road = net.roads[leg.road]
		local arriving = if leg.e == 0 then road.profile.lanes_back else road.profile.lanes_forward
		-- Trains at a level crossing, and streets nothing drives on, get none.
		if arriving == 0 or road.profile.traffic == false or (node.level_crossing and leg.rail) then
			continue
		end
		local setback = road.setback[leg.e + 1]
		-- The driver's right, arriving along -d.
		local kerb = scale(right(leg.d), -1)
		local foot = add(add(node.p, scale(leg.d, setback + 0.3)), scale(kerb, leg.half + 0.5))
		local function block(center, size, low, color)
			local function corner(a, b)
				return add(center, add(scale(leg.d, a * size[3] / 2), scale(kerb, b * size[1] / 2)))
			end
			local ring = { corner(-1, -1), corner(1, -1), corner(1, 1), corner(-1, 1) }
			for i = 1, 4 do
				local a, b = ring[i], ring[i % 4 + 1]
				local out = sub(scale(add(a, b), 0.5), center)
				drawing:wall(color, a, b, low, low + size[2], out)
			end
			drawing:floor(color, ring, low + size[2])
		end
		local stop = node.control == "stop"
		local prefab = if stop then road.profile.sign_prefab else road.profile.signal_prefab
		if prefab then
			ctx.out.place({
				id = `{node.id}#s{leg.road - 1}-{leg.e}`,
				prefab = prefab,
				transform = {
					translation = at(foot, y),
					rotation = { 0, math.atan2(leg.d[1], leg.d[2]), 0 },
					scale = { 1, 1, 1 },
				},
				hidden = false,
				group = node.entity.group,
			})
			continue
		end
		if stop then
			block(foot, { 0.08, 2.1, 0.08 }, y, POLE)
			block(foot, { 0.75, 0.75, 0.05 }, y + 2.1, "#b3261e")
			continue
		end
		block(foot, { 0.2, 5.8, 0.2 }, y, POLE)
		local reach = leg.half * 0.5 + 0.5
		block(sub(foot, scale(kerb, reach / 2)), { reach, 0.12, 0.12 }, y + 5.6, POLE)
		local head = sub(foot, scale(kerb, reach))
		block(head, { 0.36, 1.05, 0.3 }, y + 4.65, POLE)
		for n, color in { "#d0342c", "#e0a526", "#2fa65a" } do
			local lamp = add(head, scale(leg.d, 0.17))
			block(lamp, { 0.22, 0.22, 0.04 }, y + 5.38 - (n - 1) * 0.32, color)
		end
	end
end

return M
