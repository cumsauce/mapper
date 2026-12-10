-- Streets nothing drives on (`profile.traffic: false`): a row of bollards
-- across each end of one wide enough for a car keeps cars out.
--
--   local footway = require("road/footway")
--   footway.WIDE                      narrower ways go without bollards
--   footway.ends(net, index, placer)
local ax = require("road/axis")
local pgeo = require("road/profile_geo")
local props = require("props")

local M = {}

M.WIDE = 4

function M.ends(net, index, placer)
	local road = net.roads[index]
	local profile = road.profile
	if profile.traffic ~= false then
		return
	end
	local half = pgeo.width(profile) / 2
	if half * 2 < M.WIDE then
		return
	end
	local set = profile.props and profile.props.bollard
	if set and set.off then
		return
	end
	local every = math.max(props.spacing(profile, "bollard") or 1.6, 1.2)
	local from, to = road.setback[1], road.axis.length - road.setback[2]
	if to - from < 3 then
		return
	end
	local owner = road.entity
	for e, s in { from + 0.6, to - 0.6 } do
		local x = ax.sample(road.axis, s)
		local count = math.max(math.floor((half * 2 - 1.2) / every), 1)
		local first = -((count - 1) * every) / 2
		for k = 0, count - 1 do
			local base = ax.point(x, first + k * every, 0)
			placer:stand(owner, profile, "bollard", `{owner.id}#gate{e - 1}-{k}`, base, x.d)
		end
	end
end

return M
