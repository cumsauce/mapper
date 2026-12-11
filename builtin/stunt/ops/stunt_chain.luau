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
	local at = args.at or "end"
	local follow = args.follow == true
	if follow and type(at) ~= "number" then
		place.fail("`follow` needs `at` in meters along the road: past an end there is no road to follow")
	end
	local frame = place.frame(road, at, args.start_gap)
	local cursor = { 0, 0, 0 }
	local built = {}
	local full = {}
	for i, raw in pieces do
		full[i] = place.piece(road, raw)
	end
	-- Following: each piece starts at the road's own point `travelled` meters
	-- on, turned and banked with the road there; a loop's sideways step stays.
	local from, travelled, side = (if follow then at + (args.start_gap or 0) else 0), 0, 0
	for i, piece in full do
		local exit = place.exit(piece, args.gap, i == #pieces, full[i + 1], full[i - 1])
		local here, origin = frame, nil
		if follow then
			local s = from + travelled
			if s + exit[3] > road.axis.length then
				place.fail(
					`the chain needs {string.format("%.1f", s + exit[3] - from)} m of road from {string.format("%.1f", from)}, but the road is {string.format("%.1f", road.axis.length)} m long`
				)
			end
			here = place.frame(road, s)
			if args.max_turn then
				-- Straight pieces on a bend leave a wedge gap on its outside: the
				-- road turns this much along the piece.
				local turn = math.abs(place.frame(road, s + exit[3]).heading - here.heading)
				turn = math.deg(math.min(turn, 2 * math.pi - turn))
				if turn > args.max_turn then
					place.fail(
						`piece {i} would follow a {string.format("%.1f", turn)} degree turn, over max_turn {args.max_turn}: use shorter pieces there`
					)
				end
			end
			origin = place.world(here, { side, 0, 0 })
			travelled += exit[3]
			side += exit[1]
		else
			origin = place.world(frame, cursor)
			cursor = { cursor[1] + exit[1], cursor[2] + exit[2], cursor[3] + exit[3] }
		end
		built[i] = place.entity(`{args.id}-{i}`, `Stunt {i}`, here, piece, origin)
	end
	for _, e in built do
		map.put(e)
	end
end
