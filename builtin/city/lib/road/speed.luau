-- Speed limits: `profile.speed_limit` (km/h, 5 to 130, unset for none) as
-- game data, and a warning where roads with very different limits meet
-- uncontrolled.
--
--   local speed = require("road/speed")
--   speed.JUMP                  the largest difference at an uncontrolled node, km/h
--   speed.limit(road)           the road's limit, or nil
--   speed.annotate(net, lanes)  sets `speed_limit` on each lane of a limited road
--   speed.warnings(net)         appends a warning to net.warnings per node whose
--                               roads differ by more than JUMP with control none
local M = {}

M.JUMP = 40

function M.limit(road)
	local v = road.profile and road.profile.speed_limit
	if type(v) == "number" and v > 0 then
		return v
	end
	return nil
end

function M.annotate(net, lanes)
	local by = {}
	for _, road in net.roads do
		local v = M.limit(road)
		if v then
			by[road.id] = v
		end
	end
	for _, lane in lanes do
		local v = by[lane.on]
		if v then
			lane.speed_limit = v
		end
	end
end

-- A ramp, slip lane or merge changes speed by design.
local function ramped(road)
	local merge = road.entity and road.entity.kind and road.entity.kind.merge
	return road.slip ~= nil or road.branch ~= nil or (type(merge) == "table" and next(merge) ~= nil)
end

function M.warnings(net)
	for _, id in net.order do
		local node = net.nodes[id]
		if node.control ~= "none" then
			continue
		end
		local low, high = nil, nil
		local ramp = false
		for _, leg in node.legs do
			ramp = ramp or ramped(net.roads[leg.road])
			local v = M.limit(net.roads[leg.road])
			if v then
				low = if low then math.min(low, v) else v
				high = if high then math.max(high, v) else v
			end
		end
		if low and not ramp and high - low > M.JUMP then
			table.insert(
				net.warnings,
				`{node.id}: roads with limits {low} and {high} km/h meet with no control`
			)
		end
	end
end

return M
