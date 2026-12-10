-- Level crossings: where a railway (a road whose profile has `rail`) meets
-- other roads at a road_node, the rails run on across the road in infill
-- panels, and each road approach gets a crossbuck and a half barrier.
--
--   local crossing = require("road/crossing")
--   crossing.is(node) -> boolean          rail and other roads meet here
--   crossing.draw(net, node, drawing, placer)
local vec = require("vec")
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
	-- Signs and barriers stand on the right of traffic coming to the rails.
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
		local function spot(s, out)
			local p = add(add(node.p, scale(leg.d, setback + s)), scale(right(leg.d), kerb * out))
			return at(p, y + up)
		end
		if props.spacing(profile, "rail_barrier") then
			placer:stand(owner, profile, "rail_barrier", `{owner.id}#rail_barrier{i}`, spot(1.5, leg.half + 0.45), leg.d)
		end
		if props.spacing(profile, "crossbuck") then
			placer:stand(owner, profile, "crossbuck", `{owner.id}#crossbuck{i}`, spot(3, leg.half + 0.6), leg.d)
		end
	end
end

return M
