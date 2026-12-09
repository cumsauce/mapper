-- The `fill_blocks` tool: fill every block between roads, through `city_fill`.
local id = run or "fill"
map.shape({
	op = "city_fill",
	id = id,
	district = args.district,
	seed = math.random(0, 1000000),
})
