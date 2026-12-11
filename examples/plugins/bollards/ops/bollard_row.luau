return function(args)
	local at = args.from or { 0, 0 }
	map.put({
		id = args.id,
		name = "Bollards",
		transform = { translation = { at[1], 0, at[2] } },
		kind = { type = "bollard_row", count = args.count or 5 },
	})
end
