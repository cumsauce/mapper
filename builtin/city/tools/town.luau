-- The `town` tool: a whole town from the editor, through the `city_grid` op.
-- Settings are in plugin.json. Running again with the same run name replaces it.
local id = run or "town"
map.shape({
	op = "city_grid",
	id = id,
	center = args.at,
	lines = { args.lines_x, args.lines_z },
	spacing = args.spacing,
	seed = math.random(0, 1000000),
})
