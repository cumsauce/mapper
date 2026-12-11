-- The `stunt_place` op: one stunt piece aligned to a road.
--   {"op": "stunt_place", "id": "k", "road": "track-1", "at": "end",
--    "piece": {"shape": "kicker", "length": 12, "height": 3}}
local place = require("place")

return function(args)
	place.free(args.id)
	local road = place.road(args.road)
	local frame = place.frame(road, args.at or "end", args.gap)
	local piece = place.piece(road, args.piece)
	map.put(place.entity(args.id, "Stunt", frame, piece))
end
