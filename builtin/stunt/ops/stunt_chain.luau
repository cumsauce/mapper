-- The `stunt_chain` op: stunt pieces end to end from a road, `<id>-1..n`.
--   {"op": "stunt_chain", "id": "c", "road": "track-1", "at": "end",
--    "pieces": [{"shape": "half_pipe", ...}, {"shape": "corkscrew", ...}]}
local place = require("place")

return function(args)
	local pieces = args.pieces
	if type(pieces) ~= "table" or #pieces == 0 then
		error("give at least one piece", 0)
	end
	if type(args.id) ~= "string" or args.id == "" then
		error("give an id", 0)
	end
	for i = 1, #pieces do
		place.free(`{args.id}-{i}`)
	end
	local road = place.road(args.road)
	local frame = place.frame(road, args.at or "end", args.start_gap)
	local cursor = { 0, 0, 0 }
	local built = {}
	local full = {}
	for i, raw in pieces do
		full[i] = place.piece(road, raw)
	end
	for i, piece in full do
		local exit = place.exit(piece, args.gap, i == #pieces, full[i + 1], full[i - 1])
		built[i] = place.entity(`{args.id}-{i}`, `Stunt {i}`, frame, piece, place.world(frame, cursor))
		cursor = { cursor[1] + exit[1], cursor[2] + exit[2], cursor[3] + exit[3] }
	end
	for _, e in built do
		map.put(e)
	end
end
