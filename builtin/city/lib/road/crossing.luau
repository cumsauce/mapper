-- Level crossings: where a railway (a road whose profile has `rail`) meets
-- other roads at a road_node, the rails run on across the road in infill
-- panels, and each road approach gets a crossbuck and a half barrier.
--
--   local crossing = require("road/crossing")
--   crossing.is(node) -> boolean          rail and other roads meet here
--   crossing.draw(net, node, drawing, placer)
--       the boom of each half barrier is its own mesh, `<node>#barrier_arm<i>#0`
--       and `#1` (its two colours), drawn raised
--   crossing.barriers(net, node) -> each approach's barrier: where it stands
--   crossing.data(net) -> the `crossings` game data
local vec = require("@std/vec")
local place = require("road/place")
local props = require("props")

local add, scale, right = vec.add, vec.scale, vec.right
local at = place.at

local M = {}

local GAUGE = 1.435
local PANEL = "#4c4945"
local STEEL = "#8f8a86"
-- Panels reach this far either side of the track's middle.
local PANEL_HALF = 1.3
local POST = "#d9d6cf"
local LAMP = "#d0342c"
-- The boom: its pivot this high over the road, and its length.
local PIVOT = 0.7
local ARM = 4

function M.is(node)
	return node.level_crossing == true
end

function M.draw(net, node, drawing, placer)
	if not M.is(node) then
		return
	end
	local y = node.y
	local owner = node.entity
	local function on(leg, s, out, up)
		return at(add(add(node.p, scale(leg.d, s)), scale(right(leg.d), out)), y + up)
	end
	for _, leg in node.legs do
		if not leg.rail then
			continue
		end
		-- From the middle of the crossing out to where the railway starts.
		local reach = net.roads[leg.road].setback[leg.e + 1]
		if reach < 0.05 then
			continue
		end
		local r = right(leg.d)
		local side_of = function(k)
			return { r[1] * k, 0, r[2] * k }
		end
		drawing:quad(PANEL, {
			on(leg, 0, -PANEL_HALF, 0.012),
			on(leg, reach, -PANEL_HALF, 0.012),
			on(leg, reach, PANEL_HALF, 0.012),
			on(leg, 0, PANEL_HALF, 0.012),
		}, { 0, 1, 0 })
		for _, k in { -1, 1 } do
			local mid = k * GAUGE / 2
			local a, b = mid - 0.035, mid + 0.035
			drawing:quad(STEEL, {
				on(leg, 0, a, 0.03),
				on(leg, reach, a, 0.03),
				on(leg, reach, b, 0.03),
				on(leg, 0, b, 0.03),
			}, { 0, 1, 0 })
			drawing:quad(STEEL, { on(leg, 0, a, 0), on(leg, reach, a, 0), on(leg, reach, a, 0.03), on(leg, 0, a, 0.03) }, side_of(-1))
			drawing:quad(STEEL, { on(leg, 0, b, 0.03), on(leg, reach, b, 0.03), on(leg, reach, b, 0), on(leg, 0, b, 0) }, side_of(1))
		end
	end
	local arms = M.barriers(net, node)
	for _, arm in arms do
		local profile = arm.profile
		if props.spacing(profile, "rail_barrier") then
			if not placer:model(owner, profile, "rail_barrier", arm.id, arm.base, arm.facing, 1) then
				-- The post and its light stand with the crossing; the boom is
				-- a piece of its own, drawn raised, that a game turns down.
				local base, facing = arm.base, arm.facing
				placer:block(POST, base, facing, { 0.35, 1.1, 0.35 })
				placer:block(LAMP, { base[1], base[2] + 1.1, base[3] }, facing, { 0.22, 0.22, 0.12 })
				local boom = props.Placer.new(placer.ctx)
				for k = 0, 7 do
					local color = if k % 2 == 0 then "#c62f26" else "#eeeeea"
					local p = arm.pivot
					boom:block(color, { p[1], p[2] + k * ARM / 8, p[3] }, facing, { 0.1, ARM / 8, 0.1 })
				end
				boom.drawing:emit(arm.owner_id, owner.name, owner.group)
			end
		end
		if props.spacing(profile, "crossbuck") then
			placer:stand(owner, profile, "crossbuck", `{owner.id}#crossbuck{arm.i}`, arm.sign, arm.facing)
		end
	end
end

-- Each road approach's barrier at a level crossing: {i, profile, id (a
-- model's), owner_id (the boom's mesh owner: its pieces are owner_id#0 and
-- owner_id#1), base, facing, pivot, toward (V3, across the road), sign}.
function M.barriers(net, node)
	local out = {}
	if not M.is(node) then
		return out
	end
	local y = node.y
	local owner = node.entity
	for i0, leg in node.legs do
		local road = net.roads[leg.road]
		local profile = road.profile
		if leg.rail or profile.traffic == false then
			continue
		end
		local arriving = if leg.e == 0 then profile.lanes_back else profile.lanes_forward
		if arriving == 0 then
			continue
		end
		local i = i0 - 1
		local setback = road.setback[leg.e + 1]
		-- The driver's right, arriving along -d.
		local kerb = -1
		local up = if leg.sidewalk > 0 then leg.curb else 0
		local function spot(s, wide)
			local p = add(add(node.p, scale(leg.d, setback + s)), scale(right(leg.d), kerb * wide))
			return at(p, y + up)
		end
		local base = spot(1.5, leg.half + 0.45)
		local r = right(leg.d)
		-- The boom stands beside its post, on the side away from the rails.
		local pivot = spot(1.5 + 0.25, leg.half + 0.45)
		pivot[2] += PIVOT
		table.insert(out, {
			i = i,
			profile = profile,
			id = `{owner.id}#rail_barrier{i}`,
			owner_id = `{owner.id}#barrier_arm{i}`,
			base = base,
			facing = leg.d,
			pivot = pivot,
			toward = { -kerb * r[1], 0, -kerb * r[2] },
			light = { base[1], base[2] + 1.21, base[3] },
			sign = spot(3, leg.half + 0.6),
		})
	end
	return out
end

-- The `crossings` game data: one entry per level crossing.
function M.data(net)
	local out = {}
	for _, id in net.order do
		local node = net.nodes[id]
		if not M.is(node) then
			continue
		end
		local rails, roads, seen = {}, {}, {}
		for _, leg in node.legs do
			local road = net.roads[leg.road]
			if not seen[road.id] then
				seen[road.id] = true
				table.insert(if leg.rail then rails else roads, road.id)
			end
		end
		local barriers, lights = {}, {}
		for _, arm in M.barriers(net, node) do
			if not props.spacing(arm.profile, "rail_barrier") then
				continue
			end
			table.insert(lights, arm.light)
			local set = arm.profile.props and arm.profile.props.rail_barrier
			if set and (set.prefab or set.asset) then
				-- A model of the whole barrier: the game turns what it brings.
				table.insert(barriers, { entity = arm.id, model = true, pivot = arm.base })
				continue
			end
			local t = arm.toward
			table.insert(barriers, {
				entity = `{arm.owner_id}#0`,
				pieces = { `{arm.owner_id}#0`, `{arm.owner_id}#1` },
				pivot = arm.pivot,
				-- Turning by +angle about axis lifts the boom from across
				-- the road (0) toward straight up (90): axis = toward x up.
				axis = { -t[3], 0, t[1] },
				toward = t,
				up_deg = 90,
				down_deg = 0,
				drawn_deg = 90,
				length = ARM,
			})
		end
		local entry = {
			node = id,
			at = { node.p[1], node.y, node.p[2] },
			rails = rails,
			roads = roads,
		}
		if #barriers > 0 then
			entry.barriers = barriers
			entry.lights = lights
		end
		table.insert(out, entry)
	end
	return out
end

return M
